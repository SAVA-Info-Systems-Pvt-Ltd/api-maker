//! The types a column can have on each kind of database, and what each type takes.
//!
//! Each kind of database has its list : the types of its documentation, grouped the way a person looks for them
//! (numbers, texts, dates ...), each with what it takes in parentheses (a length, a precision and a scale, the values of
//! an `ENUM`), whether its values can be made by the database (`AUTO_INCREMENT`, an identity), and a short note. The
//! panel offers the list; a design is checked against it ([`crate::design`]), and its statements are written from it
//! ([`DataType::written`]).
//!
//! A type which is no type of the list (a type of an extension of PostgreSQL, a domain) can still be named : it is
//! written as it is typed, and the design warns that it was not checked.

use bson::{Bson, Document, doc};

use crate::Kind;

/// What a type is for : the groups the panel lists types in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    /// Whole numbers.
    Integer,
    /// Numbers with a fixed number of decimals.
    Decimal,
    /// Numbers of floating point.
    Float,
    /// True or false.
    Boolean,
    /// Texts.
    Text,
    /// Bytes.
    Binary,
    /// Dates, times, durations.
    DateTime,
    /// JSON and XML documents, objects and lists.
    Document,
    /// Points, lines and shapes.
    Spatial,
    /// Addresses of networks.
    Network,
    /// Unique ids, row ids.
    Identifier,
    /// Ranges of values.
    Range,
    /// The others.
    Other,
}

impl Group {
    /// Every group, in the order the panel lists them.
    pub const ALL: [Self; 13] = [
        Self::Integer,
        Self::Decimal,
        Self::Float,
        Self::Boolean,
        Self::Text,
        Self::Binary,
        Self::DateTime,
        Self::Document,
        Self::Spatial,
        Self::Network,
        Self::Identifier,
        Self::Range,
        Self::Other,
    ];

    /// The name the panel is given.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Integer => "integer",
            Self::Decimal => "decimal",
            Self::Float => "float",
            Self::Boolean => "boolean",
            Self::Text => "text",
            Self::Binary => "binary",
            Self::DateTime => "datetime",
            Self::Document => "document",
            Self::Spatial => "spatial",
            Self::Network => "network",
            Self::Identifier => "identifier",
            Self::Range => "range",
            Self::Other => "other",
        }
    }

    /// The title of the group in the list of types.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Integer => "Whole numbers",
            Self::Decimal => "Exact decimals",
            Self::Float => "Floating point",
            Self::Boolean => "True or false",
            Self::Text => "Text",
            Self::Binary => "Binary",
            Self::DateTime => "Date and time",
            Self::Document => "JSON, XML and documents",
            Self::Spatial => "Spatial",
            Self::Network => "Network",
            Self::Identifier => "Identifiers",
            Self::Range => "Ranges",
            Self::Other => "Other",
        }
    }

    /// Whether the values are numbers : a default value of such a column is written without quotes.
    #[must_use]
    pub fn is_number(self) -> bool {
        matches!(self, Self::Integer | Self::Decimal | Self::Float)
    }
}

/// The numbers a parameter of a type can be, and the one the database takes when none is given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bounds {
    /// The smallest.
    pub min: i32,
    /// The largest.
    pub max: i32,
    /// What the database takes without one : `None` when it has no such number (`VARCHAR` of PostgreSQL is a text
    /// of any length).
    pub default: Option<i32>,
}

impl Bounds {
    const fn of(min: i32, max: i32, default: Option<i32>) -> Self {
        Self { min, max, default }
    }

    /// Whether a number is one of them.
    #[must_use]
    pub fn holds(&self, number: i64) -> bool {
        (i64::from(self.min)..=i64::from(self.max)).contains(&number)
    }

    fn to_document(self) -> Document {
        doc! { "min": self.min, "max": self.max, "default": self.default.map_or(Bson::Null, Bson::Int32) }
    }
}

/// What a type takes in parentheses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Params {
    /// Nothing.
    None,
    /// A length, of characters or of bytes. `required` : the type has no length of its own (`VARCHAR` of MySQL).
    Length {
        /// The lengths it takes.
        bounds: Bounds,
        /// Whether a length has to be given.
        required: bool,
    },
    /// One number which is no length : the digits of the fractions of a second, the bits of a `BIT`, the dimensions
    /// of a `VECTOR`.
    Precision {
        /// The numbers it takes.
        bounds: Bounds,
        /// Whether one has to be given.
        required: bool,
    },
    /// A precision and a scale : how many digits, and how many of them after the point.
    Decimal {
        /// The precisions it takes.
        precision: Bounds,
        /// The scales it takes.
        scale: Bounds,
    },
    /// The values of an `ENUM` or a `SET`, `most` of them at most.
    Values {
        /// How many values it takes at most.
        most: usize,
    },
}

