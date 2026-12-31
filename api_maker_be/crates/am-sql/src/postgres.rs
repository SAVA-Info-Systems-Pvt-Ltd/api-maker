//! Values as the PostgreSQL driver of Node.js sends them, and columns as it reads them.
//!
//! `pg` sends every value of a statement as a text, without saying what type it is : the server decides that from
//! the statement (`prepareValue`). The rows come back as texts too, and `pg-types` turns the text of a column
//! into a value by the type of the column : a number for `int4`, a date for `timestamp`, the text itself for
//! what it does not know (`numeric`, `uuid`, `time`). Both are done here the same way.

use am_value::js::number::number_to_string;
use am_value::js::value::as_number;
use am_value::json5::number_value;
use bson::{Bson, doc};

/// A value of a statement as the text `pg` sends for it (`prepareValue`). `None` is `NULL`. `to_local` gives the
/// local time of a date, as the milliseconds it would be if it were UTC.
///
/// # Errors
///
/// For a value this port does not send yet (a regular expression, code).
pub fn prepare(value: &Bson, to_local: impl Fn(i64) -> i64 + Copy) -> Result<Option<String>, Unsupported> {
    Ok(Some(match value {
        Bson::Null | Bson::Undefined => return Ok(None),
        Bson::String(text) => text.clone(),
        Bson::Boolean(flag) => flag.to_string(),
        Bson::DateTime(date) => date_text(date.timestamp_millis(), to_local),
        Bson::Array(items) => array_text(items, to_local)?,
        Bson::Document(object) => am_value::json::document_to_string(object),
        Bson::ObjectId(id) => id.to_hex(),
        // Bytes as the text a `bytea` takes (`\x0102`) : `pg` sends a `Buffer` as these bytes.
        Bson::Binary(binary) => bytes_text(&binary.bytes),
        other => match as_number(other) {
            Some(number) => number_to_string(number),
            None => return Err(Unsupported),
        },
    }))
}

/// What the server says a value of a statement is (the type of its parameter, in the description of the
/// statement), as far as the text of the value depends on it : `pg` sends a list as an array of PostgreSQL
/// whatever the column is, which a JSON column and a vector refuse. A value of another type is sent as
/// [`prepare`] sends it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Typed {
    /// `json`, `jsonb` : a list or an object as its JSON text.
    Json,
    /// `bytea` : bytes, or the `Buffer` of JSON (`{ type: 'Buffer', data: [...] }`), as `\x0102`.
    Bytes,
    /// `vector` and `halfvec` of pgvector : a list of numbers as `[1,2,3]`.
    Vector,
    /// `sparsevec` of pgvector : a list of numbers, or `{ dimensions, indices, values }`, as `{1:1.5,3:2}/5`.
    SparseVector,
    /// `point` : `{ x, y }`, as a point is read, as `(x,y)`.
    Point,
    /// `circle` : `{ x, y, radius }`, as a circle is read, as `<(x,y),radius>`.
    Circle,
    /// `interval` : its parts, as an interval is read (`{ days: 1, hours: 2 }`), as `1 days 2 hours`.
    Interval,
    /// An array of PostgreSQL whose items are of this type.
    ArrayOf(Box<Typed>),
    /// Any other type.
    Other,
}

impl Typed {
    /// The type of a parameter of a type the server has from the start (an id below 16384), whose name is not
    /// needed. `None` for a type of an extension, which is known by its name ([`Typed::named`]).
    #[must_use]
    pub fn of_builtin(type_oid: u32) -> Option<Self> {
        Some(match type_oid {
            114 | 3802 => Self::Json,
            17 => Self::Bytes,
            199 | 3807 => Self::ArrayOf(Box::new(Self::Json)),
            1001 => Self::ArrayOf(Box::new(Self::Bytes)),
            600 => Self::Point,
            718 => Self::Circle,
            1186 => Self::Interval,
            1017 => Self::ArrayOf(Box::new(Self::Point)),
            719 => Self::ArrayOf(Box::new(Self::Circle)),
            1187 => Self::ArrayOf(Box::new(Self::Interval)),
            // Every other type of the server, arrays included : [`prepare`] writes a list as an array.
            oid if oid < FIRST_USER_OID => Self::Other,
            _ => return None,
        })
    }

    /// The type of a parameter by the name of its type, with the name of the type of its items for an array (the
    /// names `pg_type` has : `vector`, `_vector`).
    #[must_use]
    pub fn named(name: &str, items: Option<&str>) -> Self {
        let plain = |name: &str| match name {
            "json" | "jsonb" => Self::Json,
            "bytea" => Self::Bytes,
            "vector" | "halfvec" => Self::Vector,
            "sparsevec" => Self::SparseVector,
            _ => Self::Other,
        };
        match items {
            Some(items) if name.starts_with('_') => Self::ArrayOf(Box::new(plain(items))),
            _ => plain(name),
        }
    }
}

/// The first id of a type an extension or a person made : the types below it are the ones of the server.
pub const FIRST_USER_OID: u32 = 16_384;

/// A value of a statement as the text sent for a parameter of the type `typed` : what a list or an object is for a
/// JSON column, a vector of pgvector, bytes or an array of such ; everything else as [`prepare`] sends it.
///
/// # Errors
///
/// For a value this port does not send yet.
pub fn prepare_typed(
    value: &Bson,
    typed: &Typed,
    to_local: impl Fn(i64) -> i64 + Copy,
) -> Result<Option<String>, Unsupported> {
    // The JSON text of an object of such a form (what a schema which says the column holds texts makes of it) is
    // that object for a column which is not JSON.
    if let Bson::String(text) = value
        && !matches!(typed, Typed::Json | Typed::Other | Typed::ArrayOf(_))
        && let Some(object) = shaped_object_text(text)
    {
        return prepare_typed(&object, typed, to_local);
    }
    let written = match (typed, value) {
        (Typed::Json, Bson::Document(_) | Bson::Array(_)) => am_value::json::to_string(value),
        (Typed::Bytes, Bson::Document(_) | Bson::String(_)) => match buffer_of(value) {
            Some(bytes) => bytes_text(&bytes),
            None => return prepare(value, to_local),
        },
        (Typed::Vector, Bson::Array(_)) => am_value::json::to_string(value),
        (Typed::SparseVector, Bson::Array(_) | Bson::Document(_)) => match sparse_text(value) {
            Some(text) => text,
            None => am_value::json::to_string(value),
        },
        (Typed::Point, Bson::Document(object)) => match point_text(object) {
            Some(text) => text,
            None => return prepare(value, to_local),
        },
        (Typed::Circle, Bson::Document(object)) => match (point_text(object), object.get("radius").and_then(as_number))
        {
            (Some(point), Some(radius)) if object.len() == 3 => format!("<{point},{}>", number_to_string(radius)),
            _ => return prepare(value, to_local),
        },
        (Typed::Interval, Bson::Document(object)) => match interval_text(object) {
            Some(text) => text,
            None => return prepare(value, to_local),
        },
        (Typed::ArrayOf(items), Bson::Array(list)) => typed_array_text(list, items, to_local)?,
        _ => return prepare(value, to_local),
    };
    Ok(Some(written))
}

