//! The keys of indexes : which keys a document gives (MongoDB's `BtreeKeyGenerator`), and their bytes, which sort
//! as bytes (`memcmp`) in MongoDB's order of values.
//!
//! - **Which keys** : one per element of a list on the path (multikey), `null` for a missing field (and for a path
//!   through a list of values which are no documents), `undefined` for an empty list at the end of the path. Two
//!   fields of one index which go through two different lists are refused (`cannot index parallel arrays`). A sparse
//!   index leaves out a document which has none of its fields ; a partial index the documents its filter does not
//!   match.
//! - **The bytes** : a byte for the class of the type, then the value : numbers by their digits (one order for
//!   Int32, Int64, Double and Decimal128), texts as UTF-8 with `0x00` escaped, dates and ObjectIds big-endian,
//!   documents field by field. Every value's bytes are a prefix of no other value's, so a key of several fields is
//!   their bytes one after the other, and a field which goes down has its bytes turned over.

use bson::{Bson, Document, RawDocumentBuf};

use crate::filter::Filter;
use crate::number::{Digits, DigitsClass, Number};
use crate::order::canonical;
use crate::{Error, Result};

/// The byte of the class of a value's type, above every terminator (`0x00`, `0x01`).
#[must_use]
pub fn type_byte(value: &Bson) -> u8 {
    canonical(value) + 0x10
}

/// The byte of the class of numbers.
pub const NUMBER_BYTE: u8 = 10 + 0x10;

/// Writes the bytes of a value, going up.
pub fn encode(value: &Bson, out: &mut Vec<u8>) {
    out.push(type_byte(value));
    encode_body(value, out);
}

/// Writes the bytes of a value, going down : the bytes going up, turned over.
pub fn encode_descending(value: &Bson, out: &mut Vec<u8>) {
    let start = out.len();
    encode(value, out);
    for byte in &mut out[start..] {
        *byte = !*byte;
    }
}

/// The bytes of one value going up.
#[must_use]
pub fn bytes_of(value: &Bson) -> Vec<u8> {
    let mut out = Vec::with_capacity(16);
    encode(value, &mut out);
    out
}

/// The bytes of a value without the byte of its type.
fn encode_body(value: &Bson, out: &mut Vec<u8>) {
    match value {
        Bson::MinKey | Bson::MaxKey | Bson::Null | Bson::Undefined => {}
        Bson::Double(_) | Bson::Int32(_) | Bson::Int64(_) | Bson::Decimal128(_) => {
            if let Some(number) = Number::of(value) {
                encode_number(number, out);
            }
        }
        Bson::String(text) | Bson::Symbol(text) | Bson::JavaScriptCode(text) => encode_text(text, out),
        Bson::Document(document) => encode_document(document, out),
        Bson::Array(items) => {
            for item in items {
                encode(item, out);
            }
            out.push(0x00);
        }
        Bson::Binary(binary) => {
            out.extend_from_slice(&u32::try_from(binary.bytes.len()).unwrap_or(u32::MAX).to_be_bytes());
            out.push(u8::from(binary.subtype));
            out.extend_from_slice(&binary.bytes);
        }
        Bson::ObjectId(id) => out.extend_from_slice(&id.bytes()),
        Bson::Boolean(flag) => out.push(u8::from(*flag)),
        Bson::DateTime(date) => out.extend_from_slice(&((date.timestamp_millis() as u64) ^ (1 << 63)).to_be_bytes()),
        Bson::Timestamp(stamp) => {
            out.extend_from_slice(&stamp.time.to_be_bytes());
            out.extend_from_slice(&stamp.increment.to_be_bytes());
        }
        Bson::RegularExpression(regex) => {
            encode_text(regex.pattern.as_str(), out);
            encode_text(regex.options.as_str(), out);
        }
        Bson::DbPointer(_) => {
            let raw = crate::order::raw_value(value);
            out.extend_from_slice(&u32::try_from(raw.len()).unwrap_or(u32::MAX).to_be_bytes());
            out.extend_from_slice(&raw);
        }
        Bson::JavaScriptCodeWithScope(code) => {
            encode_text(&code.code, out);
            encode_document(&code.scope, out);
        }
    }
}

