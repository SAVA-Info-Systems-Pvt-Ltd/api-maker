//! SQL text and values from the query objects of API Maker.
//!
//! The Node.js backend builds its SQL with `json-sql-builder2` : a query is an object
//! (`{ $from: 'shop.orders', $where: { total: { $gt: 5 } }, $orderBy: { id: -1 } }`), and the builder gives the
//! text for a dialect with the values apart (`SELECT * FROM "shop"."orders" WHERE "total" > $1 ORDER BY "id" DESC`
//! and `[5]`). A `find` of a request is handed to it as `$where`, so what it accepts and what it makes of it is
//! part of the API. This crate gives the same text and the same values for the forms the backend uses.
//!
//! The builder of Node.js is a general one, with about ninety operators. What is not written here yet is not
//! guessed : [`Error::Unsupported`] says so, and the caller answers that the request needs what is not done. The
//! tests compare with vectors of the real builder (`tests/data`, recorded with its version 1.0.24) : where it gives
//! SQL, this crate gives the same SQL or says `Unsupported`; where it throws, this crate never gives SQL.
//!
//! A `find` is written as MongoDB writes a filter, and json-sql-builder2 knows only a part of that. What a filter
//! of MongoDB says and an SQL database can answer is built here beyond the builder of Node.js (`mongo.rs` :
//! `$nor`, `$exists`, `$regex`, `$mod`, the operators of bits, `$expr`, `$comment`), and what it writes in a way no
//! database takes is written as SQL has it : `null` is compared with `IS NULL`, `$not` of a comparison is
//! `NOT (...)`, a list without values is a condition which is never (`$in`) or always (`$nin`) true, and so is a list
//! without conditions (`$or`, and `$and` and `$nor`), and an object which names no operator is refused
//! ([`Error::Refused`]) instead of leaving its column alone in the statement. The tests say which vectors those are
//! (`tests/common`).
//!
//! What the databases read differently is written so that they read it the same : what is more than itself in a
//! pattern of `LIKE`, the ends of a line in a regular expression, a remainder and a division of whole numbers. How is
//! a part of the [`Dialect`].

mod mongo;
pub mod mysql;
pub mod postgres;
mod select;
mod write;

use std::collections::HashSet;
use std::sync::LazyLock;

use am_value::js::number::number_to_string;
use am_value::js::value::as_number;
use bson::Bson;

pub use mongo::regex_of_like;
pub use select::{NUMBER, select};
pub use write::{BIND, delete, insert, is_wrapped, update};

/// How a kind of SQL database writes its statements : everything the builder needs to know of it.
///
/// A kind of database the builder does not know yet is one more value of this type : nothing in the builder
/// names a database.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dialect {
    /// The name json-sql-builder2 calls the dialect by.
    pub name: &'static str,
    /// The characters a name of a table or a column is written between.
    pub quotes: (char, char),
    /// How the place of a value is written.
    pub placeholder: Placeholder,
    /// How a part of the rows is asked for.
    pub paging: Paging,
    /// Whether a `DELETE` can say how many rows it removes at most (`$limit`).
    pub limit_in_delete: bool,
    /// Whether `column->key` names a place inside a JSON column.
    pub json_arrow: bool,
    /// Whether `GROUP BY` takes `ROLLUP`, `CUBE` and `GROUPING SETS` (`$rollup`, `$cube`, `$groupingSets`).
    pub grouping_sets: bool,
    /// How a column is matched against a regular expression (`$regex`).
    pub regex: RegexMatch,
    /// How the remainder of a division is written (`$mod`).
    pub remainder: Remainder,
    /// How the bits two numbers share are written (`$bitsAllSet`, ...).
    pub bit_and: BitAnd,
    /// The characters which mean more than themselves in a pattern of `LIKE`, besides `%` and `_`.
    pub like_reads: &'static str,
    /// Whether an empty text is `NULL` : it is asked for with the words for `NULL`.
    pub empty_text_is_null: bool,
    /// Whether arithmetic of two whole numbers gives a whole number of a size : a product which is too big is an error
    /// then, and a division can lose what is behind the point. A decimal number in front makes it arithmetic of decimals.
    pub whole_arithmetic: bool,
    /// What makes a number of any type the whole number before its point.
    pub whole: Around,
    /// What makes a number of any type one a remainder is taken of.
    pub exact: Around,
    /// What makes a number of any type a whole number of 64 bits : one whose bits can be read.
    pub long: Around,
    /// Whether the server says itself of what type a value is, by what stands beside it : beside a column of whole
    /// numbers `1.5` is refused as a whole number which is none. Such a number is told to be one ([`NUMBER`]).
    pub reads_types: bool,
    /// The most values of `$in` and `$nin` which are written one by one, and how a longer list is written. A server refuses more
    /// of them than it counts (1000 in a list of Oracle before 23ai, 2100 in a statement of SQL Server, 65535 in one of
    /// PostgreSQL), and the client of Oracle takes minutes to bind some ten thousand. `None` where a list has no end.
    pub long_list: Option<(usize, LongList)>,
}

