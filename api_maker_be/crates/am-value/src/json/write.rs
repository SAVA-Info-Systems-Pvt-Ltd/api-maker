//! Writing values as JSON.
//!
//! The text is what `JSON.stringify` gives for the value the Node.js MongoDB driver reads the same BSON into,
//! byte for byte : clients and tests compare bodies, and cached responses are shared between both backends.
//!
//! | BSON | JSON |
//! |---|---|
//! | document | object, keys which are array indexes first, in ascending order, then the others as stored |
//! | double, 32 bit integer | number, as JavaScript prints it; `null` for NaN and the infinities |
//! | 64 bit integer | number up to 2^53 either side, `{"high":…,"low":…,"unsigned":false}` beyond |
//! | date | `"2023-11-14T22:13:20.123Z"`, `null` for a date JavaScript can not hold |
//! | object id | its 24 hex digits |
//! | binary | Base64; a UUID (subtype 4, 16 bytes) as `"12345678-1234-4234-8234-123456789abc"` ; a vector (subtype 9) as the list of its numbers ([`vector_numbers`]) |
//! | decimal | `{"$numberDecimal":"1.50"}` |
//! | timestamp | `{"$timestamp":"7301444403200000005"}` |
//! | code | `{"code":"…"}`, with `"scope"` when it has one |
//! | symbol | string |
//! | regular expression, min key, max key | `{}` |
//! | database pointer | `{"$ref":"db.collection","$id":"…"}` |
//! | undefined | left out of an object, `null` in an array |

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use bson::spec::BinarySubtype;
use bson::{Bson, Document};

use crate::js::date::write_iso_string;

/// The largest integer every smaller integer of which a JavaScript number holds exactly : 2^53.
const JS_INT_MAX: i64 = 1 << 53;

/// Appends `value` as JSON.
pub fn write_bson(out: &mut Vec<u8>, value: &Bson) {
    match value {
        Bson::Double(number) => write_f64(out, *number),
        Bson::String(text) | Bson::Symbol(text) => write_string(out, text),
        Bson::Array(items) => write_array(out, items),
        Bson::Document(document) => write_document(out, document),
        Bson::Boolean(flag) => out.extend_from_slice(if *flag { b"true" } else { b"false" }),
        Bson::Null | Bson::Undefined => out.extend_from_slice(b"null"),
        Bson::RegularExpression(_) | Bson::MaxKey | Bson::MinKey => out.extend_from_slice(b"{}"),
        Bson::DbPointer(_) => write_db_pointer(out, value),
        Bson::JavaScriptCode(code) => {
            out.extend_from_slice(b"{\"code\":");
            write_string(out, code);
            out.push(b'}');
        }
        Bson::JavaScriptCodeWithScope(code) => {
            out.extend_from_slice(b"{\"code\":");
            write_string(out, &code.code);
            out.extend_from_slice(b",\"scope\":");
            write_document(out, &code.scope);
            out.push(b'}');
        }
        Bson::Int32(number) => write_integer(out, i64::from(*number)),
        Bson::Int64(number) => write_i64(out, *number),
        Bson::Timestamp(timestamp) => {
            out.extend_from_slice(b"{\"$timestamp\":\"");
            write_unsigned(out, u64::from(timestamp.time) << 32 | u64::from(timestamp.increment));
            out.extend_from_slice(b"\"}");
        }
        // A vector is the list of its numbers, where the Node.js edition writes its Base64 : what a client can use.
        Bson::Binary(binary) if binary.subtype == BinarySubtype::Vector => match vector_numbers(&binary.bytes) {
            Some(numbers) => write_array(out, &numbers),
            None => write_binary(out, binary.subtype, &binary.bytes),
        },
        Bson::Binary(binary) => write_binary(out, binary.subtype, &binary.bytes),
        Bson::ObjectId(id) => write_object_id(out, id.bytes()),
        Bson::DateTime(date) => write_date(out, date.timestamp_millis()),
        Bson::Decimal128(decimal) => {
            out.extend_from_slice(b"{\"$numberDecimal\":\"");
            out.extend_from_slice(decimal.to_string().as_bytes());
            out.extend_from_slice(b"\"}");
        }
    }
}

