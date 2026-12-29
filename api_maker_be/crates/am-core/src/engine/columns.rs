//! The values of the rows a statement writes, in the forms their columns take ([`super::sql::SqlDriver::adapt`]).
//!
//! A request writes JSON : texts, numbers, booleans, `null`, lists and objects. A text and a number go into any
//! column as they are, and the database makes of them what the column holds. A list and an object do not : each
//! database takes them in a form of its own, some only once it is known what the column holds.
//!
//! - **A JSON column** takes the JSON text of a list or an object (`{ $json }` of the builder).
//! - **A vector** (`VECTOR` of MySQL 9 and MariaDB 11.7) takes its numbers as floats of 4 bytes, little endian :
//!   from a list of numbers, or from its JSON text (`"[1,2,3]"`, what a schema which says the column holds texts
//!   makes of the list). Both servers refuse a text there, so nothing which worked before is read otherwise.
//! - **A shape** (`GEOMETRY`, `POINT` ... of MySQL and MariaDB) takes the bytes the database keeps it as : the
//!   system of coordinates of the column, then the shape as WKB. From the forms the APIs read a shape in (`{ x, y }`,
//!   a list of points, a list of lists ...) where the column says which shape that is, or from GeoJSON.
//! - **Bytes** (`BLOB`, `VARBINARY`, `RAW`, `bytea`) take what the APIs read them as, `{ type: 'Buffer', data }`,
//!   and bytes of code.
//!
//! What a column holds is asked of the catalog of the database, and kept for a while ([`Remembered`]) : a table
//! whose columns change is seen as it is after that while at most. It is asked only for rows which hold such a
//! value, never for rows of plain values.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use am_value::js::value::as_number;
use bson::{Binary, Bson, Document, doc, spec::BinarySubtype};
use parking_lot::Mutex;

use crate::error::Outcome;

/// What a column holds, as far as a value written into it has to know.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Holds {
    /// A JSON value.
    Json,
    /// A vector : floats of 4 bytes.
    Vector,
    /// A shape of this kind, in the system of coordinates of this id (MySQL, MariaDB : their bytes).
    Shape(Shape, u32),
    /// Bytes.
    Bytes,
    /// Whole numbers of so many bits (PostgreSQL : what a condition compares them with has to know, [`fit_values`]).
    Whole(u8),
    /// Numbers the database counts (`AUTO_INCREMENT` of MySQL and MariaDB) : the rows an insert made are found by them.
    Counted,
    /// A date with a time (what a condition compares it with has to know, [`fit_values`]).
    Moment,
}

/// The kinds of shapes of MySQL and MariaDB.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    /// Any shape (`GEOMETRY`).
    Geometry,
    /// `POINT`.
    Point,
    /// `LINESTRING`.
    LineString,
    /// `POLYGON`.
    Polygon,
    /// `MULTIPOINT`.
    MultiPoint,
    /// `MULTILINESTRING`.
    MultiLineString,
    /// `MULTIPOLYGON`.
    MultiPolygon,
    /// `GEOMETRYCOLLECTION`.
    Collection,
}

impl Shape {
    /// The kind of shape of a type of MySQL and MariaDB, by its name in the catalog (`point`).
    #[must_use]
    pub fn of_type(name: &str) -> Option<Self> {
        Some(match name.to_ascii_lowercase().as_str() {
            "geometry" => Self::Geometry,
            "point" => Self::Point,
            "linestring" => Self::LineString,
            "polygon" => Self::Polygon,
            "multipoint" => Self::MultiPoint,
            "multilinestring" => Self::MultiLineString,
            "multipolygon" => Self::MultiPolygon,
            "geometrycollection" | "geomcollection" => Self::Collection,
            _ => return None,
        })
    }
}

/// The columns of a table which hold such values, by their names. A column of other plain values is not in it.
pub type Columns = HashMap<String, Holds>;

/// How long what a catalog said of a table is taken as it is.
pub const KEPT: Duration = Duration::from_secs(30);

/// The most tables kept : beyond them everything is asked again.
const MOST_TABLES: usize = 4096;

/// What the catalogs said of tables (of their columns, or another thing), for a while ([`KEPT`]), by table.
#[derive(Debug)]
pub struct Remembered<T = Columns> {
    tables: Mutex<HashMap<String, (Instant, Arc<T>)>>,
}