/// Whether the text of a value depends on the type of its parameter ([`prepare_typed`]) : a list (an array, a
/// JSON value or a vector), or an object of the form of bytes, a sparse vector, a point, a circle or an interval.
/// A statement without such a value is sent as `pg` sends it, without asking the server for its types first.
#[must_use]
pub fn wants_type(value: &Bson) -> bool {
    match value {
        Bson::Array(_) => true,
        // The JSON text of such an object : the object for a column of its kind, the text for any other column.
        Bson::String(text) => shaped_object_text(text).is_some(),
        Bson::Document(object) => {
            let sparse =
                object.len() == 3 && ["dimensions", "indices", "values"].iter().all(|key| object.contains_key(key));
            let point = point_text(object).is_some()
                && (object.len() == 2 || (object.len() == 3 && object.contains_key("radius")));
            buffer_bytes(value).is_some() || sparse || point || interval_text(object).is_some()
        }
        _ => false,
    }
}

/// `(x,y)` of a point read as `{ x, y }` (and of the center of a circle) : `None` without both numbers.
fn point_text(object: &bson::Document) -> Option<String> {
    let x = as_number(object.get("x")?)?;
    let y = as_number(object.get("y")?)?;
    Some(format!("({},{})", number_to_string(x), number_to_string(y)))
}

/// The parts of an interval read as an object (`postgres-interval` : `{ years, months, days, hours, minutes,
/// seconds, milliseconds }`, the ones which are zero left out) as the text of an interval. `None` for an object
/// with another key, or without any.
fn interval_text(object: &bson::Document) -> Option<String> {
    const UNITS: [(&str, &str); 7] = [
        ("years", "years"),
        ("months", "mons"),
        ("days", "days"),
        ("hours", "hours"),
        ("minutes", "minutes"),
        ("seconds", "seconds"),
        ("milliseconds", "milliseconds"),
    ];
    if object.is_empty() || object.keys().any(|key| !UNITS.iter().any(|(name, _)| name == key)) {
        return None;
    }
    let mut parts = Vec::with_capacity(object.len());
    for (name, unit) in UNITS {
        if let Some(value) = object.get(name) {
            parts.push(format!("{} {unit}", number_to_string(as_number(value)?)));
        }
    }
    Some(parts.join(" "))
}

/// A list as the text of an array of PostgreSQL whose items are of the type `items` : an item which is a value of
/// its own (a vector, a JSON value) is one item, quoted, not an array inside the array.
fn typed_array_text(list: &[Bson], items: &Typed, to_local: impl Fn(i64) -> i64 + Copy) -> Result<String, Unsupported> {
    let mut out = String::from("{");
    for (index, item) in list.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        match item {
            Bson::Null | Bson::Undefined => out.push_str("NULL"),
            Bson::Array(nested)
                if matches!(items, Typed::Other | Typed::Bytes | Typed::Point | Typed::Circle | Typed::Interval) =>
            {
                out.push_str(&typed_array_text(nested, items, to_local)?);
            }
            other => {
                let text = prepare_typed(other, items, to_local)?.unwrap_or_default();
                out.push('"');
                out.push_str(&text.replace('\\', "\\\\").replace('"', "\\\""));
                out.push('"');
            }
        }
    }
    out.push('}');
    Ok(out)
}

/// Bytes as the hexadecimal text of a `bytea` : `\x0aff`.
fn bytes_text(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(2 + bytes.len() * 2);
    text.push_str("\\x");
    for byte in bytes {
        text.push_str(&format!("{byte:02x}"));
    }
    text
}

/// The bytes of a `Buffer` as JSON writes it, `{ type: 'Buffer', data: [1, 2] }` : what the APIs answer bytes
/// with, so what they take for bytes. `None` for any other value.
#[must_use]
pub fn buffer_bytes(value: &Bson) -> Option<Vec<u8>> {
    let Bson::Document(object) = value else { return None };
    if object.len() != 2 || object.get_str("type").ok() != Some("Buffer") {
        return None;
    }
    let Ok(data) = object.get_array("data") else { return None };
    data.iter()
        .map(|item| {
            let number = as_number(item)?;
            (number.fract() == 0.0 && (0.0..=255.0).contains(&number)).then(|| {
                #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "checked to be a byte")]
                let byte = number as u8;
                byte
            })
        })
        .collect()
}

/// The bytes of a `Buffer` of JSON ([`buffer_bytes`]), or of its JSON text (what a schema which says the column
/// holds texts makes of it : `{"type":"Buffer","data":[1,2]}`). `None` for anything else.
#[must_use]
pub fn buffer_of(value: &Bson) -> Option<Vec<u8>> {
    match value {
        Bson::String(text) if is_buffer_text(text) => buffer_bytes(&am_value::json::parse(text).ok()?),
        other => buffer_bytes(other),
    }
}

/// The object a text is the JSON text of, when it is one of the forms [`prepare_typed`] gives another text for
/// (bytes, a sparse vector, a point, a circle, an interval) : its first key says so.
fn shaped_object_text(text: &str) -> Option<Bson> {
    const FIRST_KEYS: [&str; 15] = [
        "type",
        "data",
        "dimensions",
        "indices",
        "values",
        "x",
        "y",
        "radius",
        "years",
        "months",
        "days",
        "hours",
        "minutes",
        "seconds",
        "milliseconds",
    ];
    let rest = text.strip_prefix("{\"")?;
    let key = &rest[..rest.find('"')?];
    if !text.ends_with('}') || !FIRST_KEYS.contains(&key) {
        return None;
    }
    let object @ Bson::Document(_) = am_value::json::parse(text).ok()? else { return None };
    wants_type(&object).then_some(object)
}