/// How a list of many values is written as one value, from which the server reads the others.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LongList {
    /// `= ANY($1)` and `!= ALL($1)` : an array, whose items have the type of the column.
    Array,
    /// `IN (SELECT "v" FROM JSON_TABLE(:param1, '$[*]' COLUMNS ("v" NUMBER PATH '$')))` : numbers or texts as a list of JSON.
    JsonTable,
    /// `IN (SELECT [v] FROM OPENJSON(@param1) WITH ([v] BIGINT '$'))` : numbers or texts as a list of JSON.
    OpenJson,
}

/// What is written around a value : `CAST(` and ` AS BIGINT)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Around(pub &'static str, pub &'static str);

impl Around {
    /// Nothing : the value as it is.
    pub const NOTHING: Self = Self("", "");

    fn write(self, value: &str) -> String {
        format!("{}{value}{}", self.0, self.1)
    }
}

/// How a kind of database matches a text against a regular expression.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegexMatch {
    /// `column REGEXP pattern` : the options are written in front of the pattern, as the expressions of Perl take
    /// them (`(?im)`).
    Inline,
    /// `column ~ pattern` : the options are written in front of the pattern, as the expressions of POSIX which
    /// PostgreSQL extends take them (`(?in)`).
    Embedded,
    /// `REGEXP_LIKE(column, pattern, 'options')`.
    Function,
    /// The database has no regular expressions : an expression which says no more than its `LIKE` can (a text,
    /// `.`, `.*`, `[a-z]`, `^` and `$` at the ends) is written as one.
    Like,
}

/// How a kind of database writes the remainder of a division.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Remainder {
    /// `MOD(a, b)`
    Function,
    /// `(MOD(a, b) + 0)` : where a negative decimal number is divided without a rest, the remainder is `-0.00`, which the
    /// database takes for less than `0`. The sum makes it `0`.
    FunctionAndZero,
    /// `a % b`
    Operator,
}

/// How a kind of database writes the bits two numbers share.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BitAnd {
    /// `a & b`
    Operator,
    /// `BITAND(a, b)`
    Function,
}

/// How the place of a value is written in a statement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placeholder {
    /// `?` for every value.
    Question,
    /// A prefix and the number of the value, counted from one : `$1`, `@param1`, `:param1`.
    Numbered(&'static str),
}

/// The helpers of a query which ask for a part of the rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Paging {
    /// `LIMIT n OFFSET m` (`$limit`, `$offset`).
    LimitOffset {
        /// Rows can only be skipped when their number is limited.
        offset_needs_limit: bool,
    },
    /// `TOP(n)`, and `OFFSET m ROWS FETCH FIRST n ROWS ONLY` (`$top`, `$ssFetch`).
    TopAndFetch,
    /// `OFFSET m ROWS` and `FETCH NEXT n ROWS ONLY` (`$orOffset`, `$orFetch`).
    OffsetFetch,
}