impl<T> Default for Remembered<T> {
    fn default() -> Self {
        Self { tables: Mutex::default() }
    }
}

impl<T> Remembered<T> {
    /// What is known of the table `key` names, as it was asked of its catalog less than [`KEPT`] ago, or asked
    /// now (`ask`).
    ///
    /// # Errors
    ///
    /// What the catalog answers.
    pub async fn of<F>(&self, key: String, ask: impl FnOnce() -> F) -> Outcome<Arc<T>>
    where
        F: Future<Output = Outcome<T>>,
    {
        if let Some(known) = self.known(&key) {
            return Ok(known);
        }
        let found = Arc::new(ask().await?);
        let mut tables = self.tables.lock();
        if tables.len() >= MOST_TABLES {
            tables.clear();
        }
        tables.insert(key, (Instant::now(), Arc::clone(&found)));
        Ok(found)
    }

    /// What is known of a table as it was asked less than [`KEPT`] ago, without asking.
    #[must_use]
    pub fn known(&self, key: &str) -> Option<Arc<T>> {
        let tables = self.tables.lock();
        tables.get(key).filter(|(asked, _)| asked.elapsed() < KEPT).map(|(_, known)| Arc::clone(known))
    }

    /// Forgets every table : after a script changed tables, they are asked again.
    pub fn forget(&self) {
        self.tables.lock().clear();
    }
}

/// The names of the columns which hold JSON values.
#[must_use]
pub fn json_of(held: &Columns) -> Vec<String> {
    let mut names: Vec<String> =
        held.iter().filter(|(_, holds)| **holds == Holds::Json).map(|(name, _)| name.clone()).collect();
    names.sort_unstable();
    names
}

/// Whether a number is one of a column of whole numbers of so many bits.
fn fits(number: f64, bits: u8) -> bool {
    let most = 2_f64.powi(i32::from(bits) - 1);
    number.fract() == 0.0 && (-most..most).contains(&number)
}

/// The moment a text writes in full, with its time and its zone, as JSON has a date : `2024-02-29T10:20:30.000Z`. A day alone, and
/// a time without a zone, is no one moment.
fn moment_of(text: &str) -> Option<bson::DateTime> {
    let bytes = text.as_bytes();
    let digits = |from: usize, to: usize| bytes.get(from..to).is_some_and(|part| part.iter().all(u8::is_ascii_digit));
    let signs = [(4, b'-'), (7, b'-'), (10, b'T'), (13, b':')].iter().all(|(at, sign)| bytes.get(*at) == Some(sign));
    let is_day = signs && digits(0, 4) && digits(5, 7) && digits(8, 10) && digits(11, 13) && digits(14, 16);
    let zone = bytes.get(16..).unwrap_or_default();
    let is_in_a_zone = zone.ends_with(b"Z")
        || zone.len() >= 6 && matches!(zone[zone.len() - 6], b'+' | b'-') && zone[zone.len() - 3] == b':';
    (is_day && is_in_a_zone).then(|| am_value::js::date::parse(text)).flatten().map(bson::DateTime::from_millis)
}

/// What a condition can hold which the columns of the table have to be known for ([`fit_values`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Doubts {
    /// A number not every column of whole numbers can hold, for a database which reads a value as the type of the column
    /// beside it ([`am_sql::Dialect::reads_types`]). (The smallest whole numbers have 16 bits.)
    pub numbers: bool,
    /// A moment written as a text, for an API without a schema, which would have said what is a date.
    pub moments: bool,
}

/// Whether the columns of the table have to be known for a condition. Without a value in doubt nobody asks for them.
#[must_use]
pub fn asks_for_columns(find: &Document, doubts: Doubts) -> bool {
    fn doubtful(value: &Bson, doubts: Doubts) -> bool {
        match value {
            Bson::Document(object) => asks_for_columns(object, doubts),
            Bson::Array(items) => items.iter().any(|item| doubtful(item, doubts)),
            Bson::String(text) => doubts.moments && moment_of(text).is_some(),
            other => doubts.numbers && as_number(other).is_some_and(|number| !fits(number, 16)),
        }
    }
    // (The builder writes the numbers of an expression itself.)
    find.iter().any(|(key, value)| match key.as_str() {
        "$comment" | "$mod" => false,
        "$expr" => doubtful(value, Doubts { numbers: false, ..doubts }),
        _ => doubtful(value, doubts),
    })
}