/// Whether a column of a type can be a part of a key or of an index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keyed {
    /// It can.
    Yes,
    /// With the length of the start of its values the index holds (`TEXT` of MySQL).
    Prefix,
    /// It can not.
    No,
}

/// A type of a column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DataType {
    /// The name, as the panel shows it and the statement writes it.
    pub name: &'static str,
    /// What it is for.
    pub group: Group,
    /// What it takes in parentheses.
    pub params: Params,
    /// Where the parameters are written, when not after the name : its `()` takes them, or goes away without them
    /// (`timestamp() with time zone`).
    pub template: Option<&'static str>,
    /// Whether the database can make its values (`AUTO_INCREMENT`, an identity).
    pub auto_increment: bool,
    /// Whether the database makes its values by itself (`serial` of PostgreSQL).
    pub serial: bool,
    /// Whether it takes `UNSIGNED` (MySQL, MariaDB).
    pub unsigned: bool,
    /// Whether its values are texts with a collation (and a character set on MySQL).
    pub collatable: bool,
    /// Whether it can be a part of a key or an index.
    pub keyed: Keyed,
    /// What it holds, in a few words.
    pub note: &'static str,
    /// The first version of the database which has it when it is a recent one, or the extension it needs.
    pub since: Option<&'static str>,
}

/// A type with nothing in parentheses.
const fn t(name: &'static str, group: Group, note: &'static str) -> DataType {
    DataType {
        name,
        group,
        params: Params::None,
        template: None,
        auto_increment: false,
        serial: false,
        unsigned: false,
        collatable: false,
        keyed: Keyed::Yes,
        note,
        since: None,
    }
}

impl DataType {
    const fn length(mut self, min: i32, max: i32, default: Option<i32>, required: bool) -> Self {
        self.params = Params::Length { bounds: Bounds::of(min, max, default), required };
        self
    }

    const fn precision(mut self, min: i32, max: i32, default: Option<i32>) -> Self {
        self.params = Params::Precision { bounds: Bounds::of(min, max, default), required: false };
        self
    }

    const fn dimensions(mut self, min: i32, max: i32) -> Self {
        self.params = Params::Precision { bounds: Bounds::of(min, max, None), required: true };
        self
    }

    const fn decimal(mut self, precision: (i32, i32, Option<i32>), scale: (i32, i32, Option<i32>)) -> Self {
        self.params = Params::Decimal {
            precision: Bounds::of(precision.0, precision.1, precision.2),
            scale: Bounds::of(scale.0, scale.1, scale.2),
        };
        self
    }

    const fn values(mut self, most: usize) -> Self {
        self.params = Params::Values { most };
        self
    }

    const fn template(mut self, template: &'static str) -> Self {
        self.template = Some(template);
        self
    }

    const fn auto(mut self) -> Self {
        self.auto_increment = true;
        self
    }

    const fn serial(mut self) -> Self {
        self.serial = true;
        self
    }

    const fn unsigned(mut self) -> Self {
        self.unsigned = true;
        self
    }

    const fn collated(mut self) -> Self {
        self.collatable = true;
        self
    }

    const fn prefix(mut self) -> Self {
        self.keyed = Keyed::Prefix;
        self
    }

    const fn unkeyed(mut self) -> Self {
        self.keyed = Keyed::No;
        self
    }

    const fn since(mut self, version: &'static str) -> Self {
        self.since = Some(version);
        self
    }

    /// The type as a statement writes it, with its parameters : `VARCHAR(255)`, `NUMERIC(10, 2)`,
    /// `timestamp(3) with time zone`, `ENUM('a', 'b')`. `args` are the parameters in order, each written already, and
    /// `None` for one which was not given.
    #[must_use]
    pub fn written(&self, args: &[Option<String>]) -> String {
        let given: Vec<&str> = args.iter().flatten().map(String::as_str).collect();
        let inside = if given.is_empty() { String::new() } else { format!("({})", given.join(", ")) };
        match self.template {
            Some(template) => template.replacen("()", &inside, 1),
            None => format!("{}{inside}", self.name),
        }
    }