/// A text : its bytes with `0x00` written `0x00 0xFF`, then `0x00 0x00`.
fn encode_text(text: &str, out: &mut Vec<u8>) {
    for byte in text.bytes() {
        out.push(byte);
        if byte == 0x00 {
            out.push(0xFF);
        }
    }
    out.extend_from_slice(&[0x00, 0x00]);
}

/// A document : each field as the class of its value, its name, its value ; then `0x00`.
fn encode_document(document: &Document, out: &mut Vec<u8>) {
    for (name, value) in document {
        out.push(type_byte(value));
        encode_text(name, out);
        encode_body(value, out);
    }
    out.push(0x00);
}

/// A number : its class, then for a number which is neither zero nor infinite the place of its first digit and its
/// digits (each + 1), then `0x00` ; all of it turned over below zero.
fn encode_number(number: Number, out: &mut Vec<u8>) {
    let digits = Digits::of(number);
    let class = match digits.class {
        DigitsClass::NaN => 0x01,
        DigitsClass::NegativeInfinity => 0x02,
        DigitsClass::Negative => 0x03,
        DigitsClass::Zero => 0x04,
        DigitsClass::Positive => 0x05,
        DigitsClass::PositiveInfinity => 0x06,
    };
    out.push(class);
    if !matches!(digits.class, DigitsClass::Negative | DigitsClass::Positive) {
        return;
    }
    let start = out.len();
    let point = u32::try_from(digits.point + i64::from(i32::MAX) + 1).unwrap_or(0);
    out.extend_from_slice(&point.to_be_bytes());
    for digit in &digits.digits {
        out.push(digit + 1);
    }
    out.push(0x00);
    if digits.class == DigitsClass::Negative {
        for byte in &mut out[start..] {
            *byte = !*byte;
        }
    }
}

// ───────────────────────────────────────────── indexes ─────────────────────────────────────────────

/// An index, as `listIndexes` gives it.
#[derive(Debug, Clone)]
pub struct IndexSpec {
    /// Its name.
    pub name: String,
    /// Its fields and whether each goes down.
    pub fields: Vec<(String, bool)>,
    /// No two documents with the same key.
    pub unique: bool,
    /// A document with none of the fields is left out.
    pub sparse: bool,
    /// Only the documents this filter matches are in the index.
    pub partial: Option<Filter>,
    /// The filter of a partial index, as it was written.
    pub partial_document: Option<Document>,
    /// The seconds after the date of its field when a document expires (TTL).
    pub expire_after_seconds: Option<i64>,
    /// The specification, as it was given (what `listIndexes` gives back), as BSON ([`IndexSpec::document`]) : a
    /// hundred bytes where a read document holds some two kilobytes, for every index of a catalog a store keeps.
    pub spec: RawDocumentBuf,
}