/// The values a condition compares columns with, as the database can compare them, in place :
///
/// - A number a column of whole numbers can not hold (`1.5`, or one which is too big) is marked as a number of any kind
///   ([`am_sql::NUMBER`]) : PostgreSQL reads a value as the type of the column beside it, and refuses the statement for such a
///   one. The column is compared with it all the same : no whole number is `1.5`, and every one of 32 bits is less than
///   `3000000000`.
/// - A moment written as a text beside a column of dates with a time is that moment : a database reads the text as a time of its
///   own zone, or not at all.
pub fn fit_values(find: &mut Document, held: &Columns) {
    /// One value beside a column. Gives whether it is another one now.
    fn fitted(value: &mut Bson, holds: Holds) -> bool {
        match (holds, &*value) {
            (Holds::Moment, Bson::String(text)) => {
                let Some(moment) = moment_of(text) else { return false };
                *value = Bson::DateTime(moment);
                true
            }
            (Holds::Whole(bits), number) => {
                let is_one = as_number(number).is_some_and(|number| number.is_finite() && !fits(number, bits));
                if is_one {
                    let number = std::mem::take(value);
                    *value = Bson::Document(Document::from_iter([(am_sql::NUMBER.to_owned(), number)]));
                }
                is_one
            }
            _ => false,
        }
    }
    fn operators(of: &mut Document, holds: Holds) {
        for (operator, operand) in of.iter_mut() {
            match (operator.as_str(), operand) {
                ("$eq" | "$ne" | "$gt" | "$gte" | "$lt" | "$lte", value) => {
                    fitted(value, holds);
                }
                ("$in" | "$nin", Bson::Array(list)) => {
                    for value in list {
                        fitted(value, holds);
                    }
                }
                ("$between", Bson::Document(ends)) => {
                    for (_, value) in ends.iter_mut() {
                        fitted(value, holds);
                    }
                }
                ("$not", Bson::Document(negated)) => operators(negated, holds),
                _ => {}
            }
        }
    }
    /// The moments an expression compares a column with (`{ $gt: ["$seen", "2024-02-29T10:20:30.000Z"] }`).
    fn expression(value: &mut Bson, held: &Columns) {
        match value {
            Bson::Array(items) => items.iter_mut().for_each(|item| expression(item, held)),
            Bson::Document(object) => {
                for (_, operand) in object.iter_mut() {
                    if let Bson::Array(sides) = operand
                        && let [left, right] = sides.as_mut_slice()
                    {
                        let is_date = |side: &Bson| {
                            let column = side.as_str().and_then(|text| text.strip_prefix('$'));
                            column.is_some_and(|column| held.get(column) == Some(&Holds::Moment))
                        };
                        if is_date(left) {
                            fitted(right, Holds::Moment);
                        } else if is_date(right) {
                            fitted(left, Holds::Moment);
                        }
                    }
                    expression(operand, held);
                }
            }
            _ => {}
        }
    }
    for (key, value) in find.iter_mut() {
        match value {
            Bson::Array(list) if matches!(key.as_str(), "$and" | "$or" | "$nor") => {
                list.iter_mut().filter_map(Bson::as_document_mut).for_each(|find| fit_values(find, held));
            }
            value if key == "$expr" => expression(value, held),
            value => {
                let Some(holds) = held.get(key.as_str()).copied() else { continue };
                if let Bson::Document(of) = value {
                    operators(of, holds);
                } else if fitted(value, holds) && matches!(value, Bson::Document(_)) {
                    *value = Bson::Document(Document::from_iter([("$eq".to_owned(), std::mem::take(value))]));
                }
            }
        }
    }
}

/// The key of a table for [`Remembered`] : the server, the database and the table.
#[must_use]
pub fn key_of(connection: &str, database: &str, table: &str) -> String {
    format!("{connection}\u{0}{database}\u{0}{table}")
}

/// A value the driver writes itself (`{ $bind: value }` of the builder, [`am_sql::BIND`]).
#[must_use]
pub fn bound(value: Bson) -> Bson {
    let mut wrapped = Document::new();
    wrapped.insert(am_sql::BIND, value);
    Bson::Document(wrapped)
}

/// A list or an object which goes to its column as its JSON text (`{ $json: value }` of the builder).
#[must_use]
pub fn as_json(value: Bson) -> Bson {
    Bson::Document(doc! { "$json": value })
}