/// Whether a text may be the JSON text of a `Buffer` : what JavaScript writes for one starts so, and what a language
/// which sorts the keys of a map writes (Go) starts with its bytes and ends with its type.
#[must_use]
pub fn is_buffer_text(text: &str) -> bool {
    text.starts_with(r#"{"type":"Buffer","data":["#)
        || (text.starts_with(r#"{"data":["#) && text.ends_with(r#"],"type":"Buffer"}"#))
}

/// A sparse vector of pgvector as its text, `{1:1.5,3:2}/5` (the places count from 1) : from all of its numbers
/// (`[1.5, 0, 2, 0, 0]`), or from `{ dimensions, indices, values }` (the places count from 0, as the clients of
/// pgvector have them). `None` for what is neither.
#[must_use]
pub fn sparse_text(value: &Bson) -> Option<String> {
    let mut pairs: Vec<(u64, f64)> = Vec::new();
    let dimensions = match value {
        Bson::Array(numbers) => {
            for (index, number) in numbers.iter().enumerate() {
                let number = as_number(number)?;
                if number != 0.0 {
                    pairs.push((index as u64, number));
                }
            }
            numbers.len() as u64
        }
        Bson::Document(object) => {
            let dimensions = as_number(object.get("dimensions")?)?;
            let indices = object.get_array("indices").ok()?;
            let values = object.get_array("values").ok()?;
            if indices.len() != values.len() || dimensions.fract() != 0.0 || dimensions < 0.0 {
                return None;
            }
            for (index, number) in indices.iter().zip(values) {
                let index = as_number(index)?;
                if index.fract() != 0.0 || index < 0.0 {
                    return None;
                }
                #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a whole place, checked")]
                pairs.push((index as u64, as_number(number)?));
            }
            #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a whole count, checked")]
            {
                dimensions as u64
            }
        }
        _ => return None,
    };
    let inner: Vec<String> =
        pairs.iter().map(|(index, number)| format!("{}:{}", index + 1, number_to_string(*number))).collect();
    Some(format!("{{{}}}/{dimensions}", inner.join(",")))
}

/// The value of a column of a type of an extension, by the name of the type (`pg_type`) and the name of the type of
/// its items for an array. `None` for a type which is read as its text, as `pg-types` reads every type it does
/// not know.
#[must_use]
pub fn parse_named(name: &str, items: Option<&str>, text: &str) -> Option<Bson> {
    let read = |name: &str, text: &str| -> Option<Bson> {
        match name {
            "vector" | "halfvec" => parse_vector(text),
            "sparsevec" => parse_sparse(text),
            _ => None,
        }
    };
    match items {
        Some(items @ ("vector" | "halfvec" | "sparsevec")) if name.starts_with('_') => {
            parse_array(text, &|item| read(items, item).ok_or(Unsupported)).ok()
        }
        Some(_) => None,
        None => read(name, text),
    }
}

/// A vector of pgvector from its text, `[1,2.5,3]` : the list of its numbers.
fn parse_vector(text: &str) -> Option<Bson> {
    let inner = text.trim().strip_prefix('[')?.strip_suffix(']')?;
    if inner.trim().is_empty() {
        return Some(Bson::Array(Vec::new()));
    }
    inner
        .split(',')
        .map(|number| number.trim().parse::<f64>().ok().map(number_value))
        .collect::<Option<Vec<_>>>()
        .map(Bson::Array)
}

/// A sparse vector of pgvector from its text, `{1:1.5,3:2}/5` : `{ dimensions, indices, values }`, the places
/// counted from 0 as the clients of pgvector have them.
fn parse_sparse(text: &str) -> Option<Bson> {
    let (pairs, dimensions) = text.trim().rsplit_once('/')?;
    let dimensions = dimensions.trim().parse::<u64>().ok()?;
    let inner = pairs.trim().strip_prefix('{')?.strip_suffix('}')?;
    let mut indices = Vec::new();
    let mut values = Vec::new();
    for pair in inner.split(',').filter(|pair| !pair.trim().is_empty()) {
        let (index, number) = pair.split_once(':')?;
        let index = index.trim().parse::<u64>().ok()?.checked_sub(1)?;
        #[expect(clippy::cast_precision_loss, reason = "a place of a vector, far below 2^53")]
        indices.push(number_value(index as f64));
        values.push(number_value(number.trim().parse::<f64>().ok()?));
    }
    #[expect(clippy::cast_precision_loss, reason = "a count of dimensions, far below 2^53")]
    let dimensions = number_value(dimensions as f64);
    Some(Bson::Document(doc! { "dimensions": dimensions, "indices": indices, "values": values }))
}

/// A form of value or a type of column which is not handled here yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unsupported;

/// A date as `2024-02-29T10:20:30.123+05:30` : the local time, with how far it is from UTC.
fn date_text(millis: i64, to_local: impl Fn(i64) -> i64) -> String {
    let local = to_local(millis);
    let offset = local.saturating_sub(millis).div_euclid(60_000);
    let days = local.div_euclid(86_400_000);
    let of_day = local.rem_euclid(86_400_000);
    let (year, month, day) = civil_from_days(days);
    let (year, era) = if year < 1 { (year.abs() + 1, " BC") } else { (year, "") };
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}{}{:02}:{:02}{era}",
        of_day / 3_600_000,
        of_day / 60_000 % 60,
        of_day / 1000 % 60,
        of_day % 1000,
        if offset < 0 { '-' } else { '+' },
        offset.abs() / 60,
        offset.abs() % 60,
    )
}

/// The day of the proleptic Gregorian calendar a number of days after 1970-01-01 is.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_from_march = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_from_march + 2) / 5 + 1;
    let month = if month_from_march < 10 { month_from_march + 3 } else { month_from_march - 9 };
    (year_of_era + era * 400 + i64::from(month <= 2), month, day)
}

/// A list as the text of an array of PostgreSQL : `{"a","b",NULL,{"c"}}` (`arrayString`).
fn array_text(items: &[Bson], to_local: impl Fn(i64) -> i64 + Copy) -> Result<String, Unsupported> {
    let mut out = String::from("{");
    for (index, item) in items.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        match item {
            Bson::Null | Bson::Undefined => out.push_str("NULL"),
            Bson::Array(nested) => out.push_str(&array_text(nested, to_local)?),
            other => {
                let text = prepare(other, to_local)?.unwrap_or_default();
                out.push('"');
                out.push_str(&text.replace('\\', "\\\\").replace('"', "\\\""));
                out.push('"');
            }
        }
    }
    out.push('}');
    Ok(out)
}

/// The value of a column from its text, by the type of the column (the text parsers of `pg-types`, with the
/// `int8` of the Node.js backend, which reads it as a number).
///
/// # Errors
///
/// For a type whose value is not read here yet (points, circles, intervals, some arrays).
pub fn parse(type_oid: u32, text: &str, to_utc: impl Fn(i64) -> i64 + Copy) -> Result<Bson, Unsupported> {
    Ok(match type_oid {
        20 | 21 | 23 | 26 => parse_int(text),
        700 | 701 => parse_float(text),
        16 => Bson::Boolean(parse_bool(text)),
        1082 | 1114 | 1184 => parse_date(text, to_utc),
        17 => parse_bytes(text)?,
        114 | 3802 => am_value::json::parse(text).map_err(|_| Unsupported)?,
        1000 => parse_array(text, &|item| Ok(Bson::Boolean(parse_bool(item))))?,
        1005 | 1007 | 1028 => parse_array(text, &|item| Ok(parse_int(item)))?,
        // The numbers of an array of `int8` stay texts.
        1016 => parse_array(text, &|item| Ok(Bson::String(item.trim().to_owned())))?,
        1021 | 1022 | 1231 => parse_array(text, &|item| Ok(parse_float(item)))?,
        1014 | 1015 | 1008 | 1009 | 1040 | 1041 | 651 | 3907 | 2951 | 791 | 1183 | 1270 => {
            parse_array(text, &|item| Ok(Bson::String(item.to_owned())))?
        }
        1115 | 1182 | 1185 => parse_array(text, &|item| Ok(parse_date(item, to_utc)))?,
        199 | 3807 => parse_array(text, &|item| am_value::json::parse(item).map_err(|_| Unsupported))?,
        600 => parse_point(text),
        718 => parse_circle(text),
        1017 => parse_array(text, &|item| Ok(parse_point(item)))?,
        1186 => parse_interval(text),
        1187 => parse_array(text, &|item| Ok(parse_interval(item)))?,
        1001 => parse_array(text, &parse_bytes)?,
        _ => Bson::String(text.to_owned()),
    })
}