    /// The type as the panel is given it.
    #[must_use]
    pub fn to_document(&self) -> Document {
        let params = match self.params {
            Params::None => doc! { "kind": "none" },
            Params::Length { bounds, required } => {
                doc! { "kind": "length", "length": bounds.to_document(), "required": required }
            }
            Params::Precision { bounds, required } => {
                doc! { "kind": "precision", "precision": bounds.to_document(), "required": required }
            }
            Params::Decimal { precision, scale } => {
                doc! { "kind": "decimal", "precision": precision.to_document(), "scale": scale.to_document() }
            }
            Params::Values { most } => {
                doc! { "kind": "values", "most": i64::try_from(most).unwrap_or(i64::MAX) }
            }
        };
        let keyed = match self.keyed {
            Keyed::Yes => "yes",
            Keyed::Prefix => "prefix",
            Keyed::No => "no",
        };
        doc! {
            "name": self.name,
            "group": self.group.name(),
            "params": params,
            "autoIncrement": self.auto_increment,
            "serial": self.serial,
            "unsigned": self.unsigned,
            "collatable": self.collatable,
            "keyed": keyed,
            "note": self.note,
            "since": self.since.map_or(Bson::Null, Bson::from),
        }
    }
}

use Group::{
    Binary, Boolean, DateTime, Decimal, Document as Doc, Float, Identifier, Integer, Network, Other, Range, Spatial,
    Text,
};

/// The types MySQL and MariaDB share, then the ones of each.
macro_rules! mysql_types {
    ($($own:expr),* $(,)?) => {
        &[
            t("TINYINT", Integer, "-128 to 127, or 0 to 255 unsigned").auto().unsigned(),
            t("SMALLINT", Integer, "-32,768 to 32,767, or 0 to 65,535 unsigned").auto().unsigned(),
            t("MEDIUMINT", Integer, "-8,388,608 to 8,388,607, or 0 to 16,777,215 unsigned").auto().unsigned(),
            t("INT", Integer, "-2,147,483,648 to 2,147,483,647, or 0 to 4,294,967,295 unsigned").auto().unsigned(),
            t("BIGINT", Integer, "About ±9.2 × 10¹⁸, or 0 to 1.8 × 10¹⁹ unsigned").auto().unsigned(),
            t("BIT", Integer, "A field of 1 to 64 bits").precision(1, 64, Some(1)),
            t("BOOLEAN", Boolean, "TINYINT(1) : 0 is false, anything else true"),
            t("DECIMAL", Decimal, "Exact : up to 65 digits, 30 of them after the point")
                .decimal((1, 65, Some(10)), (0, 30, Some(0))),
            t("FLOAT", Float, "4 bytes, about 7 significant digits"),
            t("DOUBLE", Float, "8 bytes, about 15 significant digits"),
            t("DATE", DateTime, "A day : 1000-01-01 to 9999-12-31"),
            t("DATETIME", DateTime, "A day and a time, without a time zone").precision(0, 6, Some(0)),
            t("TIMESTAMP", DateTime, "A moment, kept in UTC : 1970 to 2038").precision(0, 6, Some(0)),
            t("TIME", DateTime, "A time of day, or a duration up to ±838 hours").precision(0, 6, Some(0)),
            t("YEAR", DateTime, "A year : 1901 to 2155"),
            t("CHAR", Text, "A text of a fixed length, padded with spaces").length(0, 255, Some(1), false).collated(),
            t("VARCHAR", Text, "A text up to a length, 65,535 bytes for the whole row")
                .length(0, 65_535, None, true)
                .collated(),
            t("TINYTEXT", Text, "A text up to 255 bytes").collated().prefix(),
            t("TEXT", Text, "A text up to 64 KB").collated().prefix(),
            t("MEDIUMTEXT", Text, "A text up to 16 MB").collated().prefix(),
            t("LONGTEXT", Text, "A text up to 4 GB").collated().prefix(),
            t("ENUM", Text, "One value of a list").values(65_535).collated(),
            t("SET", Text, "Any of the values of a list of up to 64").values(64).collated(),
            t("BINARY", Binary, "Bytes of a fixed length").length(0, 255, Some(1), false),
            t("VARBINARY", Binary, "Bytes up to a length").length(0, 65_535, None, true),
            t("TINYBLOB", Binary, "Up to 255 bytes").prefix(),
            t("BLOB", Binary, "Up to 64 KB").prefix(),
            t("MEDIUMBLOB", Binary, "Up to 16 MB").prefix(),
            t("LONGBLOB", Binary, "Up to 4 GB").prefix(),
            t("GEOMETRY", Spatial, "Any shape").unkeyed(),
            t("POINT", Spatial, "A point").unkeyed(),
            t("LINESTRING", Spatial, "A line of points").unkeyed(),
            t("POLYGON", Spatial, "A closed shape").unkeyed(),
            t("MULTIPOINT", Spatial, "Several points").unkeyed(),
            t("MULTILINESTRING", Spatial, "Several lines").unkeyed(),
            t("MULTIPOLYGON", Spatial, "Several shapes").unkeyed(),
            t("GEOMETRYCOLLECTION", Spatial, "Shapes of any kind").unkeyed(),
            $($own),*
        ]
    };
}