/// Bytes as a value of BSON.
#[must_use]
pub fn bytes(bytes: Vec<u8>) -> Bson {
    Bson::Binary(Binary { subtype: BinarySubtype::Generic, bytes })
}

/// Whether a value is a list or an object which is not wrapped yet : a row with one needs to know its columns,
/// or to have the value wrapped.
#[must_use]
pub fn is_list_or_object(value: &Bson) -> bool {
    matches!(value, Bson::Array(_) | Bson::Document(_)) && !am_sql::is_wrapped(value)
}

/// Whether a text may be the JSON text of a list or an object : `[` ... `]`, `{` ... `}`.
#[must_use]
pub fn may_be_json_text(value: &Bson) -> bool {
    matches!(value, Bson::String(text) if {
        let text = text.trim();
        (text.starts_with('[') && text.ends_with(']')) || (text.starts_with('{') && text.ends_with('}'))
    })
}

/// Whether a text may be a vector written as its JSON text : `[` ... `]`.
#[must_use]
pub fn may_be_vector_text(value: &Bson) -> bool {
    matches!(value, Bson::String(text) if text.trim_start().starts_with('[') && text.trim_end().ends_with(']'))
}

/// The bytes of a vector of floats of 4 bytes, little endian (`VECTOR` of MySQL and MariaDB) : from a list of
/// numbers, or from its JSON text. `None` for anything else, and for a number a float of 4 bytes does not hold
/// (the database is given the value as it is then, and refuses it in its own words).
#[must_use]
pub fn vector_bytes(value: &Bson) -> Option<Vec<u8>> {
    let numbers = match value {
        Bson::Array(numbers) => numbers,
        Bson::String(text) if may_be_vector_text(value) => {
            let Ok(Bson::Array(numbers)) = am_value::json::parse(text) else { return None };
            return vector_bytes(&Bson::Array(numbers));
        }
        _ => return None,
    };
    let mut out = Vec::with_capacity(numbers.len() * 4);
    for number in numbers {
        #[expect(clippy::cast_precision_loss, reason = "a number of JSON is a double")]
        let number = match number {
            Bson::Double(number) => *number,
            Bson::Int32(number) => f64::from(*number),
            Bson::Int64(number) => *number as f64,
            _ => return None,
        };
        #[expect(clippy::cast_possible_truncation, reason = "the floats of a vector are of 4 bytes")]
        let float = number as f32;
        if !float.is_finite() {
            return None;
        }
        out.extend_from_slice(&float.to_le_bytes());
    }
    Some(out)
}

/// The bytes MySQL and MariaDB keep a shape as : the id of its system of coordinates (4 bytes, little endian), then
/// the shape as WKB, little endian. From GeoJSON (`{ type: 'Point', coordinates: [x, y] }`), or from the form the
/// APIs read a shape of this kind in (`{ x, y }`, a list of points, a list of lists of points ...). A column of any
/// shape (`GEOMETRY`) takes a point as `{ x, y }`, and every other shape as GeoJSON only : as a list it could be one
/// of two shapes. A collection takes GeoJSON only. `None` for anything else.
#[must_use]
pub fn shape_bytes(value: &Bson, shape: Shape, srid: u32) -> Option<Vec<u8>> {
    let value = match value {
        Bson::Document(_) | Bson::Array(_) => std::borrow::Cow::Borrowed(value),
        Bson::String(text) if text.trim_start().starts_with(['{', '[']) => {
            std::borrow::Cow::Owned(am_value::json::parse(text).ok()?)
        }
        _ => return None,
    };
    let geo = Geo::of_geojson(&value).or_else(|| Geo::of_read(&value, shape))?;
    if !geo.fits(shape) {
        return None;
    }
    let mut out = Vec::with_capacity(64);
    out.extend_from_slice(&srid.to_le_bytes());
    geo.write(&mut out);
    Some(out)
}

/// A point.
type Xy = (f64, f64);

/// A shape, read from a request.
#[derive(Debug, Clone, PartialEq)]
enum Geo {
    Point(Xy),
    LineString(Vec<Xy>),
    Polygon(Vec<Vec<Xy>>),
    MultiPoint(Vec<Xy>),
    MultiLineString(Vec<Vec<Xy>>),
    MultiPolygon(Vec<Vec<Vec<Xy>>>),
    Collection(Vec<Geo>),
}