impl Dialect {
    /// MySQL, and what speaks like it (TiDB, Percona).
    pub const MYSQL: Self = Self {
        name: "MySQL",
        quotes: ('`', '`'),
        placeholder: Placeholder::Question,
        paging: Paging::LimitOffset { offset_needs_limit: true },
        limit_in_delete: true,
        json_arrow: false,
        grouping_sets: false,
        regex: RegexMatch::Inline,
        remainder: Remainder::Function,
        bit_and: BitAnd::Operator,
        like_reads: "\\",
        empty_text_is_null: false,
        whole_arithmetic: true,
        whole: Around("TRUNCATE(", ", 0)"),
        exact: Around::NOTHING,
        long: Around::NOTHING,
        reads_types: false,
        // (Its values are written into the text by the driver.)
        long_list: None,
    };
    /// MariaDB.
    pub const MARIADB: Self = Self { name: "MariaDB", remainder: Remainder::FunctionAndZero, ..Self::MYSQL };
    /// PostgreSQL.
    pub const POSTGRESQL: Self = Self {
        name: "PostgreSQL",
        quotes: ('"', '"'),
        placeholder: Placeholder::Numbered("$"),
        paging: Paging::LimitOffset { offset_needs_limit: false },
        limit_in_delete: false,
        json_arrow: true,
        grouping_sets: true,
        regex: RegexMatch::Embedded,
        remainder: Remainder::Function,
        bit_and: BitAnd::Operator,
        like_reads: "\\",
        empty_text_is_null: false,
        whole_arithmetic: true,
        whole: Around("TRUNC(CAST(", " AS NUMERIC))"),
        exact: Around("CAST(", " AS NUMERIC)"),
        long: Around("CAST(", " AS BIGINT)"),
        reads_types: true,
        long_list: Some((10_000, LongList::Array)),
    };
    /// The dialects of the databases API Maker is delivered with.
    pub const BUILT_IN: [Self; 3] = [Self::MYSQL, Self::MARIADB, Self::POSTGRESQL];

    /// The built-in dialect json-sql-builder2 calls by this name.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        Self::BUILT_IN.into_iter().find(|dialect| dialect.name == name)
    }
}

/// How a builder reads a query.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Options {
    /// Whether a text can stand for more than itself, as it does for json-sql-builder2 : `__:text` for the SQL text,
    /// `~~name` for the value of another column, and `@name` and `ALL` in the place of a column for a variable and
    /// a word of SQL. API Maker builds every query of a request with it off (`am_core::engine::sql::OPTIONS`) : what a
    /// caller sends, and the code of an account, is a value where a value stands and the name of a column where a
    /// name stands. Two columns are compared with `$expr`.
    pub allow_inline_sql: bool,
}

impl Default for Options {
    /// The builder as json-sql-builder2 is : `__:text` is SQL, `~~name` is a column.
    fn default() -> Self {
        Self { allow_inline_sql: true }
    }
}

/// A statement : its text, and the values of its parameters in their order.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Built {
    /// The text.
    pub sql: String,
    /// The values.
    pub values: Vec<Bson>,
    /// Its rows are found the same way whatever the values are : a page of a table in no order, or the one row of a key. So a
    /// database can keep it, with its plan, for the next time it is asked. Whoever has it built says so.
    pub has_one_plan: bool,
}

/// Why a query gave no statement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The query is not valid : the message json-sql-builder2 throws for it.
    Message(String),
    /// json-sql-builder2 fails on the query with a `TypeError` of JavaScript, whose message this is.
    TypeError(String),
    /// A query which is no condition a database can be asked, in the words of this crate : what is wrong with it, and
    /// how it is written.
    Refused(String),
    /// A form of query this crate does not build yet.
    Unsupported,
}

/// The result of building.
pub type Result<T> = std::result::Result<T, Error>;

fn message<T>(text: impl Into<String>) -> Result<T> {
    Err(Error::Message(text.into()))
}

/// See [`Error::Refused`].
fn refused<T>(text: &str) -> Result<T> {
    Err(Error::Refused(format!("Error on building query. {text}")))
}

/// The names json-sql-builder2 knows as operators and helpers, and the words it refuses as names of variables.
struct Catalog {
    operators: HashSet<String>,
    reserved: HashSet<String>,
}

static CATALOG: LazyLock<Catalog> = LazyLock::new(|| {
    let list = |value: &serde_json::Value| -> HashSet<String> {
        value.as_array().into_iter().flatten().filter_map(|name| name.as_str().map(str::to_owned)).collect()
    };
    let dump: serde_json::Value = serde_json::from_str(include_str!("../assets/builder.json")).unwrap_or_default();
    Catalog { operators: list(&dump["operators"]), reserved: list(&dump["reservedWords"]) }
});