/// The numbers of a vector of BSON (binary data of the subtype 9) : its first byte says the type of its numbers
/// (`0x27` floats of 4 bytes, little endian ; `0x03` signed bytes ; `0x10` bits, the first bit of a byte the most
/// significant one), its second how many bits of the last byte are no part of it (bits only). `None` for bytes of
/// another form, which are written as Base64.
#[must_use]
pub(crate) fn vector_numbers(bytes: &[u8]) -> Option<Vec<Bson>> {
    let [kind, padding, numbers @ ..] = bytes else { return None };
    match (*kind, *padding) {
        (0x27, 0) => {
            let (floats, rest) = numbers.as_chunks::<4>();
            rest.is_empty()
                .then(|| floats.iter().map(|float| Bson::Double(f64::from(f32::from_le_bytes(*float)))).collect())
        }
        (0x03, 0) => Some(numbers.iter().map(|number| Bson::Int32(i32::from(i8::from_le_bytes([*number])))).collect()),
        (0x10, padding) if padding < 8 && (padding == 0 || !numbers.is_empty()) => {
            let count = numbers.len() * 8 - usize::from(padding);
            Some((0..count).map(|bit| Bson::Int32(i32::from(numbers[bit / 8] >> (7 - bit % 8) & 1))).collect())
        }
        _ => None,
    }
}

/// Appends a database pointer (a type MongoDB deprecated long ago) as the reference the Node.js driver reads it
/// into : `{"$ref":"db.collection","$id":"…"}`.
fn write_db_pointer(out: &mut Vec<u8>, pointer: &Bson) {
    // The type keeps its two fields private and prints them as "DbPointer(<namespace>, <24 hex digits>)".
    let printed = pointer.to_string();
    let parts = printed
        .strip_prefix("DbPointer(")
        .and_then(|rest| rest.strip_suffix(')'))
        .and_then(|rest| rest.rsplit_once(", "));
    let Some((namespace, id)) = parts else {
        out.extend_from_slice(b"{}");
        return;
    };
    out.extend_from_slice(b"{\"$ref\":");
    write_string(out, namespace);
    out.extend_from_slice(b",\"$id\":");
    write_string(out, id);
    out.push(b'}');
}

/// Appends `document` as a JSON object.
pub fn write_document(out: &mut Vec<u8>, document: &Document) {
    out.push(b'{');
    let mut first = true;
    let mut write_entry = |out: &mut Vec<u8>, key: &str, value: &Bson| {
        if matches!(value, Bson::Undefined) {
            return;
        }
        if !std::mem::take(&mut first) {
            out.push(b',');
        }
        write_string(out, key);
        out.push(b':');
        write_bson(out, value);
    };

    if document.keys().any(|key| array_index(key).is_some()) {
        // A JavaScript object lists its array index keys first, in ascending order.
        let mut indexed: Vec<(u32, &String, &Bson)> =
            document.iter().filter_map(|(key, value)| Some((array_index(key)?, key, value))).collect();
        indexed.sort_unstable_by_key(|(index, _, _)| *index);
        for (_, key, value) in indexed {
            write_entry(out, key, value);
        }
        for (key, value) in document.iter().filter(|(key, _)| array_index(key).is_none()) {
            write_entry(out, key, value);
        }
    } else {
        for (key, value) in document {
            write_entry(out, key, value);
        }
    }
    out.push(b'}');
}

/// Appends `items` as a JSON array.
pub fn write_array(out: &mut Vec<u8>, items: &[Bson]) {
    out.push(b'[');
    for (position, item) in items.iter().enumerate() {
        if position > 0 {
            out.push(b',');
        }
        write_bson(out, item);
    }
    out.push(b']');
}

/// The value of a key which JavaScript treats as an array index : `0`, or digits without a leading zero, up to
/// 4294967294.
#[must_use]
pub fn array_index(key: &str) -> Option<u32> {
    let bytes = key.as_bytes();
    let is_canonical = match bytes {
        [b'0'] => true,
        [b'1'..=b'9', rest @ ..] => rest.len() < 10 && rest.iter().all(u8::is_ascii_digit),
        _ => false,
    };
    if !is_canonical {
        return None;
    }
    key.parse::<u32>().ok().filter(|index| *index < u32::MAX)
}