impl IndexSpec {
    /// Reads the specification of an index : `{ key: { a: 1 }, name: "a_1", unique: true, … }`.
    ///
    /// # Errors
    ///
    /// A key MongoDB refuses ; a kind of index this crate does not keep (text, 2dsphere, hashed, wildcard) ; a
    /// collation other than the simple one (it changes what a key holds : a unique index would let in what MongoDB
    /// refuses).
    pub fn parse(spec: &Document) -> Result<Self> {
        if let Some(collation) = spec.get("collation") {
            let simple =
                matches!(collation, Bson::Document(collation) if collation.get_str("locale").ok() == Some("simple"));
            if !simple {
                return Err(Error::unsupported("index option", format!("collation {collation}")));
            }
        }
        let Some(Bson::Document(key)) = spec.get("key") else {
            return Err(Error::refused(67, "CannotCreateIndex", "The index specification must contain a 'key' field"));
        };
        if key.is_empty() {
            return Err(Error::refused(67, "CannotCreateIndex", "Index keys cannot be empty."));
        }
        let mut fields = Vec::with_capacity(key.len());
        for (path, direction) in key {
            if path.is_empty() || path.split('.').any(str::is_empty) {
                return Err(Error::refused(
                    67,
                    "CannotCreateIndex",
                    format!("Index key contains an illegal field name: '{path}'"),
                ));
            }
            if path.contains("$**") || path.starts_with('$') {
                return Err(Error::unsupported("index", format!("{{ {path}: {direction} }}")));
            }
            let descending = match direction {
                Bson::String(kind) => return Err(Error::unsupported("index", format!("{kind} ({path})"))),
                other => match Number::of(other) {
                    Some(number) if !number.is_zero() && !number.is_nan() => number.to_f64() < 0.0,
                    _ => {
                        return Err(Error::refused(
                            67,
                            "CannotCreateIndex",
                            format!("Values in the index key pattern can't be all zero or NaN: {{ {path}: {other} }}"),
                        ));
                    }
                },
            };
            fields.push((path.clone(), descending));
        }
        let name = match spec.get("name") {
            Some(Bson::String(name)) => name.clone(),
            _ => default_name(key),
        };
        let flag = |name: &str| spec.get(name).is_some_and(|value| crate::order::truthy(Some(value)));
        let partial_document = match spec.get("partialFilterExpression") {
            Some(Bson::Document(filter)) => Some(filter.clone()),
            Some(_) => {
                return Err(Error::refused(
                    67,
                    "CannotCreateIndex",
                    "partialFilterExpression for an index must be a document",
                ));
            }
            None => None,
        };
        let partial = partial_document.as_ref().map(Filter::parse).transpose()?;
        let expire_after_seconds = match spec.get("expireAfterSeconds") {
            None => None,
            Some(value) => Some(Number::of(value).and_then(Number::truncated_long).ok_or_else(|| {
                Error::refused(67, "CannotCreateIndex", "TTL index 'expireAfterSeconds' option must be numeric")
            })?),
        };
        Ok(Self {
            name,
            fields,
            unique: flag("unique"),
            sparse: flag("sparse"),
            partial,
            partial_document,
            expire_after_seconds,
            spec: RawDocumentBuf::try_from(spec).map_err(|error| Error::bad_value(error.to_string()))?,
        })
    }

    /// The specification, as it was given (what `listIndexes` gives back).
    #[must_use]
    pub fn document(&self) -> Document {
        Document::try_from(self.spec.as_ref()).unwrap_or_default()
    }

    /// The keys a document gives this index (each the bytes of all its fields) ; none when the document is left out
    /// (sparse, partial).
    ///
    /// # Errors
    ///
    /// Two fields through two different lists (171).
    pub fn keys_of(&self, document: &Document) -> Result<Vec<Vec<u8>>> {
        if let Some(partial) = &self.partial
            && !partial.matches(document)?
        {
            return Ok(Vec::new());
        }
        let values =
            key_values(&self.fields.iter().map(|(path, _)| path.as_str()).collect::<Vec<_>>(), document, self.sparse)?;
        let mut keys: Vec<Vec<u8>> = values
            .into_iter()
            .map(|values| {
                let mut key = Vec::with_capacity(32);
                for (value, (_, descending)) in values.iter().zip(&self.fields) {
                    if *descending {
                        encode_descending(value, &mut key);
                    } else {
                        encode(value, &mut key);
                    }
                }
                key
            })
            .collect();
        keys.sort_unstable();
        keys.dedup();
        Ok(keys)
    }

    /// The values of a document's keys for this index, field by field (what `returnKey` shows), one list per key.
    ///
    /// # Errors
    ///
    /// Two fields through two different lists (171).
    pub fn key_values_of(&self, document: &Document) -> Result<Vec<Vec<Bson>>> {
        if let Some(partial) = &self.partial
            && !partial.matches(document)?
        {
            return Ok(Vec::new());
        }
        key_values(&self.fields.iter().map(|(path, _)| path.as_str()).collect::<Vec<_>>(), document, self.sparse)
    }
}