/// What builds one statement : the dialect, and the values found so far.
struct Builder {
    dialect: Dialect,
    options: Options,
    values: Vec<Bson>,
}

impl Builder {
    /// A builder of a dialect, which has found nothing yet.
    fn new(dialect: Dialect, options: Options) -> Self {
        Self { dialect, options, values: Vec::new() }
    }

    /// The statement it built.
    fn built(self, sql: String) -> Built {
        Built { sql, values: self.values, has_one_plan: false }
    }

    /// A name of a table or a column as the dialect writes it : every part between dots in quotes (`quote`).
    fn quote(&self, identifier: &str) -> Result<String> {
        if identifier == "*" {
            return Ok(identifier.to_owned());
        }
        if self.options.allow_inline_sql {
            if identifier == "ALL" {
                return Ok(identifier.to_owned());
            }
            if let Some(sql) = identifier.strip_prefix("__:") {
                return Ok(sql.to_owned());
            }
            if let Some(variable) = identifier.strip_prefix('@') {
                if !is_valid_identifier(variable) {
                    return message(format!("Using quoted identifiers - Invalid identifier '{identifier}' detected"));
                }
                return Ok(identifier.to_owned());
            }
        }
        let (left, right) = self.dialect.quotes;
        let mut quoted = String::with_capacity(identifier.len() + 8);
        for (index, part) in identifier.split('.').enumerate() {
            if index > 0 {
                quoted.push('.');
            }
            if part == "*" {
                quoted.push('*');
                continue;
            }
            quoted.push(left);
            for letter in part.chars() {
                quoted.push(letter);
                if letter == right {
                    quoted.push(letter);
                }
            }
            quoted.push(right);
        }
        Ok(quoted)
    }

    /// The place of a value in the text (`addValue`) : the value goes to the list, unless it is a text which stands
    /// for more than itself ([`Options::allow_inline_sql`]) : SQL (`__:NOW()`), another column (`~~price`).
    fn add_value(&mut self, value: &Bson) -> Result<String> {
        match value {
            Bson::String(text) => {
                if self.options.allow_inline_sql {
                    if let Some(sql) = text.strip_prefix("__:") {
                        return Ok(sql.to_owned());
                    }
                    if let Some(column) = text.strip_prefix("~~") {
                        return self.quote(column);
                    }
                }
            }
            Bson::Null | Bson::Undefined | Bson::Boolean(_) | Bson::DateTime(_) => {}
            other if as_number(other).is_some() => {}
            _ => return Err(Error::Unsupported),
        }
        self.values.push(value.clone());
        Ok(self.placeholder())
    }

    /// The place of a value which is never read as SQL or as the name of a column, whatever its text starts
    /// with : a pattern, or a value of an expression.
    fn bind(&mut self, value: Bson) -> String {
        self.values.push(value);
        self.placeholder()
    }

    /// A number at its place, told to be one of any size and with any fraction, for a server which reads it as the type of
    /// what stands beside it otherwise. A whole number stays one : an index of a column of whole numbers is of use for it.
    fn told(&self, number: f64, place: &str) -> String {
        let is_whole = number.fract() == 0.0 && number.abs() <= 9_007_199_254_740_991.0;
        if is_whole { self.dialect.long.write(place) } else { self.dialect.exact.write(place) }
    }

    /// The place of the value which was added last.
    fn placeholder(&self) -> String {
        let number = self.values.len();
        match self.dialect.placeholder {
            Placeholder::Question => "?".to_owned(),
            Placeholder::Numbered(prefix) => format!("{prefix}{number}"),
        }
    }
}

/// A name a variable can have (`isValidIdent`) : small letters, digits, `_` and `$`, no reserved word.
fn is_valid_identifier(name: &str) -> bool {
    let mut letters = name.bytes();
    let starts = letters.next().is_some_and(|first| first.is_ascii_lowercase() || first == b'_');
    starts
        && letters
            .all(|letter| letter.is_ascii_lowercase() || letter.is_ascii_digit() || letter == b'_' || letter == b'$')
        && !CATALOG.reserved.contains(&name.to_ascii_uppercase())
}