/// Appends a number the way JavaScript prints it : `1e+21`, `0.1`, `-0` as `0`, and `null` when it is not finite.
pub fn write_f64(out: &mut Vec<u8>, number: f64) {
    if !number.is_finite() {
        out.extend_from_slice(b"null");
        return;
    }
    #[expect(clippy::cast_possible_truncation, reason = "used only when converting back gives the same number")]
    let integer = number as i64;
    #[expect(clippy::cast_precision_loss, reason = "the comparison is the check that nothing was lost")]
    if integer.unsigned_abs() < JS_INT_MAX.unsigned_abs() && integer as f64 == number {
        write_integer(out, integer); // the common case, and far cheaper than the shortest float digits.
    } else {
        out.extend_from_slice(ryu_js::Buffer::new().format_finite(number).as_bytes());
    }
}

/// Appends a 64 bit integer the way the Node.js driver hands it to JavaScript : a number while it is exact, the
/// two halves of a `Long` beyond.
pub fn write_i64(out: &mut Vec<u8>, number: i64) {
    if (-JS_INT_MAX..=JS_INT_MAX).contains(&number) {
        write_integer(out, number);
        return;
    }
    #[expect(clippy::cast_possible_truncation, reason = "the two 32 bit halves are what is printed")]
    let (high, low) = ((number >> 32) as i32, number as i32);
    out.extend_from_slice(b"{\"high\":");
    write_integer(out, i64::from(high));
    out.extend_from_slice(b",\"low\":");
    write_integer(out, i64::from(low));
    out.extend_from_slice(b",\"unsigned\":false}");
}

/// Appends a whole number as its digits, as `number.to_string()` writes them, without making a text of it first.
pub fn write_integer(out: &mut Vec<u8>, number: i64) {
    out.extend_from_slice(itoa::Buffer::new().format(number).as_bytes());
}

fn write_unsigned(out: &mut Vec<u8>, number: u64) {
    out.extend_from_slice(itoa::Buffer::new().format(number).as_bytes());
}

/// Appends a date as a JSON string, or `null` when JavaScript can not hold it.
pub fn write_date(out: &mut Vec<u8>, millis: i64) {
    out.push(b'"');
    if write_iso_string(out, millis) {
        out.push(b'"');
    } else {
        out.pop();
        out.extend_from_slice(b"null");
    }
}

/// Appends an object id as its 24 hex digits, quoted.
pub fn write_object_id(out: &mut Vec<u8>, bytes: [u8; 12]) {
    let mut quoted = [b'"'; 26];
    quoted[1..25].copy_from_slice(&object_id_digits(bytes));
    out.extend_from_slice(&quoted);
}

/// The 24 hex digits of an object id. Every row has one, and every request a few : they are made in one go.
#[must_use]
pub fn object_id_digits(bytes: [u8; 12]) -> [u8; 24] {
    let mut digits = [0; 24];
    for (at, byte) in bytes.into_iter().enumerate() {
        digits[2 * at] = HEX_DIGITS[usize::from(byte >> 4)];
        digits[2 * at + 1] = HEX_DIGITS[usize::from(byte & 0x0f)];
    }
    digits
}

/// Appends binary data : a UUID in its dashed form, anything else as Base64.
pub fn write_binary(out: &mut Vec<u8>, subtype: BinarySubtype, bytes: &[u8]) {
    out.push(b'"');
    if subtype == BinarySubtype::Uuid && bytes.len() == 16 {
        for (group, end) in [(0, 4), (4, 6), (6, 8), (8, 10), (10, 16)] {
            if group > 0 {
                out.push(b'-');
            }
            write_hex(out, &bytes[group..end]);
        }
    } else {
        let start = out.len();
        out.resize(start + bytes.len().div_ceil(3) * 4, 0);
        // The buffer has exactly the length of padded Base64, so encoding into it can not fail.
        let written = STANDARD.encode_slice(bytes, &mut out[start..]).unwrap_or(0);
        out.truncate(start + written);
    }
    out.push(b'"');
}

const HEX_DIGITS: &[u8; 16] = b"0123456789abcdef";

fn write_hex(out: &mut Vec<u8>, bytes: &[u8]) {
    for byte in bytes {
        out.push(HEX_DIGITS[usize::from(byte >> 4)]);
        out.push(HEX_DIGITS[usize::from(byte & 0x0f)]);
    }
}