/// Whether a column of this type of PostgreSQL itself is a whole number for [`parse`].
#[must_use]
pub const fn is_integer(type_oid: u32) -> bool {
    matches!(type_oid, 20 | 21 | 23 | 26)
}

/// Whether [`parse`] gives the text of a column of this type as it is : every type of PostgreSQL itself it reads in no other
/// way (a test holds the two against each other).
#[must_use]
pub const fn is_text(type_oid: u32) -> bool {
    type_oid < FIRST_USER_OID
        && !is_integer(type_oid)
        && !matches!(
            type_oid,
            16 | 17
                | 114
                | 199
                | 600
                | 651
                | 700
                | 701
                | 718
                | 791
                | 1000
                | 1001
                | 1005
                | 1007
                | 1008
                | 1009
                | 1014
                | 1015
                | 1016
                | 1017
                | 1021
                | 1022
                | 1028
                | 1040
                | 1041
                | 1082
                | 1114
                | 1115
                | 1182
                | 1183
                | 1184
                | 1185
                | 1186
                | 1187
                | 1231
                | 1270
                | 2951
                | 3802
                | 3807
                | 3907
        )
}

/// `parsePoint` : `(x,y)` as `{ x, y }`, `null` for what does not start with `(`.
fn parse_point(text: &str) -> Bson {
    if !text.starts_with('(') {
        return Bson::Null;
    }
    // `value.substring(1, value.length - 1).split(',')`, in units of UTF-16.
    let units: Vec<u16> = text.encode_utf16().collect();
    let inner = String::from_utf16_lossy(units.get(1..units.len().saturating_sub(1).max(1)).unwrap_or_default());
    let mut parts = inner.split(',');
    let x = parts.next().map_or(Bson::Double(f64::NAN), parse_float);
    let y = parts.next().map_or(Bson::Double(f64::NAN), parse_float);
    Bson::Document(doc! { "x": x, "y": y })
}

/// `parseCircle` : `<(x,y),r>` as `{ x, y, radius }`. What follows the second letter is read as it is : the
/// point up to its `)`, then the radius without its commas, up to the last letter.
fn parse_circle(text: &str) -> Bson {
    let units: Vec<u16> = text.encode_utf16().collect();
    // `value[0] !== '<' && value[1] !== '('` : only a text which has neither is nothing.
    if units.first() != Some(&u16::from(b'<')) && units.get(1) != Some(&u16::from(b'(')) {
        return Bson::Null;
    }
    let mut point: Vec<u16> = vec![u16::from(b'(')];
    let mut radius: Vec<u16> = Vec::new();
    let mut point_parsed = false;
    for &unit in units.iter().take(units.len().saturating_sub(1)).skip(2) {
        if !point_parsed {
            point.push(unit);
        }
        if unit == u16::from(b')') {
            point_parsed = true;
            continue;
        } else if !point_parsed || unit == u16::from(b',') {
            continue;
        }
        radius.push(unit);
    }
    let mut circle = match parse_point(&String::from_utf16_lossy(&point)) {
        Bson::Document(point) => point,
        _ => bson::Document::new(),
    };
    circle.insert("radius", parse_float(&String::from_utf16_lossy(&radius)));
    Bson::Document(circle)
}

/// The pattern of `postgres-interval` 1.2 : years, months and days, then a time with its sign. It is not
/// anchored, and every part may be missing.
static INTERVAL: std::sync::LazyLock<Option<regress::Regex>> = std::sync::LazyLock::new(|| {
    regress::Regex::new(
        r"(([+-]?\d+)\s+years?)?\s*(([+-]?\d+)\s+mons?)?\s*(([+-]?\d+)\s+days?)?\s*(([+-])?([\d]*):(\d\d):(\d\d)\.?(\d{1,6})?)?",
    )
    .ok()
});

/// `postgres-interval` : the parts of an interval which are not zero (`{ years, months, days, hours, minutes,
/// seconds, milliseconds }`); a negative time makes its parts negative.
fn parse_interval(text: &str) -> Bson {
    let mut interval = bson::Document::new();
    let Some(pattern) = INTERVAL.as_ref() else { return Bson::Document(interval) };
    if text.is_empty() {
        return Bson::Document(interval);
    }
    let Some(found) = pattern.find(text) else { return Bson::Document(interval) };
    let group = |index: usize| found.group(index).map(|range| &text[range]);
    let negative = group(8) == Some("-");
    for (name, index) in
        [("years", 2), ("months", 4), ("days", 6), ("hours", 9), ("minutes", 10), ("seconds", 11), ("milliseconds", 12)]
    {
        let Some(digits) = group(index).filter(|digits| !digits.is_empty()) else { continue };
        let value = if name == "milliseconds" {
            // Microseconds, the zeros at their end left out : `parseInt(padded, 10) / 1000`.
            let padded = format!("{digits}{}", &"000000"[digits.len().min(6)..]);
            as_number(&parse_int(&padded)).unwrap_or(f64::NAN) / 1000.0
        } else {
            as_number(&parse_int(digits)).unwrap_or(f64::NAN)
        };
        // No zeros (`!value` : and no NaN).
        if value == 0.0 || value.is_nan() {
            continue;
        }
        let negated = negative && matches!(name, "hours" | "minutes" | "seconds" | "milliseconds");
        interval.insert(name, number_value(if negated { -value } else { value }));
    }
    Bson::Document(interval)
}

/// `parseInt(text, 10)`
fn parse_int(text: &str) -> Bson {
    let trimmed = text.trim_start();
    let (sign, digits) = match trimmed.strip_prefix('-') {
        Some(rest) => (-1.0, rest),
        None => (1.0, trimmed.strip_prefix('+').unwrap_or(trimmed)),
    };
    let length = digits.bytes().take_while(u8::is_ascii_digit).count();
    if length == 0 {
        return Bson::Double(f64::NAN);
    }
    number_value(sign * digits[..length].parse::<f64>().unwrap_or(f64::NAN))
}

/// `parseFloat(text)`
fn parse_float(text: &str) -> Bson {
    let trimmed = text.trim_start();
    match trimmed {
        "NaN" => return Bson::Double(f64::NAN),
        "Infinity" => return Bson::Double(f64::INFINITY),
        "-Infinity" => return Bson::Double(f64::NEG_INFINITY),
        _ => {}
    }
    // The longest start of the text which is a number.
    let bytes = trimmed.as_bytes();
    let mut end = 0;
    let mut seen_digit = false;
    let mut seen_dot = false;
    let mut seen_exponent = false;
    while end < bytes.len() {
        match bytes[end] {
            b'0'..=b'9' => seen_digit = true,
            b'+' | b'-' if end == 0 || matches!(bytes[end - 1], b'e' | b'E') => {}
            b'.' if !seen_dot && !seen_exponent => seen_dot = true,
            b'e' | b'E' if seen_digit && !seen_exponent => seen_exponent = true,
            _ => break,
        }
        end += 1;
    }
    let mut number = &trimmed[..end];
    while !number.is_empty() && number.parse::<f64>().is_err() {
        number = &number[..number.len() - 1];
    }
    number_value(number.parse::<f64>().unwrap_or(f64::NAN))
}

fn parse_bool(text: &str) -> bool {
    matches!(text, "TRUE" | "t" | "true" | "y" | "yes" | "on" | "1")
}