impl Geo {
    /// A shape of GeoJSON : a geometry, with two numbers to a position.
    fn of_geojson(value: &Bson) -> Option<Self> {
        let Bson::Document(object) = value else { return None };
        let kind = object.get_str("type").ok()?;
        if kind == "GeometryCollection" {
            let geometries = object.get_array("geometries").ok()?;
            return geometries.iter().map(Self::of_geojson).collect::<Option<Vec<_>>>().map(Self::Collection);
        }
        let coordinates = object.get("coordinates")?;
        Some(match kind {
            "Point" => Self::Point(position(coordinates)?),
            "LineString" => Self::LineString(positions(coordinates)?),
            "Polygon" => Self::Polygon(rings(coordinates)?),
            "MultiPoint" => Self::MultiPoint(positions(coordinates)?),
            "MultiLineString" => Self::MultiLineString(rings(coordinates)?),
            "MultiPolygon" => Self::MultiPolygon(list_of(coordinates, rings)?),
            _ => return None,
        })
    }

    /// A shape in the form the APIs read one in (`parseGeometryValue` of `mysql2`), where the kind of the column
    /// says which shape it is.
    fn of_read(value: &Bson, shape: Shape) -> Option<Self> {
        Some(match shape {
            Shape::Point | Shape::Geometry => Self::Point(point(value)?),
            Shape::LineString => Self::LineString(list_of(value, point)?),
            Shape::MultiPoint => Self::MultiPoint(list_of(value, point)?),
            Shape::Polygon => Self::Polygon(list_of(value, |line| list_of(line, point))?),
            Shape::MultiLineString => Self::MultiLineString(list_of(value, |line| list_of(line, point))?),
            Shape::MultiPolygon => {
                Self::MultiPolygon(list_of(value, |polygon| list_of(polygon, |line| list_of(line, point)))?)
            }
            Shape::Collection => return None,
        })
    }

    /// Whether a column of this kind of shape takes the shape.
    fn fits(&self, shape: Shape) -> bool {
        match shape {
            Shape::Geometry => true,
            Shape::Point => matches!(self, Self::Point(_)),
            Shape::LineString => matches!(self, Self::LineString(_)),
            Shape::Polygon => matches!(self, Self::Polygon(_)),
            Shape::MultiPoint => matches!(self, Self::MultiPoint(_)),
            Shape::MultiLineString => matches!(self, Self::MultiLineString(_)),
            Shape::MultiPolygon => matches!(self, Self::MultiPolygon(_)),
            Shape::Collection => matches!(self, Self::Collection(_)),
        }
    }

    /// The shape as WKB, little endian.
    fn write(&self, out: &mut Vec<u8>) {
        fn head(out: &mut Vec<u8>, kind: u32) {
            out.push(1);
            out.extend_from_slice(&kind.to_le_bytes());
        }
        fn count(out: &mut Vec<u8>, count: usize) {
            out.extend_from_slice(&u32::try_from(count).unwrap_or(u32::MAX).to_le_bytes());
        }
        fn xy(out: &mut Vec<u8>, (x, y): Xy) {
            out.extend_from_slice(&x.to_le_bytes());
            out.extend_from_slice(&y.to_le_bytes());
        }
        fn line(out: &mut Vec<u8>, points: &[Xy]) {
            count(out, points.len());
            points.iter().for_each(|point| xy(out, *point));
        }
        fn polygon(out: &mut Vec<u8>, rings: &[Vec<Xy>]) {
            count(out, rings.len());
            rings.iter().for_each(|ring| line(out, ring));
        }
        match self {
            Self::Point(point) => {
                head(out, 1);
                xy(out, *point);
            }
            Self::LineString(points) => {
                head(out, 2);
                line(out, points);
            }
            Self::Polygon(rings) => {
                head(out, 3);
                polygon(out, rings);
            }
            Self::MultiPoint(points) => {
                head(out, 4);
                count(out, points.len());
                for point in points {
                    Self::Point(*point).write(out);
                }
            }
            Self::MultiLineString(lines) => {
                head(out, 5);
                count(out, lines.len());
                for points in lines {
                    Self::LineString(points.clone()).write(out);
                }
            }
            Self::MultiPolygon(polygons) => {
                head(out, 6);
                count(out, polygons.len());
                for rings in polygons {
                    Self::Polygon(rings.clone()).write(out);
                }
            }
            Self::Collection(shapes) => {
                head(out, 7);
                count(out, shapes.len());
                for shape in shapes {
                    shape.write(out);
                }
            }
        }
    }
}