/// What a byte of a string is written as : itself (`0`), `\u00XX` (`b'u'`), or a backslash and this character.
const ESCAPES: [u8; 256] = {
    let mut table = [0_u8; 256];
    let mut byte = 0;
    while byte < 0x20 {
        table[byte] = b'u';
        byte += 1;
    }
    table[0x08] = b'b';
    table[0x09] = b't';
    table[0x0a] = b'n';
    table[0x0c] = b'f';
    table[0x0d] = b'r';
    table[b'"' as usize] = b'"';
    table[b'\\' as usize] = b'\\';
    table
};

/// Appends `text` as a JSON string : quoted, with `"`, `\` and the control characters below U+0020 escaped. Every
/// other character is written as it is.
pub fn write_string(out: &mut Vec<u8>, text: &str) {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let bytes = text.as_bytes();
    out.reserve(bytes.len() + 2);
    out.push(b'"');

    let mut copied = 0;
    for (position, byte) in bytes.iter().enumerate() {
        let escape = ESCAPES[usize::from(*byte)];
        if escape == 0 {
            continue;
        }
        out.extend_from_slice(&bytes[copied..position]);
        copied = position + 1;
        if escape == b'u' {
            out.extend_from_slice(&[
                b'\\',
                b'u',
                b'0',
                b'0',
                DIGITS[usize::from(byte >> 4)],
                DIGITS[usize::from(byte & 0x0f)],
            ]);
        } else {
            out.extend_from_slice(&[b'\\', escape]);
        }
    }
    out.extend_from_slice(&bytes[copied..]);
    out.push(b'"');
}

/// `value` as JSON text.
#[must_use]
pub fn to_string(value: &Bson) -> String {
    let mut out = Vec::with_capacity(128);
    write_bson(&mut out, value);
    // Strings are copied from valid UTF-8 and everything else written is ASCII.
    String::from_utf8(out).unwrap_or_default()
}

/// `value` as `JSON.stringify(value, null, indent)` writes it : every item and key on a line of its own,
/// `indent` spaces deeper than its container; an empty list or object stays `[]` / `{}`.
#[must_use]
pub fn to_string_pretty(value: &Bson, indent: usize) -> String {
    let mut out = Vec::with_capacity(256);
    write_pretty(&mut out, value, indent, 0);
    String::from_utf8(out).unwrap_or_default()
}

fn write_pretty(out: &mut Vec<u8>, value: &Bson, indent: usize, depth: usize) {
    let pad = |out: &mut Vec<u8>, depth: usize| out.extend(std::iter::repeat_n(b' ', indent * depth));
    match value {
        Bson::Array(items) if !items.is_empty() => {
            out.extend_from_slice(b"[\n");
            for (position, item) in items.iter().enumerate() {
                if position > 0 {
                    out.extend_from_slice(b",\n");
                }
                pad(out, depth + 1);
                write_pretty(out, item, indent, depth + 1);
            }
            out.push(b'\n');
            pad(out, depth);
            out.push(b']');
        }
        Bson::Document(document) => {
            let mut entries: Vec<(&String, &Bson)> =
                document.iter().filter(|(_, value)| !matches!(value, Bson::Undefined)).collect();
            if entries.is_empty() {
                out.extend_from_slice(b"{}");
                return;
            }
            // A JavaScript object lists its array index keys first, in ascending order.
            if entries.iter().any(|(key, _)| array_index(key).is_some()) {
                let (mut indexed, others): (Vec<_>, Vec<_>) =
                    entries.into_iter().partition(|(key, _)| array_index(key).is_some());
                indexed.sort_by_key(|(key, _)| array_index(key));
                entries = indexed.into_iter().chain(others).collect();
            }
            out.extend_from_slice(b"{\n");
            for (position, (key, value)) in entries.into_iter().enumerate() {
                if position > 0 {
                    out.extend_from_slice(b",\n");
                }
                pad(out, depth + 1);
                write_string(out, key);
                out.extend_from_slice(b": ");
                write_pretty(out, value, indent, depth + 1);
            }
            out.push(b'\n');
            pad(out, depth);
            out.push(b'}');
        }
        other => write_bson(out, other),
    }
}