/// The most digits the year of a date has.
const MOST_YEAR_DIGITS: usize = 8;

/// A date or a time stamp (`postgres-date`). A date alone and a time without a zone are of the time zone of
/// the process. What is no date is `null`, and so is `infinity`, which is no number JSON has.
fn parse_date(text: &str, to_utc: impl Fn(i64) -> i64) -> Bson {
    let bytes = text.as_bytes();
    let digits = |from: usize, length: usize| -> Option<i64> {
        let part = text.get(from..from + length)?;
        part.bytes().all(|byte| byte.is_ascii_digit()).then(|| part.parse().ok()).flatten()
    };
    // The year is one digit or more, then `-MM-DD`. A year of more digits than these is of no time stamp (the last
    // year of one is 294276, the last of a date 5874897), and its milliseconds are more than a number counts.
    let year_length = bytes.iter().take_while(|byte| byte.is_ascii_digit()).count();
    if year_length > MOST_YEAR_DIGITS {
        return Bson::Null;
    }
    let (Some(year), Some(month), Some(day)) =
        (digits(0, year_length).filter(|_| year_length > 0), digits(year_length + 1, 2), digits(year_length + 4, 2))
    else {
        return Bson::Null;
    };
    if bytes.get(year_length) != Some(&b'-') || bytes.get(year_length + 3) != Some(&b'-') {
        return Bson::Null;
    }
    let rest = &text[year_length + 6..];
    let before_christ = text.ends_with(" BC");
    let year = if before_christ { -(year - 1) } else { year };
    let day_millis = |year: i64, month: i64, day: i64| -> i64 {
        // Counted like `Date.UTC`, without its reading of the years 0 to 99 as 1900 to 1999.
        let months = year * 12 + (month - 1);
        let (year, month0) = (months.div_euclid(12), months.rem_euclid(12));
        (days_from_civil(year, month0 + 1, 1) + day - 1) * 86_400_000
    };

    if rest.is_empty() || rest == " BC" {
        return date_of(to_utc(day_millis(year, month, day)));
    }
    // ` HH:MM:SS[.fraction][zone]`
    let time = rest.strip_prefix(' ').unwrap_or("");
    let at = |from: usize| time.get(from..from + 2).and_then(|part| part.parse::<i64>().ok());
    let (Some(hour), Some(minute), Some(second)) = (at(0), at(3), at(6)) else { return Bson::Null };
    if time.as_bytes().get(2) != Some(&b':') || time.as_bytes().get(5) != Some(&b':') {
        return Bson::Null;
    }
    let after_seconds = &time[8..];
    let fraction_length =
        after_seconds.strip_prefix('.').map_or(0, |digits| 1 + digits.bytes().take_while(u8::is_ascii_digit).count());
    let millis = if fraction_length > 1 {
        // `1000 * parseFloat('.123456')` : a time of JavaScript keeps what is whole of it.
        let fraction: f64 = after_seconds[..fraction_length].parse().unwrap_or(0.0);
        #[expect(clippy::cast_possible_truncation, reason = "below 1000")]
        let millis = (1000.0 * fraction).trunc() as i64;
        millis
    } else {
        0
    };
    let as_utc = day_millis(year, month, day) + hour * 3_600_000 + minute * 60_000 + second * 1000 + millis;
    match zone_offset(text, time) {
        Some(offset) => date_of(as_utc - offset),
        None => date_of(to_utc(as_utc)),
    }
}