/// A point read as `{ x, y }` : those two numbers and nothing else.
fn point(value: &Bson) -> Option<Xy> {
    let Bson::Document(object) = value else { return None };
    if object.len() != 2 {
        return None;
    }
    let x = as_number(object.get("x")?)?;
    let y = as_number(object.get("y")?)?;
    (x.is_finite() && y.is_finite()).then_some((x, y))
}

/// A position of GeoJSON : two numbers.
fn position(value: &Bson) -> Option<Xy> {
    let Bson::Array(numbers) = value else { return None };
    let [x, y] = numbers.as_slice() else { return None };
    let (x, y) = (as_number(x)?, as_number(y)?);
    (x.is_finite() && y.is_finite()).then_some((x, y))
}

fn positions(value: &Bson) -> Option<Vec<Xy>> {
    list_of(value, position)
}

fn rings(value: &Bson) -> Option<Vec<Vec<Xy>>> {
    list_of(value, positions)
}

/// Every item of a list read by `item` : `None` for what is no list, or when an item is not one.
fn list_of<T>(value: &Bson, item: impl Fn(&Bson) -> Option<T>) -> Option<Vec<T>> {
    let Bson::Array(items) = value else { return None };
    items.iter().map(item).collect()
}

#[cfg(test)]
mod tests {
    /// The columns of a table, and what becomes of a condition on them : whether they were asked for, and the condition.
    fn fitted(find: Bson, doubts: Doubts) -> (bool, Bson) {
        let held: Columns = [
            ("small".to_owned(), Holds::Whole(16)),
            ("whole".to_owned(), Holds::Whole(32)),
            ("big".to_owned(), Holds::Whole(64)),
            ("data".to_owned(), Holds::Json),
            ("seen".to_owned(), Holds::Moment),
        ]
        .into();
        let Bson::Document(mut find) = find else { panic!("an object") };
        let asks = asks_for_columns(&find, doubts);
        fit_values(&mut find, &held);
        (asks, Bson::Document(find))
    }

    #[test]
    fn a_number_a_column_of_whole_numbers_can_not_hold_is_marked() {
        use bson::bson;
        let numbers = Doubts { numbers: true, moments: false };
        let fitted = |find: Bson| fitted(find, numbers);
        // Numbers every such column can hold : nobody asks what the columns are.
        let plain = bson!({ "whole": 5, "small": { "$in": [1, -32768] }, "words": "1.5", "data": { "$exists": true } });
        assert_eq!(fitted(plain.clone()), (false, plain));
        // A column of another kind takes any number.
        assert_eq!(fitted(bson!({ "price": 1.5 })), (true, bson!({ "price": 1.5 })));
        assert_eq!(
            fitted(bson!({ "whole": 1.5, "small": 40000, "big": { "$lte": 3_000_000_000_i64 } })).1,
            bson!({ "whole": { "$eq": { "$number": 1.5 } }, "small": { "$eq": { "$number": 40000 } }, "big": { "$lte": 3_000_000_000_i64 } })
        );
        assert_eq!(
            fitted(bson!({
                "$or": [{ "whole": { "$in": [1, 2.5, null], "$ne": 7 } }, { "$nor": [{ "whole": { "$not": { "$gt": 1e10 } } }] }],
                "whole": { "$between": { "$min": 0.5, "$max": 9 }, "$mod": [2, 0] },
            }))
            .1,
            bson!({
                "$or": [
                    { "whole": { "$in": [1, { "$number": 2.5 }, null], "$ne": 7 } },
                    { "$nor": [{ "whole": { "$not": { "$gt": { "$number": 1e10 } } } }] },
                ],
                "whole": { "$between": { "$min": { "$number": 0.5 }, "$max": 9 }, "$mod": [2, 0] },
            })
        );
        // What the builder writes itself (`$expr`), and what is no comparison, asks nothing.
        let find = doc! { "$expr": { "$gt": ["$a", 1.5] }, "a": { "$mod": [40000, 1.5] } };
        assert!(!asks_for_columns(&find, numbers));
        assert!(!asks_for_columns(&doc! { "a": 1.5 }, Doubts { numbers: false, moments: true }));
    }