/// The name MongoDB gives an index : its fields and directions joined (`a_1_b_-1`).
#[must_use]
pub fn default_name(key: &Document) -> String {
    key.iter()
        .map(|(path, direction)| {
            let direction = match direction {
                Bson::Int32(value) => value.to_string(),
                Bson::Int64(value) => value.to_string(),
                Bson::Double(value) => crate::expr::format_double_g(*value),
                Bson::String(value) => value.clone(),
                other => other.to_string(),
            };
            format!("{path}_{direction}")
        })
        .collect::<Vec<_>>()
        .join("_")
}

/// The values of the keys of a document for fields of an index (`BtreeKeyGenerator::getKeys`).
pub(crate) fn key_values(paths: &[&str], document: &Document, sparse: bool) -> Result<Vec<Vec<Bson>>> {
    let mut keys = Vec::new();
    let fields: Vec<String> = paths.iter().map(|path| (*path).to_owned()).collect();
    let fixed = vec![Bson::Null; paths.len()];
    keys_with_array(fields, fixed, document, &mut keys, 0, sparse)?;
    // The same key once.
    let mut unique: Vec<Vec<Bson>> = Vec::with_capacity(keys.len());
    for key in keys {
        if !unique.iter().any(|known| {
            known.len() == key.len()
                && known.iter().zip(&key).all(|(left, right)| crate::order::binary_equal(left, right))
        }) {
            unique.push(key);
        }
    }
    Ok(unique)
}

/// The element a path reaches through documents, or the first list on its way with the rest of the path after
/// it (`extractElementAtPathOrArrayAlongPath`).
fn extract<'a>(document: &'a Document, path: &str) -> (Option<&'a Bson>, String) {
    let (first, rest) = match path.split_once('.') {
        Some((first, rest)) => (first, rest),
        None => (path, ""),
    };
    match document.get(first) {
        None => (None, String::new()),
        Some(value @ Bson::Array(_)) => (Some(value), rest.to_owned()),
        Some(value) if rest.is_empty() => (Some(value), String::new()),
        Some(Bson::Document(inner)) => extract(inner, rest),
        Some(_) => (None, String::new()),
    }
}

fn keys_with_array(
    mut fields: Vec<String>,
    mut fixed: Vec<Bson>,
    document: &Document,
    keys: &mut Vec<Vec<Bson>>,
    mut not_found: usize,
    sparse: bool,
) -> Result<()> {
    let mut list: Option<(&Bson, String)> = None;
    let mut list_fields: Vec<usize> = Vec::new();
    for at in 0..fields.len() {
        if fields[at].is_empty() {
            continue;
        }
        let path = std::mem::take(&mut fields[at]);
        let (element, rest) = extract(document, &path);
        match element {
            None => {
                fixed[at] = Bson::Null;
                not_found += 1;
            }
            Some(found @ Bson::Array(_)) => {
                list_fields.push(at);
                fields[at] = rest;
                let first_name = path.split('.').next().unwrap_or_default().to_owned();
                match &list {
                    None => list = Some((found, first_name)),
                    Some((known, known_name)) => {
                        if !std::ptr::eq(*known, found) {
                            return Err(Error::refused(
                                171,
                                "CannotIndexParallelArrays",
                                format!("cannot index parallel arrays [{first_name}] [{known_name}]"),
                            ));
                        }
                    }
                }
            }
            Some(value) => fixed[at] = value.clone(),
        }
    }
    let Some((Bson::Array(items), _)) = list else {
        if sparse && not_found == fields.len() {
            return Ok(());
        }
        keys.push(fixed);
        return Ok(());
    };
    if items.is_empty() {
        return element_fixed(&fields, &fixed, &Bson::Undefined, keys, not_found, &list_fields, sparse);
    }
    for item in items {
        element_fixed(&fields, &fixed, item, keys, not_found, &list_fields, sparse)?;
    }
    Ok(())
}