/// How far the zone of a time stamp is from UTC, in milliseconds (`timeZoneOffset`). `None` without a zone.
fn zone_offset(whole: &str, time: &str) -> Option<i64> {
    if whole.ends_with("+00") {
        return Some(0);
    }
    let bytes = time.as_bytes();
    let at = bytes.iter().position(|byte| matches!(byte, b'Z' | b'+' | b'-'))?;
    if bytes[at] == b'Z' {
        return Some(0);
    }
    let mut parts = [0_i64; 3];
    let mut cursor = at + 1;
    for part in &mut parts {
        match time.get(cursor..cursor + 2).and_then(|digits| digits.parse::<i64>().ok()) {
            Some(number) => {
                *part = number;
                cursor += 2;
                if bytes.get(cursor) == Some(&b':') {
                    cursor += 1;
                }
            }
            None => break,
        }
    }
    let seconds = parts[0] * 3600 + parts[1] * 60 + parts[2];
    Some(if bytes[at] == b'-' { -seconds * 1000 } else { seconds * 1000 })
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let month_from_march = if month > 2 { month - 3 } else { month + 9 };
    let day_of_year = (153 * month_from_march + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

fn date_of(millis: i64) -> Bson {
    Bson::DateTime(bson::DateTime::from_millis(millis))
}

/// The bytes of a `bytea` column, as the `Buffer` JSON writes : `{ type: 'Buffer', data: [...] }`.
fn parse_bytes(text: &str) -> Result<Bson, Unsupported> {
    let units: Vec<u16> = text.encode_utf16().collect();
    let bytes: Vec<u8> = match units.strip_prefix(&[u16::from(b'\\'), u16::from(b'x')]) {
        // The hex form : `Buffer.from(hex, 'hex')` reads pairs up to the first which is not one, and leaves out a
        // last digit alone.
        Some(hex) => {
            let digit = |unit: u16| char::from_u32(u32::from(unit)).and_then(|letter| letter.to_digit(16));
            let mut bytes = Vec::with_capacity(hex.len() / 2);
            for [first, second] in hex.as_chunks::<2>().0 {
                let (Some(high), Some(low)) = (digit(*first), digit(*second)) else { break };
                bytes.push(u8::try_from(high * 16 + low).unwrap_or_default());
            }
            bytes
        }
        // The escape form : `\ddd` in octal, `\\` a backslash, every other letter as it is; then the letters as
        // bytes (`'binary'`).
        None => {
            let backslash = u16::from(b'\\');
            let octal = |unit: u16| (u16::from(b'0')..=u16::from(b'7')).contains(&unit);
            let mut letters: Vec<u16> = Vec::with_capacity(units.len());
            let mut at = 0;
            while at < units.len() {
                if units[at] != backslash {
                    letters.push(units[at]);
                    at += 1;
                } else if units.get(at + 1..at + 4).is_some_and(|digits| digits.iter().all(|unit| octal(*unit))) {
                    let code =
                        units[at + 1..at + 4].iter().fold(0_u16, |code, unit| code * 8 + (unit - u16::from(b'0')));
                    letters.push(code);
                    at += 4;
                } else {
                    let mut backslashes = 1;
                    while units.get(at + backslashes) == Some(&backslash) {
                        backslashes += 1;
                    }
                    letters.extend(std::iter::repeat_n(backslash, backslashes / 2));
                    at += backslashes / 2 * 2;
                    // A backslash alone is read again and again by the Node.js backend, which never ends : it is
                    // left out here.
                    if backslashes == 1 {
                        at += 1;
                    }
                }
            }
            #[expect(clippy::cast_possible_truncation, reason = "`latin1` keeps the low byte of each letter")]
            letters.into_iter().map(|unit| unit as u8).collect()
        }
    };
    let data: Vec<Bson> = bytes.into_iter().map(|byte| Bson::Int32(i32::from(byte))).collect();
    Ok(Bson::Document(doc! { "type": "Buffer", "data": data }))
}

/// The items of the text of an array (`postgres-array`), each made a value by `item`.
fn parse_array(text: &str, item: &dyn Fn(&str) -> Result<Bson, Unsupported>) -> Result<Bson, Unsupported> {
    if text.is_empty() {
        return Ok(Bson::Null);
    }
    let letters: Vec<char> = text.chars().collect();
    let mut position = 0;
    // `[1:3]={...}` : the bounds of the array are not part of its items.
    if letters.first() == Some(&'[') {
        while position < letters.len() {
            let letter = letters[position];
            position += if letter == '\\' { 2 } else { 1 };
            if letter == '=' {
                break;
            }
        }
    }
    let (entries, _) = array_entries(&letters, position, item, false)?;
    Ok(Bson::Array(entries))
}

fn array_entries(
    letters: &[char],
    start: usize,
    item: &dyn Fn(&str) -> Result<Bson, Unsupported>,
    nested: bool,
) -> Result<(Vec<Bson>, usize), Unsupported> {
    let mut entries: Vec<Bson> = Vec::new();
    let mut recorded = String::new();
    let mut dimension = 0;
    let mut quote = false;
    let mut position = start;
    let new_entry = |recorded: &mut String, entries: &mut Vec<Bson>, quoted: bool| -> Result<(), Unsupported> {
        if !recorded.is_empty() || quoted {
            let entry = std::mem::take(recorded);
            entries.push(if entry == "NULL" && !quoted { Bson::Null } else { item(&entry)? });
        }
        Ok(())
    };
    while position < letters.len() {
        let mut letter = letters[position];
        position += 1;
        let escaped = letter == '\\';
        if escaped {
            letter = *letters.get(position).ok_or(Unsupported)?;
            position += 1;
        }
        if letter == '{' && !quote && !escaped {
            dimension += 1;
            if dimension > 1 {
                let (inner, end) = array_entries(letters, position - 1, item, true)?;
                entries.push(Bson::Array(inner));
                position = end;
                dimension -= 1;
            }
        } else if letter == '}' && !quote && !escaped {
            dimension -= 1;
            if dimension == 0 {
                new_entry(&mut recorded, &mut entries, false)?;
                if nested {
                    return Ok((entries, position));
                }
            }
        } else if letter == '"' && !escaped {
            if quote {
                new_entry(&mut recorded, &mut entries, true)?;
            }
            quote = !quote;
        } else if letter == ',' && !quote && !escaped {
            new_entry(&mut recorded, &mut entries, false)?;
        } else {
            recorded.push(letter);
        }
    }
    if dimension == 0 { Ok((entries, position)) } else { Err(Unsupported) }
}

#[cfg(test)]
mod tests {
    use bson::bson;

    use super::*;

    fn text_of(value: &Bson) -> Option<String> {
        prepare(value, |millis| millis + 19_800_000).expect("a value which is sent")
    }

    fn read(type_oid: u32, text: &str) -> Bson {
        parse(type_oid, text, |millis| millis - 19_800_000).expect("a type which is read")
    }

    fn date(text: &str) -> Bson {
        Bson::DateTime(bson::DateTime::parse_rfc3339_str(text).expect("a date"))
    }

    #[test]
    fn values_are_sent_as_texts() {
        assert_eq!(text_of(&bson!("a")).as_deref(), Some("a"));
        assert_eq!(text_of(&bson!(5)).as_deref(), Some("5"));
        assert_eq!(text_of(&bson!(1.5)).as_deref(), Some("1.5"));
        assert_eq!(text_of(&bson!(true)).as_deref(), Some("true"));
        assert_eq!(text_of(&bson!(null)), None);
        assert_eq!(text_of(&Bson::Undefined), None);
        assert_eq!(text_of(&date("2020-01-02T03:04:05.678Z")).as_deref(), Some("2020-01-02T08:34:05.678+05:30"));
        assert_eq!(text_of(&bson!({ "a": [1, "x"] })).as_deref(), Some(r#"{"a":[1,"x"]}"#));
        assert_eq!(
            text_of(&bson!([1, "a\"b", null, ["c\\d"], true])).as_deref(),
            Some(r#"{"1","a\"b",NULL,{"c\\d"},"true"}"#)
        );
    }

    /// Who writes a column without reading it first ([`is_text`], [`is_integer`]) writes what [`parse`] reads.
    #[test]
    fn a_column_which_is_its_text_is_one_no_reader_changes() {
        for type_oid in 0..FIRST_USER_OID {
            // (`{x` is no array, no JSON and no number, and starts no point, no circle and no bytes.)
            let is_same = ["{x", "", "7"].iter().all(|text| {
                parse(type_oid, text, |millis| millis).is_ok_and(|value| value == Bson::String((*text).to_owned()))
            });
            assert_eq!(is_text(type_oid), is_same, "{type_oid}");
            let is_number =
                parse(type_oid, "12abc", |millis| millis) == Ok(bson!(12)) && type_oid != 700 && type_oid != 701;
            assert_eq!(is_integer(type_oid), is_number, "{type_oid}");
        }
        assert!(!is_text(FIRST_USER_OID) && !is_integer(FIRST_USER_OID));
    }

    #[test]
    fn columns_are_read_by_their_type() {
        assert_eq!(read(23, "42"), bson!(42));
        assert_eq!(read(20, "9007199254740993"), Bson::Double(9_007_199_254_740_992.0));
        assert_eq!(read(701, "1.5"), bson!(1.5));
        assert_eq!(read(700, "3"), bson!(3));
        assert_eq!(read(16, "t"), bson!(true));
        assert_eq!(read(16, "f"), bson!(false));
        assert_eq!(read(1700, "12.50"), bson!("12.50"));
        assert_eq!(read(25, "text"), bson!("text"));
        assert_eq!(read(2950, "a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11"), bson!("a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11"));
        assert_eq!(read(114, r#"{"a":[1,2]}"#), bson!({ "a": [1, 2] }));
        assert_eq!(read(17, "\\x00ff"), bson!({ "type": "Buffer", "data": [0, 255] }));
        assert_eq!(read(1186, "1 day -00:00:01.5"), bson!({ "days": 1, "seconds": -1, "milliseconds": -500 }));
        assert_eq!(read(600, "(1,-2.5)"), bson!({ "x": 1, "y": -2.5 }));
        assert_eq!(read(718, "<(1,2),3>"), bson!({ "x": 1, "y": 2, "radius": 3 }));
        assert_eq!(read(1001, r#"{"\\x01",NULL}"#), bson!([{ "type": "Buffer", "data": [1] }, null]));
    }

    #[test]
    fn dates_are_read_as_postgres_date_reads_them() {
        // A date alone and a time without a zone are local.
        assert_eq!(read(1082, "2020-01-02"), date("2020-01-01T18:30:00Z"));
        assert_eq!(read(1114, "2020-01-02 03:04:05"), date("2020-01-01T21:34:05Z"));
        assert_eq!(read(1114, "2020-01-02 03:04:05.6789"), date("2020-01-01T21:34:05.678Z"));
        assert_eq!(read(1184, "2020-01-02 03:04:05.5+00"), date("2020-01-02T03:04:05.5Z"));
        assert_eq!(read(1184, "2020-01-02 03:04:05+05:30"), date("2020-01-01T21:34:05Z"));
        assert_eq!(read(1184, "2020-01-02 03:04:05-08"), date("2020-01-02T11:04:05Z"));
        assert_eq!(read(1082, "nonsense"), bson!(null));
        assert_eq!(read(1114, "infinity"), bson!(null));
    }

    #[test]
    fn arrays_are_read_item_by_item() {
        assert_eq!(read(1007, "{1,2,NULL}"), bson!([1, 2, null]));
        assert_eq!(read(1009, r#"{a,"b c","d\"e",NULL,"NULL"}"#), bson!(["a", "b c", "d\"e", null, "NULL"]));
        assert_eq!(read(1007, "{{1,2},{3,4}}"), bson!([[1, 2], [3, 4]]));
        assert_eq!(read(1016, "{1,9007199254740993}"), bson!(["1", "9007199254740993"]));
        assert_eq!(read(1000, "{t,f}"), bson!([true, false]));
        assert_eq!(read(1022, "{1.5,2}"), bson!([1.5, 2]));
        assert_eq!(read(1009, "{}"), bson!([]));
        assert_eq!(read(1007, "[0:1]={5,6}"), bson!([5, 6]));
        assert_eq!(read(1009, ""), bson!(null));
    }

    #[test]
    fn bytes_are_sent_as_the_text_of_a_bytea() {
        let bytes = Bson::Binary(bson::Binary { subtype: bson::spec::BinarySubtype::Generic, bytes: vec![0, 10, 255] });
        assert_eq!(text_of(&bytes).as_deref(), Some("\\x000aff"));
        assert_eq!(buffer_bytes(&bson!({ "type": "Buffer", "data": [1, 2, 255] })), Some(vec![1, 2, 255]));
        assert_eq!(buffer_bytes(&bson!({ "data": [0], "type": "Buffer" })), Some(vec![0]));
        // Anything else is no `Buffer` : another key, a number which is no byte, another type.
        assert_eq!(buffer_bytes(&bson!({ "type": "Buffer", "data": [1], "x": 1 })), None);
        assert_eq!(buffer_bytes(&bson!({ "type": "Buffer", "data": [256] })), None);
        assert_eq!(buffer_bytes(&bson!({ "type": "Buffer", "data": [1.5] })), None);
        assert_eq!(buffer_bytes(&bson!({ "type": "buffer", "data": [1] })), None);
        assert_eq!(buffer_bytes(&bson!([1, 2])), None);
        // The JSON text of one, as a schema which says the column holds texts makes it.
        assert_eq!(buffer_of(&bson!(r#"{"type":"Buffer","data":[7,8]}"#)), Some(vec![7, 8]));
        // Its keys sorted, as Go writes a map.
        assert_eq!(buffer_of(&bson!(r#"{"data":[7,8],"type":"Buffer"}"#)), Some(vec![7, 8]));
        assert_eq!(buffer_of(&bson!({ "data": [7], "type": "Buffer" })), Some(vec![7]));
        assert_eq!(buffer_of(&bson!(r#"{"data":[7,8],"type":"Other"}"#)), None);
        assert_eq!(buffer_of(&bson!(r#"{"type":"Buffer","data":[7,"x"]}"#)), None);
        assert_eq!(buffer_of(&bson!("abc")), None);
    }

    #[test]
    fn values_are_sent_as_the_type_of_their_parameter_takes_them() {
        let typed = |value: &Bson, typed: &Typed| {
            prepare_typed(value, typed, |millis| millis + 19_800_000).expect("a value which is sent")
        };
        // A list is JSON for a JSON column, and an array of PostgreSQL for the others.
        assert_eq!(typed(&bson!([1, { "a": "x" }]), &Typed::Json).as_deref(), Some(r#"[1,{"a":"x"}]"#));
        assert_eq!(typed(&bson!({ "a": [1] }), &Typed::Json).as_deref(), Some(r#"{"a":[1]}"#));
        assert_eq!(typed(&bson!("[1]"), &Typed::Json).as_deref(), Some("[1]"));
        assert_eq!(typed(&bson!([1, 2]), &Typed::Other).as_deref(), Some(r#"{"1","2"}"#));
        assert_eq!(typed(&bson!(null), &Typed::Json), None);
        // A vector of pgvector.
        assert_eq!(typed(&bson!([1, 2.5, -3e-7]), &Typed::Vector).as_deref(), Some("[1,2.5,-3e-7]"));
        assert_eq!(typed(&bson!("[1,2]"), &Typed::Vector).as_deref(), Some("[1,2]"));
        // A sparse vector from all of its numbers, or from its places and numbers.
        assert_eq!(typed(&bson!([1.5, 0, 2, 0, 0]), &Typed::SparseVector).as_deref(), Some("{1:1.5,3:2}/5"));
        let sparse = bson!({ "dimensions": 5, "indices": [0, 2], "values": [1.5, 2] });
        assert_eq!(typed(&sparse, &Typed::SparseVector).as_deref(), Some("{1:1.5,3:2}/5"));
        assert_eq!(typed(&bson!([0, 0]), &Typed::SparseVector).as_deref(), Some("{}/2"));
        assert_eq!(typed(&bson!("{1:1}/3"), &Typed::SparseVector).as_deref(), Some("{1:1}/3"));
        // A shape it is not : its JSON, which the server refuses with its own words.
        assert_eq!(typed(&bson!({ "indices": [0] }), &Typed::SparseVector).as_deref(), Some(r#"{"indices":[0]}"#));
        // Bytes.
        let buffer = bson!({ "type": "Buffer", "data": [222, 173] });
        assert_eq!(typed(&buffer, &Typed::Bytes).as_deref(), Some("\\xdead"));
        let text = bson!(r#"{"type":"Buffer","data":[222,173]}"#);
        assert_eq!(typed(&text, &Typed::Bytes).as_deref(), Some("\\xdead"));
        assert_eq!(typed(&bson!(r#"{"x":1,"y":2}"#), &Typed::Point).as_deref(), Some("(1,2)"));
        assert_eq!(typed(&bson!(r#"{"days":1}"#), &Typed::Interval).as_deref(), Some("1 days"));
        let sparse = bson!(r#"{"dimensions":3,"indices":[1],"values":[5]}"#);
        assert_eq!(typed(&sparse, &Typed::SparseVector).as_deref(), Some("{2:5}/3"));
        // For a JSON column the text is JSON already : it goes as it is.
        assert_eq!(typed(&bson!(r#"{"x":1,"y":2}"#), &Typed::Json).as_deref(), Some(r#"{"x":1,"y":2}"#));
        assert_eq!(typed(&text, &Typed::Json).as_deref(), Some(r#"{"type":"Buffer","data":[222,173]}"#));
        assert_eq!(typed(&buffer, &Typed::Json).as_deref(), Some(r#"{"type":"Buffer","data":[222,173]}"#));
        // Arrays of such types : each item is one value, not an array inside the array.
        let vectors = Typed::ArrayOf(Box::new(Typed::Vector));
        assert_eq!(typed(&bson!([[1, 2], null, [3, 4]]), &vectors).as_deref(), Some(r#"{"[1,2]",NULL,"[3,4]"}"#));
        let documents = Typed::ArrayOf(Box::new(Typed::Json));
        assert_eq!(
            typed(&bson!([{ "a": "x\"y" }, [1]]), &documents).as_deref(),
            Some(r#"{"{\"a\":\"x\\\"y\"}","[1]"}"#)
        );
        let bytes = Typed::ArrayOf(Box::new(Typed::Bytes));
        assert_eq!(typed(&bson!([buffer.clone(), [buffer]]), &bytes).as_deref(), Some(r#"{"\\xdead",{"\\xdead"}}"#));
    }

    #[test]
    fn the_types_of_parameters_are_known_by_their_id_or_their_name() {
        assert_eq!(Typed::of_builtin(3802), Some(Typed::Json));
        assert_eq!(Typed::of_builtin(114), Some(Typed::Json));
        assert_eq!(Typed::of_builtin(17), Some(Typed::Bytes));
        assert_eq!(Typed::of_builtin(3807), Some(Typed::ArrayOf(Box::new(Typed::Json))));
        assert_eq!(Typed::of_builtin(1007), Some(Typed::Other));
        assert_eq!(Typed::of_builtin(25), Some(Typed::Other));
        assert_eq!(Typed::of_builtin(16_389), None);
        assert_eq!(Typed::named("vector", None), Typed::Vector);
        assert_eq!(Typed::named("halfvec", None), Typed::Vector);
        assert_eq!(Typed::named("sparsevec", None), Typed::SparseVector);
        assert_eq!(Typed::named("_vector", Some("vector")), Typed::ArrayOf(Box::new(Typed::Vector)));
        assert_eq!(Typed::named("hstore", None), Typed::Other);
        assert_eq!(Typed::named("citext", None), Typed::Other);
    }

    #[test]
    fn the_vectors_of_pgvector_are_read_as_numbers() {
        assert_eq!(parse_named("vector", None, "[1,2.5,-3]"), Some(bson!([1, 2.5, -3])));
        assert_eq!(parse_named("halfvec", None, "[0.5, 1]"), Some(bson!([0.5, 1])));
        assert_eq!(parse_named("vector", None, "[]"), Some(bson!([])));
        assert_eq!(
            parse_named("sparsevec", None, "{1:1.5,3:2}/5"),
            Some(bson!({ "dimensions": 5, "indices": [0, 2], "values": [1.5, 2] }))
        );
        assert_eq!(
            parse_named("sparsevec", None, "{}/3"),
            Some(bson!({ "dimensions": 3, "indices": [], "values": [] }))
        );
        assert_eq!(
            parse_named("_vector", Some("vector"), r#"{"[1,2]",NULL,"[3,4]"}"#),
            Some(bson!([[1, 2], null, [3, 4]]))
        );
        assert_eq!(
            parse_named("_sparsevec", Some("sparsevec"), r#"{"{1:2}/2"}"#),
            Some(bson!([{ "dimensions": 2, "indices": [0], "values": [2] }]))
        );
        // A type nobody here knows, and a text which is no vector, stay texts.
        assert_eq!(parse_named("hstore", None, r#""a"=>"1""#), None);
        assert_eq!(parse_named("_hstore", Some("hstore"), "{}"), None);
        assert_eq!(parse_named("vector", None, "[1,x]"), None);
        assert_eq!(parse_named("sparsevec", None, "{0:1}/2"), None);
        // What is read is what is written back.
        let read = parse_named("sparsevec", None, "{2:-1,4:0.25}/9").expect("a sparse vector");
        assert_eq!(sparse_text(&read).as_deref(), Some("{2:-1,4:0.25}/9"));
    }

    #[test]
    fn points_circles_and_intervals_are_sent_as_they_are_read() {
        let typed =
            |value: &Bson, typed: &Typed| prepare_typed(value, typed, |millis| millis).expect("a value which is sent");
        // What is read is what is written back.
        let point = read(600, "(1,-2.5)");
        assert_eq!(typed(&point, &Typed::Point).as_deref(), Some("(1,-2.5)"));
        let circle = read(718, "<(1,2),3>");
        assert_eq!(typed(&circle, &Typed::Circle).as_deref(), Some("<(1,2),3>"));
        let interval = read(1186, "1 year 2 mons 3 days -04:05:06.5");
        assert_eq!(
            typed(&interval, &Typed::Interval).as_deref(),
            Some("1 years 2 mons 3 days -4 hours -5 minutes -6 seconds -500 milliseconds")
        );
        assert_eq!(
            typed(&bson!([{ "x": 1, "y": 2 }, null]), &Typed::ArrayOf(Box::new(Typed::Point))).as_deref(),
            Some(r#"{"(1,2)",NULL}"#)
        );
        // Other objects are their JSON, as before.
        assert_eq!(typed(&bson!({ "x": 1 }), &Typed::Point).as_deref(), Some(r#"{"x":1}"#));
        assert_eq!(typed(&bson!({ "weeks": 1 }), &Typed::Interval).as_deref(), Some(r#"{"weeks":1}"#));
        assert_eq!(Typed::of_builtin(600), Some(Typed::Point));
        assert_eq!(Typed::of_builtin(1187), Some(Typed::ArrayOf(Box::new(Typed::Interval))));
    }

    #[test]
    fn only_lists_and_objects_of_such_forms_need_the_types_of_the_parameters() {
        assert!(wants_type(&bson!([1, 2])));
        assert!(wants_type(&bson!([])));
        assert!(wants_type(&bson!({ "type": "Buffer", "data": [1] })));
        assert!(wants_type(&bson!({ "dimensions": 3, "indices": [0], "values": [1] })));
        assert!(wants_type(&bson!({ "x": 1, "y": 2 })));
        assert!(wants_type(&bson!({ "x": 1, "y": 2, "radius": 3 })));
        assert!(wants_type(&bson!({ "days": 1, "hours": -2 })));
        // A JSON object of other keys goes as its JSON text, as `pg` sends it, without asking.
        assert!(!wants_type(&bson!({ "a": 1 })));
        assert!(!wants_type(&bson!({ "x": 1, "y": 2, "z": 3 })));
        assert!(!wants_type(&bson!({})));
        assert!(!wants_type(&bson!("[1,2]")));
        assert!(wants_type(&bson!(r#"{"type":"Buffer","data":[1]}"#)));
        // The JSON text of a point, an interval, a sparse vector, as a schema which says the column holds texts makes it.
        assert!(wants_type(&bson!(r#"{"x":1,"y":2}"#)));
        assert!(wants_type(&bson!(r#"{"days":1,"hours":2}"#)));
        assert!(wants_type(&bson!(r#"{"dimensions":3,"indices":[0],"values":[1]}"#)));
        assert!(!wants_type(&bson!(r#"{"x":1,"y":2,"z":3}"#)));
        assert!(!wants_type(&bson!(r#"{"a":1}"#)));
        assert!(!wants_type(&bson!(r#"{"days":"x"}"#)));
        assert!(!wants_type(&bson!(5)));
    }
}