    #[test]
    fn a_moment_beside_a_column_of_dates_is_one() {
        use bson::bson;
        let moments = Doubts { numbers: false, moments: true };
        let fitted = |find: Bson| fitted(find, moments);
        let text = "2024-02-29T10:20:30.000Z";
        let date = bson::DateTime::from_millis(1_709_202_030_000);
        assert_eq!(fitted(bson!({ "seen": text })), (true, bson!({ "seen": date })));
        assert_eq!(
            fitted(bson!({
                "$or": [{ "seen": { "$gte": "2024-02-29T15:50:30+05:30", "$ne": null } }, { "seen": { "$in": [text, "x"] } }],
                "seen": { "$not": { "$between": { "$min": text, "$max": "2024-02-29T10:20Z" } } },
                "$expr": { "$and": [{ "$gt": ["$seen", text] }, { "$lt": [text, "$seen"] }, { "$eq": ["$words", text] }] },
            })),
            (
                true,
                bson!({
                    "$or": [{ "seen": { "$gte": date, "$ne": null } }, { "seen": { "$in": [date, "x"] } }],
                    "seen": { "$not": { "$between": { "$min": date, "$max": bson::DateTime::from_millis(1_709_202_000_000) } } },
                    "$expr": { "$and": [{ "$gt": ["$seen", date] }, { "$lt": [date, "$seen"] }, { "$eq": ["$words", text] }] },
                })
            )
        );
        // A column of texts keeps the text, and a day alone or a time without a zone is no one moment.
        assert_eq!(fitted(bson!({ "words": text })), (true, bson!({ "words": text })));
        for text in ["2024-02-29", "2024-02-29T10:20:30", "2024-02-29 10:20:30Z", "2024-13-29T10:20:30Z", "soon", ""] {
            let find = bson!({ "seen": text });
            assert_eq!(fitted(find.clone()), (false, find), "{text}");
        }
    }

    use bson::bson;