fn element_fixed(
    fields: &[String],
    fixed: &[Bson],
    entry: &Bson,
    keys: &mut Vec<Vec<Bson>>,
    not_found: usize,
    list_fields: &[usize],
    sparse: bool,
) -> Result<()> {
    let mut fixed = fixed.to_vec();
    for at in list_fields {
        if fields[*at].is_empty() {
            fixed[*at] = entry.clone();
        }
    }
    let empty = Document::new();
    let inner = match entry {
        Bson::Document(inner) => inner,
        _ => &empty,
    };
    keys_with_array(fields.to_vec(), fixed, inner, keys, not_found, sparse)
}

#[cfg(test)]
#[allow(clippy::needless_pass_by_value, clippy::redundant_clone)]
mod tests {
    use bson::oid::ObjectId;
    use bson::{bson, doc};

    use super::*;

    fn index(spec: Document) -> IndexSpec {
        IndexSpec::parse(&spec).expect("an index")
    }

    fn values(spec: Document, document: Document) -> Vec<Vec<Bson>> {
        index(spec).key_values_of(&document).expect("keys")
    }

    #[test]
    fn bytes_sort_in_mongodb_s_order() {
        let ordered = [
            Bson::MinKey,
            Bson::Undefined,
            Bson::Null,
            Bson::Double(f64::NAN),
            Bson::Double(f64::NEG_INFINITY),
            Bson::Int64(-1_000),
            Bson::Double(-1.5),
            Bson::Int32(-1),
            Bson::Double(-0.25),
            Bson::Int32(0),
            Bson::Double(0.001),
            Bson::Double(0.1),
            Bson::Int32(1),
            Bson::Double(1.5),
            Bson::Int64(2),
            Bson::Int32(10),
            Bson::Double(f64::INFINITY),
            Bson::String(String::new()),
            Bson::String("a".into()),
            Bson::String("a\0".into()),
            Bson::String("ab".into()),
            Bson::String("b".into()),
            bson!({}),
            bson!({ "a": 1 }),
            bson!({ "a": 1, "b": 1 }),
            bson!({ "b": 0 }),
            bson!({ "a": "x" }),
            bson!([]),
            bson!([1]),
            bson!([1, 2]),
            bson!([2]),
            Bson::ObjectId(ObjectId::from_bytes([0; 12])),
            Bson::ObjectId(ObjectId::from_bytes([1; 12])),
            Bson::Boolean(false),
            Bson::Boolean(true),
            Bson::DateTime(bson::DateTime::from_millis(-5)),
            Bson::DateTime(bson::DateTime::from_millis(0)),
            Bson::DateTime(bson::DateTime::from_millis(7)),
            Bson::MaxKey,
        ];
        for (at, value) in ordered.iter().enumerate() {
            for later in &ordered[at + 1..] {
                assert!(bytes_of(value) < bytes_of(later), "{value:?} < {later:?}");
                assert_eq!(
                    crate::order::compare(value, later),
                    std::cmp::Ordering::Less,
                    "{value:?} < {later:?} in MongoDB's order"
                );
                let (mut down_first, mut down_later) = (Vec::new(), Vec::new());
                encode_descending(value, &mut down_first);
                encode_descending(later, &mut down_later);
                assert!(down_first > down_later, "{value:?} > {later:?} going down");
            }
        }
    }

    #[test]
    fn equal_values_of_every_type_have_the_same_bytes() {
        assert_eq!(bytes_of(&Bson::Int32(1)), bytes_of(&Bson::Double(1.0)));
        assert_eq!(bytes_of(&Bson::Int64(1)), bytes_of(&Bson::Double(1.0)));
        assert_eq!(bytes_of(&Bson::Double(-0.0)), bytes_of(&Bson::Int32(0)));
        assert_eq!(bytes_of(&bson!({ "a": 1 })), bytes_of(&bson!({ "a": 1.0 })));
        assert_eq!(bytes_of(&Bson::Symbol("x".into())), bytes_of(&Bson::String("x".into())));
        assert_ne!(bytes_of(&Bson::Int64(9_007_199_254_740_993)), bytes_of(&Bson::Double(9_007_199_254_740_992.0)));
    }