/// The types of MySQL.
static MYSQL: &[DataType] = mysql_types![
    t("JSON", Doc, "A JSON document, checked and kept in a binary form").unkeyed(),
    t("VECTOR", Other, "A list of 4-byte floats, for searches by similarity")
        .dimensions(1, 16_383)
        .since("MySQL 9.0")
        .unkeyed(),
];

/// The types of MariaDB.
static MARIADB: &[DataType] = mysql_types![
    t("JSON", Doc, "A LONGTEXT checked to hold JSON").prefix(),
    t("UUID", Identifier, "A UUID, kept in 16 bytes").since("MariaDB 10.7"),
    t("INET4", Network, "An IPv4 address").since("MariaDB 10.10"),
    t("INET6", Network, "An IPv6 address, or an IPv4 one").since("MariaDB 10.5"),
    t("VECTOR", Other, "A list of floats, for searches by similarity")
        .dimensions(1, 65_532)
        .since("MariaDB 11.7")
        .unkeyed(),
];

/// The types of PostgreSQL.
static POSTGRESQL: &[DataType] = &[
    t("smallint", Integer, "-32,768 to 32,767").auto(),
    t("integer", Integer, "-2,147,483,648 to 2,147,483,647").auto(),
    t("bigint", Integer, "About ±9.2 × 10¹⁸").auto(),
    t("smallserial", Integer, "A smallint the database numbers itself").serial(),
    t("serial", Integer, "An integer the database numbers itself").serial(),
    t("bigserial", Integer, "A bigint the database numbers itself").serial(),
    t("numeric", Decimal, "Exact : up to 131,072 digits before the point").decimal((1, 1000, None), (0, 1000, Some(0))),
    t("money", Decimal, "An amount of money, written with the currency of the server"),
    t("real", Float, "4 bytes, 6 significant digits"),
    t("double precision", Float, "8 bytes, 15 significant digits"),
    t("boolean", Boolean, "true, false or null"),
    t("character varying", Text, "A text up to a length, of any length without one")
        .length(1, 10_485_760, None, false)
        .collated(),
    t("character", Text, "A text of a fixed length, padded with spaces")
        .length(1, 10_485_760, Some(1), false)
        .collated(),
    t("text", Text, "A text of any length").collated(),
    t("bytea", Binary, "Bytes of any length"),
    t("bit", Binary, "A fixed number of bits").length(1, 83_886_080, Some(1), false),
    t("bit varying", Binary, "Bits up to a number").length(1, 83_886_080, None, false),
    t("date", DateTime, "A day"),
    t("time", DateTime, "A time of day, without a time zone").precision(0, 6, Some(6)),
    t("time with time zone", DateTime, "A time of day with a time zone")
        .precision(0, 6, Some(6))
        .template("time() with time zone"),
    t("timestamp", DateTime, "A day and a time, without a time zone").precision(0, 6, Some(6)),
    t("timestamp with time zone", DateTime, "A moment, kept in UTC (timestamptz)")
        .precision(0, 6, Some(6))
        .template("timestamp() with time zone"),
    t("interval", DateTime, "A duration").precision(0, 6, Some(6)),
    t("json", Doc, "A JSON document, kept as it was written").unkeyed(),
    t("jsonb", Doc, "A JSON document in a binary form, which GIN indexes"),
    t("xml", Doc, "An XML document").unkeyed(),
    t("uuid", Identifier, "A UUID"),
    t("inet", Network, "An IPv4 or IPv6 host, with its network"),
    t("cidr", Network, "An IPv4 or IPv6 network"),
    t("macaddr", Network, "A MAC address"),
    t("macaddr8", Network, "A MAC address in EUI-64 form"),
    t("point", Spatial, "A point of a plane"),
    t("line", Spatial, "An infinite line").unkeyed(),
    t("lseg", Spatial, "A segment of a line"),
    t("box", Spatial, "A rectangle"),
    t("path", Spatial, "An open or closed path").unkeyed(),
    t("polygon", Spatial, "A polygon"),
    t("circle", Spatial, "A circle"),
    t("int4range", Range, "A range of integer"),
    t("int8range", Range, "A range of bigint"),
    t("numrange", Range, "A range of numeric"),
    t("tsrange", Range, "A range of timestamp"),
    t("tstzrange", Range, "A range of timestamp with time zone"),
    t("daterange", Range, "A range of date"),
    t("int4multirange", Range, "Ranges of integer").since("PostgreSQL 14"),
    t("int8multirange", Range, "Ranges of bigint").since("PostgreSQL 14"),
    t("nummultirange", Range, "Ranges of numeric").since("PostgreSQL 14"),
    t("tsmultirange", Range, "Ranges of timestamp").since("PostgreSQL 14"),
    t("tstzmultirange", Range, "Ranges of timestamp with time zone").since("PostgreSQL 14"),
    t("datemultirange", Range, "Ranges of date").since("PostgreSQL 14"),
    t("tsvector", Other, "A document prepared for a full text search"),
    t("tsquery", Other, "A query of a full text search"),
    t("pg_lsn", Other, "A position in the write-ahead log"),
    t("pg_snapshot", Other, "A snapshot of the ids of transactions").since("PostgreSQL 13").unkeyed(),
];