/// Whether a key names an operator or a helper, not a column.
fn is_operator(key: &str) -> bool {
    key.starts_with('$') || key == "__"
}

/// What JavaScript calls a primitive here (`isPrimitive`) : a text, a number, a boolean, `null`, a date.
fn is_primitive(value: &Bson) -> bool {
    matches!(value, Bson::String(_) | Bson::Boolean(_) | Bson::Null | Bson::DateTime(_)) || as_number(value).is_some()
}

/// `String(number)` of JavaScript.
fn number_text(value: &Bson) -> Option<String> {
    as_number(value).map(number_to_string)
}

#[cfg(test)]
mod tests {
    use bson::bson;

    use super::*;

    fn builder(dialect: Dialect) -> Builder {
        Builder::new(dialect, Options::default())
    }

    #[test]
    fn names_are_quoted_as_the_dialect_writes_them() {
        assert_eq!(builder(Dialect::MYSQL).quote("shop.orders").as_deref(), Ok("`shop`.`orders`"));
        assert_eq!(builder(Dialect::MYSQL).quote("we`ird").as_deref(), Ok("`we``ird`"));
        assert_eq!(builder(Dialect::POSTGRESQL).quote("public.a\"b").as_deref(), Ok("\"public\".\"a\"\"b\""));
        assert_eq!(builder(Dialect::POSTGRESQL).quote("SHOP.orders.*").as_deref(), Ok("\"SHOP\".\"orders\".*"));
        assert_eq!(builder(Dialect::MYSQL).quote("*").as_deref(), Ok("*"));
        assert_eq!(builder(Dialect::MYSQL).quote("__:COUNT(id)").as_deref(), Ok("COUNT(id)"));
        assert_eq!(builder(Dialect::MYSQL).quote("@total").as_deref(), Ok("@total"));
        assert_eq!(
            builder(Dialect::MYSQL).quote("@1bad"),
            Err(Error::Message("Using quoted identifiers - Invalid identifier '@1bad' detected".to_owned()))
        );
        assert!(builder(Dialect::MYSQL).quote("@select").is_err());

        // Every name is one of a column.
        let strict = Builder::new(Dialect::MYSQL, Options { allow_inline_sql: false });
        assert_eq!(strict.quote("__:COUNT(id)").as_deref(), Ok("`__:COUNT(id)`"));
        assert_eq!(strict.quote("@total").as_deref(), Ok("`@total`"));
        assert_eq!(strict.quote("@1bad").as_deref(), Ok("`@1bad`"));
        assert_eq!(strict.quote("ALL").as_deref(), Ok("`ALL`"));
        assert_eq!(strict.quote("*").as_deref(), Ok("*"));
    }

    #[test]
    fn values_get_the_placeholders_of_the_dialect() {
        for (dialect, first, second) in
            [(Dialect::MYSQL, "?", "?"), (Dialect::MARIADB, "?", "?"), (Dialect::POSTGRESQL, "$1", "$2")]
        {
            let mut builder = builder(dialect);
            assert_eq!(builder.add_value(&bson!(5)).as_deref(), Ok(first));
            assert_eq!(builder.add_value(&bson!("a")).as_deref(), Ok(second));
            assert_eq!(builder.values, [bson!(5), bson!("a")]);
        }
        let mut builder = builder(Dialect::POSTGRESQL);
        assert_eq!(builder.add_value(&bson!("__:NOW()")).as_deref(), Ok("NOW()"));
        assert_eq!(builder.add_value(&bson!("~~other.price")).as_deref(), Ok("\"other\".\"price\""));
        assert!(builder.values.is_empty());
        assert_eq!(builder.add_value(&bson!(null)).as_deref(), Ok("$1"));
        assert_eq!(builder.add_value(&bson!({ "a": 1 })), Err(Error::Unsupported));

        // Every value is a value.
        let mut strict = Builder::new(Dialect::POSTGRESQL, Options { allow_inline_sql: false });
        assert_eq!(strict.add_value(&bson!("__:NOW()")).as_deref(), Ok("$1"));
        assert_eq!(strict.add_value(&bson!("~~other.price")).as_deref(), Ok("$2"));
        assert_eq!(strict.values, [bson!("__:NOW()"), bson!("~~other.price")]);
    }
}