    #[test]
    fn the_keys_of_a_document() {
        assert_eq!(values(doc! { "key": { "a": 1 } }, doc! { "a": 5 }), vec![vec![bson!(5)]]);
        assert_eq!(values(doc! { "key": { "a": 1 } }, doc! {}), vec![vec![Bson::Null]]);
        assert_eq!(values(doc! { "key": { "a": 1 } }, doc! { "a": [1, 2, 1] }), vec![vec![bson!(1)], vec![bson!(2)]]);
        assert_eq!(values(doc! { "key": { "a": 1 } }, doc! { "a": [] }), vec![vec![Bson::Undefined]]);
        assert_eq!(values(doc! { "key": { "a": 1 } }, doc! { "a": [[1, 2]] }), vec![vec![bson!([1, 2])]]);
        assert_eq!(
            values(doc! { "key": { "a.b": 1 } }, doc! { "a": [{ "b": 1 }, { "c": 1 }, 3] }),
            vec![vec![bson!(1)], vec![Bson::Null]]
        );
        assert_eq!(values(doc! { "key": { "a.b": 1 } }, doc! { "a": [] }), vec![vec![Bson::Null]]);
        assert_eq!(values(doc! { "key": { "a.b": 1 } }, doc! { "a": 5 }), vec![vec![Bson::Null]]);
        assert_eq!(
            values(doc! { "key": { "a.x": 1, "a.y": 1 } }, doc! { "a": [{ "x": 1, "y": 2 }, { "x": 3, "y": 4 }] }),
            vec![vec![bson!(1), bson!(2)], vec![bson!(3), bson!(4)]]
        );
        assert_eq!(
            values(doc! { "key": { "u": 1, "t": -1 } }, doc! { "u": "x", "t": [1, 2] }),
            vec![vec![bson!("x"), bson!(1)], vec![bson!("x"), bson!(2)]]
        );
    }

    #[test]
    fn parallel_lists_sparse_and_partial_indexes() {
        let error =
            index(doc! { "key": { "a": 1, "b": 1 } }).keys_of(&doc! { "a": [1], "b": [2] }).expect_err("parallel");
        assert_eq!(error.code(), Some(171));
        let sparse = index(doc! { "key": { "a": 1, "b": 1 }, "sparse": true });
        assert!(sparse.keys_of(&doc! { "c": 1 }).expect("keys").is_empty());
        assert_eq!(sparse.keys_of(&doc! { "b": 1 }).expect("keys").len(), 1);
        let partial = index(
            doc! { "key": { "name": 1 }, "unique": true, "partialFilterExpression": { "name": { "$exists": true } } },
        );
        assert!(partial.keys_of(&doc! { "x": 1 }).expect("keys").is_empty());
        assert_eq!(partial.keys_of(&doc! { "name": "n" }).expect("keys").len(), 1);
        assert!(partial.unique);
    }

    #[test]
    fn specifications() {
        let spec = index(doc! { "key": { "createdAt": -1, "user": 1 }, "expireAfterSeconds": 0 });
        assert_eq!(spec.name, "createdAt_-1_user_1");
        assert_eq!(spec.fields, vec![("createdAt".to_owned(), true), ("user".to_owned(), false)]);
        assert_eq!(spec.expire_after_seconds, Some(0));
        assert!(matches!(IndexSpec::parse(&doc! { "key": { "t": "text" } }), Err(Error::Unsupported { .. })));
        assert!(matches!(IndexSpec::parse(&doc! { "key": { "$**": 1 } }), Err(Error::Unsupported { .. })));
        assert_eq!(IndexSpec::parse(&doc! { "key": {} }).map_err(|error| error.code()).err(), Some(Some(67)));
        // A collation changes what the index holds : refused, never kept as a simple index ; the simple one is none.
        let refused = IndexSpec::parse(
            &doc! { "key": { "name": 1 }, "unique": true, "collation": { "locale": "en", "strength": 2 } },
        );
        assert!(
            matches!(&refused, Err(Error::Unsupported { what: "index option", name }) if name.starts_with("collation")),
            "{refused:?}"
        );
        assert!(IndexSpec::parse(&doc! { "key": { "name": 1 }, "collation": { "locale": "simple" } }).is_ok());
    }
}