/// The type of a field of MongoDB which holds free data : an object or a list (`bsonType: ["object", "array"]`).
pub(crate) const MIXED: &str = "mixed";

/// The types a field of MongoDB can be checked to have (`bsonType` of `$jsonSchema`).
static MONGODB: &[DataType] = &[
    t("string", Text, "A text"),
    t("int", Integer, "A 32-bit whole number"),
    t("long", Integer, "A 64-bit whole number"),
    t("double", Float, "A floating point number"),
    t("decimal", Decimal, "A 128-bit decimal number, exact"),
    t("number", Float, "Any number : int, long, double or decimal"),
    t("bool", Boolean, "true or false"),
    t("date", DateTime, "A moment, to the millisecond"),
    t("timestamp", DateTime, "A timestamp of MongoDB itself"),
    t("objectId", Identifier, "An ObjectId"),
    t("binData", Binary, "Bytes, or a UUID"),
    t("object", Doc, "An embedded document"),
    t("array", Doc, "A list"),
    t(MIXED, Doc, "An embedded document or a list, whatever is in it"),
    t("regex", Other, "A regular expression"),
    t("javascript", Other, "Code of JavaScript"),
    t("null", Other, "Only null"),
];

/// The types of a kind of database, in the order the panel lists them.
#[must_use]
pub fn of(kind: Kind) -> &'static [DataType] {
    match kind {
        Kind::MongoDb => MONGODB,
        Kind::MySql => MYSQL,
        Kind::MariaDb => MARIADB,
        Kind::PostgreSql => POSTGRESQL,
    }
}

