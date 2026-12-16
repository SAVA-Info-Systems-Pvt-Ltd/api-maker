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
//! `$nor`, `$exists`, `$regex`, `$mod`, the operators of bits, `$expr`, `$comment`), and three things it writes
//! in a way no database takes are written as SQL has them : `null` is compared with `IS NULL`, `$not` of a
//! comparison is `NOT (...)`, and a list without values is a condition which is never (`$in`) or always (`$nin`)
//! true. The tests say which vectors those are (`tests/common`).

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

pub use select::select;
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
    };
    /// MariaDB.
    pub const MARIADB: Self = Self { name: "MariaDB", ..Self::MYSQL };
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
    /// Whether `__:text` stands for the SQL text itself, as it does for json-sql-builder2. API Maker builds every
    /// query of a request with it off (`am_core::engine::sql::OPTIONS`) : nothing a caller sends, nor the code of an
    /// account, is written into a statement as it is.
    pub allow_inline_sql: bool,
}

impl Default for Options {
    /// The builder as json-sql-builder2 is : `__:text` is SQL.
    fn default() -> Self {
        Self { allow_inline_sql: true }
    }
}

/// A statement : its text, and the values of its parameters in their order.
#[derive(Debug, Clone, PartialEq)]
pub struct Built {
    /// The text.
    pub sql: String,
    /// The values.
    pub values: Vec<Bson>,
}

/// Why a query gave no statement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The query is not valid : the message json-sql-builder2 throws for it.
    Message(String),
    /// json-sql-builder2 fails on the query with a `TypeError` of JavaScript, whose message this is.
    TypeError(String),
    /// A form of query this crate does not build yet.
    Unsupported,
}

/// The result of building.
pub type Result<T> = std::result::Result<T, Error>;

fn message<T>(text: impl Into<String>) -> Result<T> {
    Err(Error::Message(text.into()))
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
        Built { sql, values: self.values }
    }

    /// A name of a table or a column as the dialect writes it : every part between dots in quotes (`quote`).
    fn quote(&self, identifier: &str) -> Result<String> {
        if identifier == "*" || identifier == "ALL" {
            return Ok(identifier.to_owned());
        }
        if self.options.allow_inline_sql
            && let Some(sql) = identifier.strip_prefix("__:")
        {
            return Ok(sql.to_owned());
        }
        if let Some(variable) = identifier.strip_prefix('@') {
            if !is_valid_identifier(variable) {
                return message(format!("Using quoted identifiers - Invalid identifier '{identifier}' detected"));
            }
            return Ok(identifier.to_owned());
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

    /// The place of a value in the text (`addValue`) : the value goes to the list, unless it is a text which
    /// stands for SQL itself (`__:NOW()`) or for another column (`~~price`).
    fn add_value(&mut self, value: &Bson) -> Result<String> {
        match value {
            Bson::String(text) => {
                if self.options.allow_inline_sql
                    && let Some(sql) = text.strip_prefix("__:")
                {
                    return Ok(sql.to_owned());
                }
                if let Some(column) = text.strip_prefix("~~") {
                    return self.quote(column);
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

        let strict = Builder::new(Dialect::MYSQL, Options { allow_inline_sql: false });
        assert_eq!(strict.quote("__:COUNT(id)").as_deref(), Ok("`__:COUNT(id)`"));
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
    }
}