/// `document` as JSON text.
#[must_use]
pub fn document_to_string(document: &Document) -> String {
    let mut out = Vec::with_capacity(256);
    write_document(&mut out, document);
    String::from_utf8(out).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    #[test]
    fn pretty_json_is_what_json_stringify_writes_with_an_indent() {
        let value = bson::bson!({ "a": [1, { "b": [] , "c": {} }], "d": "x", "u": bson::Bson::Undefined, "2": true });
        assert_eq!(
            super::to_string_pretty(&value, 4),
            "{\n    \"2\": true,\n    \"a\": [\n        1,\n        {\n            \"b\": [],\n            \"c\": {}\n        }\n    ],\n    \"d\": \"x\"\n}"
        );
        assert_eq!(super::to_string_pretty(&bson::bson!([]), 4), "[]");
    }

    use bson::{Binary, bson, doc};

    use super::*;

    #[test]
    fn numbers_print_like_javascript() {
        let cases = [
            (bson!(5), "5"),
            (bson!(-7), "-7"),
            (bson!(0.0), "0"),
            (bson!(-0.0), "0"),
            (bson!(2.0), "2"),
            (bson!(1.5), "1.5"),
            (bson!(0.1), "0.1"),
            (bson!(1e21), "1e+21"),
            (bson!(1e-7), "1e-7"),
            (bson!(123_456_789_012_345_680_000.0), "123456789012345680000"),
            (bson!(9_007_199_254_740_992.0), "9007199254740992"),
            (bson!(3_000_000_000.0), "3000000000"),
            (bson!(f64::NAN), "null"),
            (bson!(f64::INFINITY), "null"),
            (bson!(f64::NEG_INFINITY), "null"),
            (Bson::Int64(42), "42"),
            (Bson::Int64(JS_INT_MAX), "9007199254740992"),
            (Bson::Int64(-JS_INT_MAX), "-9007199254740992"),
            (Bson::Int64(JS_INT_MAX + 1), r#"{"high":2097152,"low":1,"unsigned":false}"#),
            (Bson::Int64(-JS_INT_MAX - 1), r#"{"high":-2097153,"low":-1,"unsigned":false}"#),
            (Bson::Int64(i64::MAX), r#"{"high":2147483647,"low":-1,"unsigned":false}"#),
            (Bson::Int64(i64::MIN), r#"{"high":-2147483648,"low":0,"unsigned":false}"#),
        ];
        for (value, expected) in cases {
            assert_eq!(to_string(&value), expected, "{value:?}");
        }
    }

    #[test]
    fn strings_escape_only_what_json_requires() {
        assert_eq!(to_string(&bson!("plain")), r#""plain""#);
        assert_eq!(to_string(&bson!("")), r#""""#);
        assert_eq!(to_string(&bson!("a\"b\\c/d")), r#""a\"b\\c/d""#);
        assert_eq!(
            to_string(&bson!("\u{0}\u{1}\u{8}\t\n\u{b}\u{c}\r\u{1f}\u{7f}")),
            "\"\\u0000\\u0001\\b\\t\\n\\u000b\\f\\r\\u001f\u{7f}\""
        );
        assert_eq!(to_string(&bson!("é ગુ ✓ \u{2028}\u{2029} 😀")), "\"é ગુ ✓ \u{2028}\u{2029} 😀\"");
    }

    #[test]
    fn array_index_keys_come_first_in_ascending_order() {
        let document = doc! {
            "b": 1, "2": 1, "10": 1, "1": 1, "01": 1, "-1": 1, "a": 1, "4294967294": 1, "4294967295": 1, "1.5": 1, "": 1,
        };
        assert_eq!(
            document_to_string(&document),
            r#"{"1":1,"2":1,"10":1,"4294967294":1,"b":1,"01":1,"-1":1,"a":1,"4294967295":1,"1.5":1,"":1}"#
        );
        assert_eq!(document_to_string(&doc! { "b": 1, "a": 2 }), r#"{"b":1,"a":2}"#, "other keys stay as stored");
    }

    #[test]
    fn a_vector_of_bson_is_the_list_of_its_numbers() {
        let vector = |bytes: &[u8]| {
            document_to_string(
                &doc! { "v": Bson::Binary(Binary { subtype: BinarySubtype::Vector, bytes: bytes.to_vec() }) },
            )
        };
        // Floats of 4 bytes : 1.5 and -2.
        assert_eq!(vector(&[0x27, 0, 0, 0, 0xC0, 0x3F, 0, 0, 0, 0xC0]), r#"{"v":[1.5,-2]}"#);
        // Signed bytes.
        assert_eq!(vector(&[0x03, 0, 1, 0xFF, 127]), r#"{"v":[1,-1,127]}"#);
        // Bits, the most significant first, the last 3 bits of the last byte no part of it.
        assert_eq!(vector(&[0x10, 3, 0b1010_0000, 0b1110_0000]), r#"{"v":[1,0,1,0,0,0,0,0,1,1,1,0,0]}"#);
        assert_eq!(vector(&[0x27, 0]), r#"{"v":[]}"#);
        // Bytes of another form stay their Base64.
        assert_eq!(vector(&[0x27, 0, 1, 2, 3]), r#"{"v":"JwABAgM="}"#);
        assert_eq!(vector(&[0x27, 1, 0, 0, 0, 0]), r#"{"v":"JwEAAAAA"}"#);
        assert_eq!(vector(&[0x10, 8, 1]), r#"{"v":"EAgB"}"#);
        assert_eq!(vector(&[0x10, 1]), r#"{"v":"EAE="}"#);
        assert_eq!(vector(&[0x99, 0]), r#"{"v":"mQA="}"#);
        assert_eq!(vector(&[]), r#"{"v":""}"#);
    }

    #[test]
    fn array_indexes() {
        assert_eq!(array_index("0"), Some(0));
        assert_eq!(array_index("7"), Some(7));
        assert_eq!(array_index("4294967294"), Some(4_294_967_294));
        for key in ["4294967295", "4294967296", "99999999999", "00", "01", "-1", "1.5", "", " 1", "1 ", "a", "１"] {
            assert_eq!(array_index(key), None, "{key:?}");
        }
    }

    #[test]
    fn undefined_is_left_out_of_objects_and_null_in_arrays() {
        let document =
            doc! { "a": Bson::Undefined, "b": 1, "c": Bson::Undefined, "d": [Bson::Undefined, Bson::Null, 1] };
        assert_eq!(document_to_string(&document), r#"{"b":1,"d":[null,null,1]}"#);
        assert_eq!(document_to_string(&doc! { "a": Bson::Undefined }), "{}");
    }

    #[test]
    fn binary_data() {
        let generic = |bytes: &[u8]| Bson::Binary(Binary { subtype: BinarySubtype::Generic, bytes: bytes.to_vec() });
        assert_eq!(to_string(&generic(b"hello world")), r#""aGVsbG8gd29ybGQ=""#);
        assert_eq!(to_string(&generic(b"")), r#""""#);
        assert_eq!(to_string(&generic(b"a")), r#""YQ==""#);
        assert_eq!(to_string(&generic(b"ab")), r#""YWI=""#);
        assert_eq!(to_string(&generic(b"abc")), r#""YWJj""#);

        let uuid_bytes =
            [0x12, 0x34, 0x56, 0x78, 0x12, 0x34, 0x42, 0x34, 0x82, 0x34, 0x12, 0x34, 0x56, 0x78, 0x9a, 0xbc];
        let uuid = Bson::Binary(Binary { subtype: BinarySubtype::Uuid, bytes: uuid_bytes.to_vec() });
        assert_eq!(to_string(&uuid), r#""12345678-1234-4234-8234-123456789abc""#);
        // Only a 16 byte subtype 4 is a UUID.
        let short = Bson::Binary(Binary { subtype: BinarySubtype::Uuid, bytes: b"abc".to_vec() });
        assert_eq!(to_string(&short), r#""YWJj""#);
        let old = Bson::Binary(Binary { subtype: BinarySubtype::UuidOld, bytes: uuid_bytes.to_vec() });
        assert_eq!(to_string(&old), r#""EjRWeBI0QjSCNBI0VniavA==""#);
    }

    #[test]
    fn dates_out_of_javascript_range_are_null() {
        assert_eq!(to_string(&Bson::DateTime(bson::DateTime::from_millis(0))), r#""1970-01-01T00:00:00.000Z""#);
        assert_eq!(to_string(&Bson::DateTime(bson::DateTime::from_millis(i64::MAX))), "null");
        assert_eq!(
            document_to_string(&doc! { "d": bson::DateTime::from_millis(i64::MIN), "e": 1 }),
            r#"{"d":null,"e":1}"#
        );
    }
}