/// The names a type is also known by, each with the name of the list : `INTEGER` of MySQL is its `INT`,
/// `varchar` of PostgreSQL its `character varying`.
const ALIASES: &[(Kind, &str, &str)] = &[
    (Kind::MySql, "INTEGER", "INT"),
    (Kind::MySql, "BOOL", "BOOLEAN"),
    (Kind::MySql, "NUMERIC", "DECIMAL"),
    (Kind::MySql, "DEC", "DECIMAL"),
    (Kind::MySql, "REAL", "DOUBLE"),
    (Kind::MySql, "DOUBLE PRECISION", "DOUBLE"),
    (Kind::MariaDb, "INTEGER", "INT"),
    (Kind::MariaDb, "BOOL", "BOOLEAN"),
    (Kind::MariaDb, "NUMERIC", "DECIMAL"),
    (Kind::MariaDb, "DEC", "DECIMAL"),
    (Kind::MariaDb, "REAL", "DOUBLE"),
    (Kind::MariaDb, "DOUBLE PRECISION", "DOUBLE"),
    (Kind::PostgreSql, "int2", "smallint"),
    (Kind::PostgreSql, "int", "integer"),
    (Kind::PostgreSql, "int4", "integer"),
    (Kind::PostgreSql, "int8", "bigint"),
    (Kind::PostgreSql, "serial2", "smallserial"),
    (Kind::PostgreSql, "serial4", "serial"),
    (Kind::PostgreSql, "serial8", "bigserial"),
    (Kind::PostgreSql, "decimal", "numeric"),
    (Kind::PostgreSql, "float4", "real"),
    (Kind::PostgreSql, "float8", "double precision"),
    (Kind::PostgreSql, "bool", "boolean"),
    (Kind::PostgreSql, "varchar", "character varying"),
    (Kind::PostgreSql, "char", "character"),
    (Kind::PostgreSql, "varbit", "bit varying"),
    (Kind::PostgreSql, "timestamptz", "timestamp with time zone"),
    (Kind::PostgreSql, "timestamp without time zone", "timestamp"),
    (Kind::PostgreSql, "timetz", "time with time zone"),
    (Kind::PostgreSql, "time without time zone", "time"),
    (Kind::MongoDb, "boolean", "bool"),
    (Kind::MongoDb, "objectid", "objectId"),
    (Kind::MongoDb, "bindata", "binData"),
];

/// The type of the list a name names, whatever the case of its letters and its spaces, or an alias of it.
#[must_use]
pub fn find(kind: Kind, name: &str) -> Option<&'static DataType> {
    let wanted = name.split_whitespace().collect::<Vec<&str>>().join(" ");
    let same = |listed: &str| listed.eq_ignore_ascii_case(&wanted);
    let listed = of(kind);
    listed.iter().find(|data_type| same(data_type.name)).or_else(|| {
        let alias = ALIASES.iter().find(|(of_kind, alias, _)| *of_kind == kind && same(alias))?;
        listed.iter().find(|data_type| data_type.name == alias.2)
    })
}

/// The aliases of a kind, as the panel is given them : `{ alias: name }`.
#[must_use]
pub fn aliases(kind: Kind) -> Document {
    ALIASES
        .iter()
        .filter(|(of_kind, _, _)| *of_kind == kind)
        .map(|(_, alias, name)| ((*alias).to_owned(), Bson::from(*name)))
        .collect()
}