    use super::*;

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|byte| format!("{byte:02X}")).collect()
    }

    #[test]
    fn a_vector_is_its_floats_of_four_bytes() {
        // `0000803F 00000040 00004040` : what MySQL and MariaDB keep `[1,2,3]` as.
        assert_eq!(
            vector_bytes(&bson!([1, 2, 3])).map(|bytes| hex(&bytes)).as_deref(),
            Some("0000803F0000004000004040")
        );
        assert_eq!(
            vector_bytes(&bson!(" [1.5, 2, 3] ")).map(|bytes| hex(&bytes)).as_deref(),
            Some("0000C03F0000004000004040")
        );
        assert_eq!(vector_bytes(&bson!([])), Some(Vec::new()));
        // What is no vector is left to the database, which refuses it.
        assert_eq!(vector_bytes(&bson!([1, "x"])), None);
        assert_eq!(vector_bytes(&bson!([1e39])), None);
        assert_eq!(vector_bytes(&bson!("[1, 2")), None);
        assert_eq!(vector_bytes(&bson!("{}")), None);
        assert_eq!(vector_bytes(&bson!({ "a": 1 })), None);
        assert!(may_be_vector_text(&bson!(" [1] ")) && !may_be_vector_text(&bson!("1")));
    }

    #[test]
    fn a_shape_is_the_bytes_mysql_keeps_it_as() {
        // What MySQL answers `HEX(ST_GeomFromText('LINESTRING(1 2, 3 4)'))` with.
        let line = "00000000010200000002000000000000000000F03F000000000000004000000000000008400000000000001040";
        let read = bson!([{ "x": 1, "y": 2 }, { "x": 3, "y": 4 }]);
        assert_eq!(shape_bytes(&read, Shape::LineString, 0).map(|bytes| hex(&bytes)).as_deref(), Some(line));
        let geojson = bson!({ "type": "LineString", "coordinates": [[1, 2], [3, 4]] });
        assert_eq!(shape_bytes(&geojson, Shape::LineString, 0).map(|bytes| hex(&bytes)).as_deref(), Some(line));
        assert_eq!(shape_bytes(&geojson, Shape::Geometry, 0).map(|bytes| hex(&bytes)).as_deref(), Some(line));
        // A point in the system of coordinates 4326 : `E6100000` first, then x (the longitude) and y.
        let point = "E6100000010100000000000000000034400000000000002440";
        assert_eq!(
            shape_bytes(&bson!({ "x": 20, "y": 10 }), Shape::Point, 4326).map(|bytes| hex(&bytes)).as_deref(),
            Some(point)
        );
        let geojson = bson!({ "type": "Point", "coordinates": [20, 10] });
        assert_eq!(shape_bytes(&geojson, Shape::Point, 4326).map(|bytes| hex(&bytes)).as_deref(), Some(point));
        // A shape the column does not take, or which can not be told from another, is left to the database.
        assert_eq!(shape_bytes(&geojson, Shape::LineString, 0), None);
        assert_eq!(shape_bytes(&read, Shape::Geometry, 0), None);
        assert_eq!(shape_bytes(&bson!([[{ "x": 1, "y": 2 }]]), Shape::Collection, 0), None);
        assert_eq!(shape_bytes(&bson!({ "x": 1, "y": 2, "z": 3 }), Shape::Point, 0), None);
        assert_eq!(shape_bytes(&bson!({ "type": "Point", "coordinates": [1, 2, 3] }), Shape::Point, 0), None);
        assert_eq!(shape_bytes(&bson!("POINT(1 2)"), Shape::Point, 0), None);
    }

    #[test]
    fn every_kind_of_shape_is_written_from_what_is_read_and_from_geojson() {
        let ring = bson!([{ "x": 0, "y": 0 }, { "x": 1, "y": 0 }, { "x": 1, "y": 1 }, { "x": 0, "y": 0 }]);
        let coordinates = bson!([[0, 0], [1, 0], [1, 1], [0, 0]]);
        let cases = [
            (Shape::Polygon, bson!([ring.clone()]), bson!({ "type": "Polygon", "coordinates": [coordinates.clone()] })),
            (Shape::MultiPoint, bson!([{ "x": 1, "y": 2 }]), bson!({ "type": "MultiPoint", "coordinates": [[1, 2]] })),
            (
                Shape::MultiLineString,
                bson!([ring.clone()]),
                bson!({ "type": "MultiLineString", "coordinates": [coordinates.clone()] }),
            ),
            (Shape::MultiPolygon, bson!([[ring]]), bson!({ "type": "MultiPolygon", "coordinates": [[coordinates]] })),
        ];
        for (shape, read, geojson) in cases {
            let from_read = shape_bytes(&read, shape, 0).unwrap_or_else(|| panic!("{shape:?} from {read}"));
            assert_eq!(shape_bytes(&geojson, shape, 0), Some(from_read.clone()), "{shape:?}");
            // After the id of the system of coordinates and the order of the bytes : the kind of the shape of WKB.
            let kind = match shape {
                Shape::Polygon => 3,
                Shape::MultiPoint => 4,
                Shape::MultiLineString => 5,
                _ => 6,
            };
            assert_eq!(from_read[5], kind, "{shape:?}");
        }
        let collection = bson!({ "type": "GeometryCollection", "geometries": [
            { "type": "Point", "coordinates": [1, 2] },
            { "type": "LineString", "coordinates": [[1, 2], [3, 4]] },
        ] });
        let written = shape_bytes(&collection, Shape::Collection, 0).expect("a collection");
        assert_eq!(hex(&written[..13]), "00000000010700000002000000");
        assert_eq!(written.len(), 4 + 9 + 21 + 41);
    }

    #[tokio::test]
    async fn what_a_catalog_said_is_kept_for_a_while() {
        let remembered: Remembered = Remembered::default();
        let asked = std::sync::atomic::AtomicUsize::new(0);
        let ask = || async {
            asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok(Columns::from([("v".to_owned(), Holds::Vector)]))
        };
        let key = key_of("mysql://a", "shop", "items");
        assert_eq!(remembered.of(key.clone(), ask).await.expect("columns").get("v"), Some(&Holds::Vector));
        assert_eq!(remembered.of(key.clone(), ask).await.expect("columns").len(), 1);
        assert_eq!(asked.load(std::sync::atomic::Ordering::SeqCst), 1, "asked once");
        remembered.forget();
        assert!(remembered.known(&key).is_none());
        remembered.of(key, ask).await.expect("columns");
        assert_eq!(asked.load(std::sync::atomic::Ordering::SeqCst), 2, "asked again once forgotten");
    }
}