/// Whether a name of a type which is not in the list can be written into a statement as it is : letters, digits,
/// spaces, `_`, `.`, `"`, `,` and parentheses (`geometry(Point, 4326)`, `public.citext`), and nothing that would end
/// the statement or start a comment.
#[must_use]
pub fn is_writable(name: &str) -> bool {
    !name.trim().is_empty()
        && name.chars().all(|character| {
            character.is_alphanumeric()
                || matches!(character, ' ' | '_' | '.' | '"' | ',' | '(' | ')' | '[' | ']' | '$')
        })
        && name.matches('(').count() == name.matches(')').count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_lists_its_types_once_each_with_what_it_takes() {
        for kind in Kind::ALL {
            let listed = of(kind);
            assert!(listed.len() >= 15, "{kind:?} lists {} types", listed.len());
            for (at, data_type) in listed.iter().enumerate() {
                assert!(!data_type.name.is_empty() && !data_type.note.is_empty(), "{kind:?} #{at}");
                let twice = listed[at + 1..].iter().any(|other| other.name.eq_ignore_ascii_case(data_type.name));
                assert!(!twice, "{kind:?} lists {} twice", data_type.name);
                assert_eq!(find(kind, data_type.name).map(|found| found.name), Some(data_type.name));
                match data_type.params {
                    Params::Length { bounds, .. } | Params::Precision { bounds, .. } => {
                        assert!(bounds.min <= bounds.max, "{}", data_type.name);
                        if let Some(default) = bounds.default {
                            assert!(bounds.holds(i64::from(default)), "{}", data_type.name);
                        }
                    }
                    Params::Decimal { precision, scale } => {
                        assert!(precision.min <= precision.max && scale.min <= scale.max, "{}", data_type.name);
                    }
                    Params::Values { most } => assert!(most > 0),
                    Params::None => {}
                }
                // What only a few types are : said of the ones of the kinds that have it.
                if data_type.unsigned {
                    assert!(kind.is_mysql(), "{}", data_type.name);
                }
                if data_type.serial {
                    assert_eq!(kind, Kind::PostgreSql, "{}", data_type.name);
                }
                if let Some(template) = data_type.template {
                    assert!(template.contains("()"), "{template}");
                }
            }
        }
        assert!(of(Kind::MySql).iter().any(|data_type| data_type.name == "VECTOR"));
        assert!(of(Kind::MariaDb).iter().any(|data_type| data_type.name == "INET6"));
        assert!(!of(Kind::MySql).iter().any(|data_type| data_type.name == "INET6"));
    }

    #[test]
    fn a_type_is_found_by_its_name_or_an_alias_whatever_its_letters() {
        assert_eq!(find(Kind::MySql, "varchar").map(|found| found.name), Some("VARCHAR"));
        assert_eq!(find(Kind::MySql, "integer").map(|found| found.name), Some("INT"));
        assert_eq!(find(Kind::PostgreSql, "VARCHAR").map(|found| found.name), Some("character varying"));
        assert_eq!(find(Kind::PostgreSql, "timestamptz").map(|found| found.name), Some("timestamp with time zone"));
        assert_eq!(find(Kind::PostgreSql, " double   precision ").map(|found| found.name), Some("double precision"));
        assert_eq!(find(Kind::MongoDb, "objectid").map(|found| found.name), Some("objectId"));
        assert_eq!(find(Kind::MySql, "VARCHAR2"), None);
        assert_eq!(find(Kind::PostgreSql, "citext"), None);
        let known = aliases(Kind::PostgreSql);
        assert_eq!(known.get_str("int8").ok(), Some("bigint"));
        assert!(aliases(Kind::MySql).get_str("int8").is_err());
    }

    #[test]
    fn a_type_writes_its_parameters_where_they_go() {
        let of = |kind, name| find(kind, name).copied().expect("a type of the list");
        let args =
            |list: &[Option<&str>]| list.iter().map(|arg| arg.map(str::to_owned)).collect::<Vec<Option<String>>>();
        assert_eq!(of(Kind::MySql, "VARCHAR").written(&args(&[Some("255")])), "VARCHAR(255)");
        assert_eq!(of(Kind::MySql, "DECIMAL").written(&args(&[Some("10"), Some("2")])), "DECIMAL(10, 2)");
        assert_eq!(of(Kind::MySql, "TEXT").written(&[]), "TEXT");
        assert_eq!(of(Kind::MySql, "DATETIME").written(&args(&[None])), "DATETIME");
        assert_eq!(of(Kind::PostgreSql, "timestamptz").written(&args(&[Some("3")])), "timestamp(3) with time zone");
        assert_eq!(of(Kind::PostgreSql, "timestamptz").written(&[]), "timestamp with time zone");
    }

    #[test]
    fn a_type_is_given_to_the_panel_with_what_it_takes() {
        let varchar = find(Kind::MySql, "VARCHAR").expect("a type").to_document();
        assert_eq!(varchar.get_str("group").ok(), Some("text"));
        let params = varchar.get_document("params").expect("params");
        assert_eq!(params.get_str("kind").ok(), Some("length"));
        let text = find(Kind::MySql, "TEXT").expect("a type").to_document();
        assert_eq!(text.get_str("keyed").ok(), Some("prefix"));
        let enumeration = find(Kind::MySql, "SET").expect("a type").to_document();
        assert_eq!(enumeration.get_document("params").ok().and_then(|params| params.get_i64("most").ok()), Some(64));
        for group in Group::ALL {
            assert!(!group.label().is_empty() && !group.name().is_empty());
        }
        assert!(Group::Decimal.is_number() && !Group::Text.is_number());
    }

    #[test]
    fn a_type_of_no_list_is_written_only_when_it_can_not_end_the_statement() {
        for name in ["citext", "geometry(Point, 4326)", "public.my_type", "\"Odd Type\"", "int[]", "hstore"] {
            assert!(is_writable(name), "{name}");
        }
        for name in ["", " ", "int; drop table x", "int -- x", "int /* x */", "text)", "x'y", "a\nb"] {
            assert!(!is_writable(name), "{name:?}");
        }
    }
}
