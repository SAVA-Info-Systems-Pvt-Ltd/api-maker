//! What a `find` gives on every kind of SQL database, for every operator it takes, alone and in every combination.
//!
//! Filters made by chance (counted from a seed : a run is the same every time) are asked of a table which has a column of every
//! type, through the schema based and the generated APIs, and every answer is compared with the rows the filter says, worked
//! out here as SQL reads a condition : a comparison with `NULL` is neither true nor false. An answer which is another one, and
//! a filter the database refuses, fail the test with the filter.
//!
//! The tests need a Redis (`AM_TEST_REDIS`) and the servers they are about (`AM_TEST_MYSQL`, `AM_TEST_MARIADB`, `AM_TEST_PERCONA`,
//! `AM_TEST_TIDB`, `AM_TEST_POSTGRESQL`) : one which is not named is not tested. `AM_TEST_FINDS` asks for another number of
//! filters, `AM_TEST_FINDS_SEED` for other ones, and `AM_TEST_FINDS_ONLY` names the ones to ask, as a list of JSON : to find out
//! what of a filter is answered wrongly.

use am_value::js::value::as_number;
use bson::{Bson, Document, bson, doc};
use futures_util::StreamExt;

use super::row_owner_live_tests::{Said, Site};
use crate::app::collection;
use crate::consts::{InstanceApi, InstanceApiKind as K};

#[path = "../../../am-value/tests/common/chance.rs"]
mod chance;
use chance::Chance;

/// What a column holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Of {
    /// Whole numbers.
    Whole,
    /// Whole numbers of more than 32 bits.
    Big,
    /// Numbers with a fraction, kept as decimals.
    Part,
    /// Numbers with a fraction, kept as floating points.
    Wide,
    /// Texts of small letters : every collation has them in one order.
    Plain,
    /// Texts with everything a pattern or a statement could take for more than itself.
    Words,
    /// The same in a column for texts of any length.
    Long,
    /// Dates.
    When,
    /// Yes and no.
    Flag,
}

const COLUMNS: [(&str, Of); 10] = [
    ("id", Of::Whole),
    ("whole", Of::Whole),
    ("big", Of::Big),
    ("part", Of::Part),
    ("wide", Of::Wide),
    ("plain", Of::Plain),
    ("words", Of::Words),
    ("long_words", Of::Long),
    ("happened", Of::When),
    ("flag", Of::Flag),
];

const PLAIN: [&str; 8] = ["a", "al", "alpha", "alphabet", "be", "beta", "gamma", "zeta"];
const WORDS: [&str; 32] = [
    "alpha", "beta", "a%b", "a_b", "a\\b", "axb", "50%", "50x", "[x]", "x", "x]y", "~~plain", "~~words", "__:1=1",
    "it's", "quo\"te", "a.b", "a+b", "(z)", "日本", "@name", "all", "0", "7", "null", "a|b", "al\nbe", "", "--", "$5",
    "a\\%b", "a`b",
];
/// Milliseconds of dates, all of them whole seconds.
const DATES: [i64; 5] = [0, 1_700_000_000_000, 1_700_000_001_000, 1_709_202_030_000, 1_735_689_600_000];

/// Patterns of `LIKE`, with and without the characters which mean more in it.
const PATTERNS: [&str; 23] = [
    "al%", "%a", "%et%", "%", "_", "a_b", "a%b", "a\\%b", "a\\_b", "%\\%", "50\\%", "[x]", "%[%", "%]%", "a\\\\b",
    "a\\b", "%'%", "~~words", "~~%", "__:%", "%a%a%", "alpha", "$_",
];
/// Regular expressions every database reads the same way.
const REGEXES: [&str; 20] = [
    "^al", "a$", "^a.b$", "et", "be.a", "^(al|be)", "a+l", "^x?$", "\\.", "\\[x\\]", "[0-9]+", "^[a-c]", "%", "_",
    "\\\\", "l.b", "^be", "[^a-z]", "^$", "日",
];

impl Of {
    /// The type of the column in a kind of database.
    fn sql(self, kind: &str) -> &'static str {
        match (kind, self) {
            ("POSTGRE_SQL_DB", Self::Wide) => "DOUBLE PRECISION",
            ("POSTGRE_SQL_DB", Self::When) => "TIMESTAMPTZ",
            (_, Self::When) => "DATETIME(3)",
            (_, Self::Wide) => "DOUBLE",
            (_, Self::Whole) => "INT",
            (_, Self::Big) => "BIGINT",
            (_, Self::Part) => "DECIMAL(12,3)",
            (_, Self::Plain | Self::Words) => "VARCHAR(80)",
            (_, Self::Long) => "TEXT",
            (_, Self::Flag) => "BOOLEAN",
        }
    }

    /// The type of the column in the schema.
    fn schema(self) -> &'static str {
        match self {
            Self::Whole | Self::Big | Self::Part | Self::Wide => "number",
            Self::Plain | Self::Words | Self::Long => "string",
            Self::When => "date",
            Self::Flag => "boolean",
        }
    }

    /// A value the column can hold.
    fn value(self, chance: &mut Chance) -> Bson {
        match self {
            Self::Whole => Bson::Int32(*chance.pick(&[-7, -1, 0, 1, 2, 3, 5, 6, 7, 8, 12, 35, 100])),
            Self::Big => Bson::Int64(*chance.pick(&[-5, 0, 1, 34, 35, 4_294_967_296, 9_007_199_254_740_991])),
            Self::Part => Bson::Double(*chance.pick(&[-2.5, 0.0, 0.5, 1.25, 2.5, 3.0, 10.0, 99.999])),
            Self::Wide => Bson::Double(*chance.pick(&[-0.25, 0.0, 0.5, 1.5, 3.0, 7.0, 1e10])),
            Self::Plain => Bson::from(*chance.pick(&PLAIN)),
            Self::Words | Self::Long => Bson::from(*chance.pick(&WORDS)),
            Self::When => Bson::DateTime(bson::DateTime::from_millis(*chance.pick(&DATES))),
            Self::Flag => Bson::Boolean(chance.once_in(2)),
        }
    }
}

/// `NULL` of SQL among the values of a comparison : neither true nor false.
type Truth = Option<bool>;

thread_local! {
    /// Whether the sides of a comparison of `$expr` were nearer to each other than the databases are exact : each of them divides
    /// to its own number of digits, and `99.999` is a decimal number in one column and the nearest binary one in another.
    static IN_DOUBT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// How far from a number a database can be which holds it : not at all from one which is short as a decimal number and as a
/// binary one.
fn held_off(number: f64) -> f64 {
    if (number * 1024.0).fract() == 0.0 && number.abs() < 1e12 { 0.0 } else { number.abs() * 1e-12 }
}

fn and(parts: impl IntoIterator<Item = Truth>) -> Truth {
    let parts: Vec<Option<bool>> = parts.into_iter().collect();
    if parts.contains(&Some(false)) {
        return Some(false);
    }
    (!parts.contains(&None)).then_some(true)
}

fn or(parts: impl IntoIterator<Item = Truth>) -> Truth {
    not(and(parts.into_iter().map(not)))
}

fn not(one: Truth) -> Truth {
    one.map(|one| !one)
}

/// How a kind of database reads values.
#[derive(Clone, Copy)]
struct How;

impl How {
    /// The value as the database holds it.
    fn held(self, value: &Bson) -> Option<Bson> {
        match value {
            Bson::Null | Bson::Undefined => None,
            other => Some(other.clone()),
        }
    }

    fn compared(self, left: &Bson, right: &Bson) -> Option<std::cmp::Ordering> {
        let (left, right) = (self.held(left)?, self.held(right)?);
        match (&left, &right) {
            (Bson::String(left), Bson::String(right)) => Some(left.cmp(right)),
            (Bson::DateTime(left), Bson::DateTime(right)) => Some(left.cmp(right)),
            (Bson::Boolean(left), Bson::Boolean(right)) => Some(left.cmp(right)),
            _ => as_number(&left)?.partial_cmp(&as_number(&right)?),
        }
    }

    fn is(self, operator: &str, left: &Bson, right: &Bson) -> Truth {
        use std::cmp::Ordering::{Greater, Less};
        let order = self.compared(left, right)?;
        Some(match operator {
            "$eq" => order.is_eq(),
            "$ne" => order.is_ne(),
            "$gt" => order == Greater,
            "$gte" => order != Less,
            "$lt" => order == Less,
            _ => order != Greater,
        })
    }

    /// What an operator says of the value of a column.
    fn operator(self, value: &Bson, operator: &str, operand: &Bson) -> Truth {
        let held = self.held(value);
        let null = |wanted: bool| Some(held.is_none() == wanted);
        let text = || match &held {
            Some(Bson::String(text)) => Some(text.as_str()),
            _ => None,
        };
        let number = || held.as_ref().and_then(as_number);
        match (operator, operand) {
            ("$eq", operand) if self.held(operand).is_none() => null(true),
            ("$ne", operand) if self.held(operand).is_none() => null(false),
            ("$eq" | "$ne" | "$gt" | "$gte" | "$lt" | "$lte", _) => self.is(operator, value, operand),
            ("$in" | "$nin", Bson::Array(list)) => {
                let (nulls, values): (Vec<&Bson>, Vec<&Bson>) = list.iter().partition(|item| self.held(item).is_none());
                let any = or(values.iter().map(|item| self.is("$eq", value, item)));
                match (operator, values.is_empty(), nulls.is_empty()) {
                    ("$in", true, true) => Some(false),
                    ("$in", _, true) => any,
                    ("$in", ..) => or([any, null(true)]),
                    (_, true, true) => Some(true),
                    (_, true, false) => null(false),
                    _ => not(any),
                }
            }
            ("$exists", flag) => null(!am_value::js::value::is_truthy(flag)),
            ("$isNull", Bson::Boolean(wanted)) => null(*wanted),
            ("$not", Bson::Document(operators)) => not(and(self.operators(value, operators))),
            ("$between", Bson::Document(range)) => {
                and([self.is("$gte", value, &range["$min"]), self.is("$lte", value, &range["$max"])])
            }
            ("$like", Bson::String(pattern)) => self.like(text(), &tokens(pattern)),
            ("$contains", Bson::String(part)) => self.like(text(), &around(part, true, true)),
            ("$startsWith", Bson::String(part)) => self.like(text(), &around(part, false, true)),
            ("$endsWith", Bson::String(part)) => self.like(text(), &around(part, true, false)),
            ("$mod", Bson::Array(pair)) => {
                let [divisor, remainder] = [0, 1].map(|at| as_number(&pair[at]).unwrap_or(f64::NAN));
                Some(number()?.trunc() % divisor == remainder)
            }
            ("$bitsAllSet" | "$bitsAnySet" | "$bitsAllClear" | "$bitsAnyClear", mask) => {
                let mask: i64 = match mask {
                    Bson::Array(positions) => {
                        positions.iter().filter_map(as_number).fold(0, |mask, at| mask | (1_i64 << whole(at)))
                    }
                    number => whole(as_number(number).unwrap_or_default()),
                };
                let shared = whole(number()?) & mask;
                Some(match operator {
                    "$bitsAllSet" => shared == mask,
                    "$bitsAnySet" => shared != 0,
                    "$bitsAllClear" => shared == 0,
                    _ => shared != mask,
                })
            }
            other => panic!("not worked out : {other:?}"),
        }
    }

    /// Whether a text is the one a pattern says, from its beginning to its end.
    fn like(self, text: Option<&str>, pattern: &[Token]) -> Truth {
        Some(says(&text?.chars().collect::<Vec<_>>(), pattern))
    }

    /// All operators of a column, `$regex` with its options.
    fn operators<'a>(self, value: &'a Bson, operators: &'a Document) -> impl Iterator<Item = Truth> + 'a {
        operators.iter().filter(|(name, _)| *name != "$options").map(move |(name, operand)| {
            if name != "$regex" {
                return self.operator(value, name, operand);
            }
            let Some(Bson::String(text)) = self.held(value) else { return None };
            let options = operators.get_str("$options").unwrap_or_default();
            // `%` at an end : the pattern of `LIKE`.
            if let Some(pattern) = operand.as_str().filter(|text| text.starts_with('%') || text.ends_with('%')) {
                return self.like(Some(&text), &tokens(pattern));
            }
            let expression =
                regress::Regex::with_flags(operand.as_str().expect("a text"), options).expect("an expression");
            Some(expression.find(&text).is_some())
        })
    }

    /// The value of a part of `$expr`, and how far from it a database can be.
    fn worth(self, row: &Document, value: &Bson) -> (Bson, f64) {
        let plain = |value: &Bson| (value.clone(), as_number(value).map_or(0.0, held_off));
        match value {
            Bson::String(text) => match text.strip_prefix('$') {
                Some(column) => plain(row.get(column).unwrap_or(&Bson::Null)),
                None => plain(value),
            },
            Bson::Document(object) => {
                let (operator, of) = object.iter().next().expect("an operator");
                if operator == "$literal" {
                    return plain(of);
                }
                let list = of.as_array().map_or_else(|| std::slice::from_ref(of), Vec::as_slice);
                let numbers: Option<Vec<(f64, f64)>> = list
                    .iter()
                    .map(|one| self.worth(row, one))
                    .map(|(number, off)| Some((as_number(&number)?, off)))
                    .collect();
                let Some(numbers) = numbers else { return (Bson::Null, 0.0) };
                let (one, one_off) = numbers[0];
                let (two, two_off) = numbers.get(1).copied().unwrap_or_default();
                let (number, off) = match operator.as_str() {
                    "$add" => (numbers.iter().map(|one| one.0).sum(), numbers.iter().map(|one| one.1).sum()),
                    "$subtract" => (one - two, one_off + two_off),
                    "$multiply" => numbers.iter().skip(1).fold(numbers[0], |(product, off), (number, number_off)| {
                        (product * number, off * number.abs() + number_off * product.abs() + off * number_off)
                    }),
                    // (Something which is nearly nothing can be nothing in a database : its quotient is any number then.)
                    "$divide" | "$mod" if two.abs() <= two_off && two_off > 0.0 => (0.0, f64::INFINITY),
                    "$divide" | "$mod" if two == 0.0 => return (Bson::Null, 0.0),
                    "$divide" => {
                        let quotient = one / two;
                        // The shortest quotient has five digits behind its point (MySQL).
                        let is_short = (quotient * 16.0).fract() == 0.0 && one_off + two_off == 0.0;
                        let off = (one_off + quotient.abs() * two_off) / (two.abs() - two_off);
                        (quotient, if is_short { 0.0 } else { off + 1e-4 })
                    }
                    "$mod" => {
                        let (rest, off) = (one % two, one_off + (one / two).abs() * two_off);
                        // Next to a whole number of times, the remainder is nothing for one and nearly the divisor for another.
                        let is_at_the_edge = off > 0.0 && (rest.abs() <= off || two.abs() - rest.abs() <= off);
                        (rest, if is_at_the_edge { two.abs() } else { off })
                    }
                    "$abs" => (one.abs(), one_off),
                    other => panic!("not worked out : {other}"),
                };
                (Bson::Double(number), off + held_off(number))
            }
            other => plain(other),
        }
    }

    fn expression(self, row: &Document, expression: &Bson) -> Truth {
        let (operator, of) = expression.as_document().and_then(|object| object.iter().next()).expect("an operator");
        let list = of.as_array().map_or_else(|| std::slice::from_ref(of), Vec::as_slice);
        match operator.as_str() {
            "$and" => and(list.iter().map(|one| self.expression(row, one))),
            "$or" => or(list.iter().map(|one| self.expression(row, one))),
            "$not" => not(self.expression(row, &list[0])),
            comparison => {
                let is_null = |side: &Bson| {
                    self.held(side.as_document().map_or(side, |of| of.get("$literal").unwrap_or(side))).is_none()
                };
                let [(left, left_off), (right, right_off)] = [0, 1].map(|at| self.worth(row, &list[at]));
                let off = left_off + right_off;
                if let (Some(left), Some(right)) = (as_number(&left), as_number(&right))
                    && (off.is_nan() || (off > 0.0 && (left - right).abs() <= off))
                {
                    IN_DOUBT.set(true);
                }
                // `null` which is written asks for a column without a value. One a column gives is compared, and equal to nothing.
                match (comparison, is_null(&list[0]), is_null(&list[1])) {
                    ("$eq" | "$ne", _, true) => self.operator(&left, comparison, &Bson::Null),
                    ("$eq" | "$ne", true, _) => self.operator(&right, comparison, &Bson::Null),
                    _ => self.is(comparison, &left, &right),
                }
            }
        }
    }

    /// What a filter says of a row.
    fn find(self, row: &Document, find: &Document) -> Truth {
        and(find.iter().filter(|(key, value)| !says_nothing(key, value)).map(|(key, value)| {
            let list = || {
                let finds = value.as_array().into_iter().flatten().filter_map(Bson::as_document);
                finds
                    .filter(|one| !one.iter().all(|(key, value)| says_nothing(key, value)))
                    .map(|one| self.find(row, one))
            };
            match key.as_str() {
                "$and" => and(list()),
                "$or" => or(list()),
                "$nor" => not(or(list())),
                "$expr" => self.expression(row, value),
                column => match value {
                    Bson::Document(operators) => and(self.operators(&row[column], operators)),
                    value => self.operator(&row[column], "$eq", value),
                },
            }
        }))
    }
}

/// Whether a part of a filter says nothing about the rows : a note, and a list of conditions which say nothing.
fn says_nothing(key: &str, value: &Bson) -> bool {
    let nothing = |find: &Document| find.iter().all(|(key, value)| says_nothing(key, value));
    match key {
        "$comment" => true,
        // (Any of no conditions is never true.)
        "$or" if value.as_array().is_some_and(Vec::is_empty) => false,
        "$and" | "$or" | "$nor" => {
            value.as_array().is_some_and(|list| list.iter().filter_map(Bson::as_document).all(nothing))
        }
        _ => false,
    }
}

/// A piece of a pattern of `LIKE`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Token {
    Any,
    One,
    Letter(char),
}

/// The pieces of a pattern : `\%`, `\_` and `\\` are the characters themselves.
fn tokens(pattern: &str) -> Vec<Token> {
    let mut letters = pattern.chars().peekable();
    let mut tokens = Vec::new();
    while let Some(letter) = letters.next() {
        tokens.push(match letter {
            '%' => Token::Any,
            '_' => Token::One,
            '\\' => Token::Letter(letters.next_if(|next| matches!(next, '%' | '_' | '\\')).unwrap_or('\\')),
            other => Token::Letter(other),
        });
    }
    tokens
}

fn around(part: &str, before: bool, after: bool) -> Vec<Token> {
    let letters = part.chars().map(Token::Letter);
    before.then_some(Token::Any).into_iter().chain(letters).chain(after.then_some(Token::Any)).collect()
}

fn says(text: &[char], pattern: &[Token]) -> bool {
    match pattern.split_first() {
        None => text.is_empty(),
        Some((Token::Any, rest)) => (0..=text.len()).any(|from| says(&text[from..], rest)),
        Some((Token::One, rest)) => !text.is_empty() && says(&text[1..], rest),
        Some((Token::Letter(letter), rest)) => text.first() == Some(letter) && says(&text[1..], rest),
    }
}

#[expect(clippy::cast_possible_truncation, reason = "whole numbers of the test")]
fn whole(number: f64) -> i64 {
    number.trunc() as i64
}

/// Makes filters.
struct Maker<'a> {
    chance: &'a mut Chance,
}

impl Maker<'_> {
    fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        self.chance.pick(items)
    }

    /// One operator of a column with its operand.
    fn operator(&mut self, of: Of, deep: usize) -> Document {
        if deep > 0 && self.chance.once_in(7) {
            return doc! { "$not": self.operators(of, deep - 1) };
        }
        let everywhere = ["$eq", "$ne", "$in", "$nin", "$exists", "$isNull"];
        let ordered = ["$gt", "$gte", "$lt", "$lte", "$between"];
        let texts = ["$like", "$contains", "$startsWith", "$endsWith", "$regex", "$regex", "$like"];
        let numbers = ["$mod", "$bitsAllSet", "$bitsAnySet", "$bitsAllClear", "$bitsAnyClear"];
        let choice: Vec<&str> = match of {
            Of::Whole | Of::Big => [&everywhere[..], &ordered, &numbers].concat(),
            Of::Part | Of::Wide => [&everywhere[..], &ordered, &["$mod"]].concat(),
            Of::When => [&everywhere[..], &ordered].concat(),
            // (The APIs take a text, a number and a date for `$gt` and its kind.)
            Of::Flag => everywhere.to_vec(),
            Of::Plain => [&everywhere[..], &ordered, &texts].concat(),
            Of::Words | Of::Long => [&everywhere[..], &texts].concat(),
        };
        let operator = self.pick(&choice);
        // A number the column can not hold now and then : no row has it, and every row is less or more.
        let value_of = |chance: &mut Chance| {
            if matches!(of, Of::Whole | Of::Big) && chance.once_in(8) {
                return Bson::Double(*chance.pick(&[0.5, 5.5, -1.5, 3e9, -3e9, 1e19]));
            }
            of.value(chance)
        };
        let null = |chance: &mut Chance, value: Bson| if chance.once_in(12) { Bson::Null } else { value };
        let operand = match operator {
            "$eq" | "$ne" => {
                let value = value_of(self.chance);
                null(self.chance, value)
            }
            "$in" | "$nin" => {
                let count = self.chance.below(4);
                (0..count)
                    .map(|_| {
                        let value = value_of(self.chance);
                        null(self.chance, value)
                    })
                    .collect::<Vec<_>>()
                    .into()
            }
            "$exists" | "$isNull" => Bson::Boolean(self.chance.once_in(2)),
            "$between" => bson!({ "$min": value_of(self.chance), "$max": value_of(self.chance) }),
            "$like" => Bson::from(self.pick(&PATTERNS)),
            "$contains" | "$startsWith" | "$endsWith" => Bson::from(
                self.pick(&["a", "%", "_", "\\", "[", "]", "al", "b", "~~", "__:", "'", "5", "日", "x]", "[x"]),
            ),
            "$regex" => {
                let mut found = doc! { "$regex": self.pick(&REGEXES) };
                if self.chance.once_in(3) {
                    found.insert("$options", self.pick(&["", "i", "s", "m", "ims", "is"]));
                }
                return found;
            }
            "$mod" => bson!([*self.chance.pick(&[1, 2, 3, 4, 7]), *self.chance.pick(&[0, 1, 2, -1])]),
            bits if bits.starts_with("$bits") => {
                if self.chance.once_in(2) {
                    Bson::Int32(*self.chance.pick(&[0, 1, 2, 3, 34, 35, 64]))
                } else {
                    (0..self.chance.below(3))
                        .map(|_| Bson::Int32(*self.chance.pick(&[0, 1, 5, 32, 40])))
                        .collect::<Vec<_>>()
                        .into()
                }
            }
            _ => value_of(self.chance),
        };
        Document::from_iter([(operator.to_owned(), operand)])
    }

    /// One, two or three operators of a column.
    fn operators(&mut self, of: Of, deep: usize) -> Document {
        let mut operators = Document::new();
        for _ in 0..=self.chance.below(3) {
            operators.extend(self.operator(of, deep));
        }
        operators
    }

    /// A number of `$expr`.
    fn number(&mut self, deep: usize) -> Bson {
        if deep > 0 && self.chance.once_in(2) {
            let [one, two] = [0, 1].map(|_| self.number(deep - 1));
            return match self.chance.below(8) {
                0 => bson!({ "$add": [one, two, self.number(0)] }),
                1 => bson!({ "$multiply": [one, two] }),
                2 | 3 => bson!({ "$subtract": [one, two] }),
                4 => bson!({ "$divide": [one, two] }),
                5 => bson!({ "$mod": [one, two] }),
                6 => bson!({ "$abs": one }),
                _ => bson!({ "$abs": [one] }),
            };
        }
        match self.chance.below(4) {
            0 => bson!({ "$literal": *self.chance.pick(&[1, 2, 7]) }),
            1 => Bson::Double(*self.chance.pick(&[0.5, 1.5, 2.0, 3.0, -1.25])),
            _ => Bson::from(self.pick(&["$whole", "$part", "$wide", "$id"])),
        }
    }

    fn expression(&mut self, deep: usize) -> Bson {
        if deep > 0 && self.chance.once_in(2) {
            let one = self.expression(deep - 1);
            return match self.chance.below(4) {
                0 => bson!({ "$not": [one] }),
                1 => bson!({ "$not": one }),
                2 => bson!({ "$and": [one, self.expression(deep - 1)] }),
                _ => bson!({ "$or": [one, self.expression(deep - 1)] }),
            };
        }
        let sign = self.pick(&["$eq", "$ne", "$gt", "$gte", "$lt", "$lte"]);
        let sides = match self.chance.below(6) {
            0 => bson!(["$plain", self.pick(&PLAIN)]),
            1 => bson!([{ "$literal": self.pick(&PLAIN) }, "$plain"]),
            2 => bson!(["$happened", Bson::DateTime(bson::DateTime::from_millis(*self.chance.pick(&DATES)))]),
            _ => bson!([self.number(2), self.number(1)]),
        };
        bson!({ sign: sides })
    }

    /// A filter : columns, and conditions of conditions.
    fn find(&mut self, deep: usize) -> Document {
        let mut find = Document::new();
        for _ in 0..=self.chance.below(3) {
            match self.chance.below(if deep > 0 { 9 } else { 5 }) {
                0..=4 => {
                    let (column, of) = *self.chance.pick(&COLUMNS);
                    let is_plain = self.chance.once_in(4);
                    let value = if is_plain { of.value(self.chance) } else { self.operators(of, 2).into() };
                    find.insert(column, value);
                }
                5 if self.chance.once_in(3) => {
                    find.insert("$comment", "a note");
                }
                5 | 6 => {
                    find.insert("$expr", self.expression(2));
                }
                _ => {
                    let name = self.pick(&["$and", "$or", "$or", "$nor"]);
                    let count = if self.chance.once_in(15) { 0 } else { 1 + self.chance.below(3) };
                    find.insert(name, (0..count).map(|_| Bson::from(self.find(deep - 1))).collect::<Vec<_>>());
                }
            }
        }
        find
    }
}

/// The rows of the table : every value of every column, and `NULL` in one of six.
fn rows() -> Vec<Document> {
    let mut chance = Chance::new(7);
    let mut value = |id: i32, name: &str, of: Of| match name {
        "id" => Bson::Int32(id),
        "words" if id <= 32 => Bson::from(WORDS[usize::try_from(id).unwrap_or(1) - 1]),
        _ if chance.once_in(6) => Bson::Null,
        _ => of.value(&mut chance),
    };
    (1..=48).map(|id| COLUMNS.iter().map(|(name, of)| ((*name).to_owned(), value(id, name, *of))).collect()).collect()
}

fn id_of(row: &Document) -> i64 {
    whole(as_number(&row["id"]).expect("an id"))
}

/// The ids of the rows a filter says, and whether every database says the same : not where a row depends on how a quotient is
/// rounded.
fn wanted_of(how: How, rows: &[Document], find: &Document) -> (Vec<i64>, bool) {
    IN_DOUBT.set(false);
    let wanted = rows.iter().filter(|row| how.find(row, find) == Some(true)).map(id_of).collect();
    (wanted, !IN_DOUBT.take())
}

/// The table with its rows, in a kind of database.
struct Things {
    site: Site,
    how: How,
    rows: Vec<Document>,
}

impl Things {
    async fn open(name: &str, kind: &'static str, variable: &str) -> Option<Self> {
        let site = Site::open(name, kind, variable).await?;
        let quoted = |name: &str| site.quoted(name);
        let columns: Vec<String> = COLUMNS
            .iter()
            .map(|(name, of)| {
                format!("{} {}{}", quoted(name), of.sql(kind), if *name == "id" { " PRIMARY KEY" } else { "" })
            })
            .collect();
        // (`mark` is what an update writes : no filter asks for it.)
        let mark = format!("{} {}", quoted("mark"), Of::Whole.sql(kind));
        let columns = format!("{}, {mark}", columns.join(", "));
        site.run(&site.instance, &format!("CREATE TABLE {} ({columns})", quoted("things"))).await;
        let mut properties: Document = COLUMNS
            .iter()
            .map(|(name, of)| {
                let mut property = doc! { "__type": of.schema() };
                if *name == "id" {
                    property.insert("isPrimaryKey", true);
                }
                ((*name).to_owned(), Bson::from(property))
            })
            .collect();
        properties.insert("mark", doc! { "__type": "number" });
        let schema = doc! {
            "user": site.account, "active": true, "instanceName": "db", "databaseName": &site.database,
            "collectionName": site.table("things"), "properties": properties, "calculated": { "primaryKey": "id" },
        };
        site.store(collection::SCHEMAS, vec![schema]).await;

        let mut things = Self { site, how: How, rows: rows() };
        let body = Bson::from(things.rows.clone());
        let api = InstanceApi { kind: K::BulkInsert, schema: true };
        let saved = things.site.ask("", "things", api, (None, doc! {}, body)).await;
        assert!(saved.status < 300, "{kind} : the rows are saved : {} {}", saved.status, saved.message);
        things.are_read_as_written().await;
        Some(things)
    }

    /// The rows as they are read are the ones which were written.
    async fn are_read_as_written(&mut self) {
        let api = InstanceApi { kind: K::Query, schema: true };
        let read = self.site.ask("", "things", api, (None, doc! {}, bson!({ "find": {}, "sort": { "id": 1 } }))).await;
        let read = read.data.as_array().cloned().unwrap_or_default();
        self.site.check("every row is there", read.len() == self.rows.len(), &read.len().to_string());
        for (read, written) in read.iter().filter_map(Bson::as_document).zip(self.rows.clone()) {
            for (name, of) in COLUMNS {
                let wanted = self.how.held(&written[name]);
                let got = self.how.held(read.get(name).unwrap_or(&Bson::Null));
                let same = match (&got, &wanted, of) {
                    (None, None, _) => true,
                    (Some(got), Some(wanted), Of::When) => {
                        let got = am_value::moment::parse_iso(got);
                        got == wanted.as_datetime().map(|date| date.timestamp_millis())
                    }
                    (Some(got), Some(wanted), Of::Flag) => {
                        Some(am_value::js::value::is_truthy(got)) == wanted.as_bool()
                    }
                    (Some(got), Some(wanted), Of::Plain | Of::Words | Of::Long) => got == wanted,
                    (Some(got), Some(wanted), _) => {
                        am_value::js::number::string_to_number(&am_value::js::value::to_text(got))
                            == as_number(wanted).unwrap_or(f64::NAN)
                    }
                    _ => false,
                };
                self.site.check(name, same, &format!("{got:?}, written as {wanted:?}"));
            }
        }
    }

    /// The rows a filter says, by their ids.
    fn wanted(&self, find: &Document) -> Vec<i64> {
        wanted_of(self.how, &self.rows, find).0
    }

    /// The ids of the rows of an answer.
    fn ids(data: &Bson) -> Vec<i64> {
        let rows = data.as_array().into_iter().flatten().filter_map(Bson::as_document);
        let mut ids: Vec<i64> = rows.filter_map(|row| as_number(row.get("id")?).map(whole)).collect();
        ids.sort_unstable();
        ids
    }

    /// What is wrong with an answer to a filter.
    fn differs(&self, what: &str, find: &Document, said: &Said) -> Option<String> {
        let shown = am_value::json::to_string(&Bson::from(find.clone()));
        let kind = self.site.kind;
        if said.status >= 300 {
            return Some(format!("{kind} {what} : {shown} : refused {} {}", said.status, said.message));
        }
        let (ids, wanted) = (Self::ids(&said.data), self.wanted(find));
        if ids == wanted {
            return None;
        }
        let more: Vec<_> = ids.iter().filter(|id| !wanted.contains(id)).collect();
        let less: Vec<_> = wanted.iter().filter(|id| !ids.contains(id)).collect();
        Some(format!("{kind} {what} : {shown} : too many {more:?}, missing {less:?}"))
    }

    /// Asks the APIs which read for a filter : what is wrong with their answers.
    async fn asked(&self, find: &Document, number: usize) -> Vec<String> {
        let body = || (None, doc! {}, bson!({ "find": find.clone() }));
        let mut wrong = Vec::new();
        for schema in [true, false] {
            let api = InstanceApi { kind: K::Query, schema };
            let said = self.site.ask("", "things", api, body()).await;
            wrong.extend(self.differs(if schema { "schema" } else { "gen" }, find, &said));
        }
        // As JSON writes it, where a date is a text : a generated API has no schema which says what is a date.
        let written = am_value::json::to_string(&Bson::from(find.clone()));
        if written.contains("T22:13:") || number.is_multiple_of(9) {
            let find_as_text = am_value::json::parse(&written).expect("valid JSON");
            let api = InstanceApi { kind: K::Query, schema: false };
            let said = self.site.ask("", "things", api, (None, doc! {}, bson!({ "find": find_as_text }))).await;
            wrong.extend(self.differs("gen, written as JSON", find, &said));
        }
        if number.is_multiple_of(4) {
            let said = self.site.ask("", "things", InstanceApi { kind: K::Count, schema: true }, body()).await;
            let wanted = self.wanted(find).len();
            if said.status >= 300 || as_number(&said.data).map(whole) != i64::try_from(wanted).ok() {
                let shown = am_value::json::to_string(&Bson::from(find.clone()));
                let kind = self.site.kind;
                wrong.push(format!("{kind} : {shown} : counts {}, not {wanted} : {}", said.data, said.message));
            }
        }
        if number.is_multiple_of(5) {
            // In the query string, as text.
            let query = doc! { "find": am_value::json::to_string(&Bson::from(find.clone())) };
            let api = InstanceApi { kind: K::GetAll, schema: true };
            let said = self.site.ask("", "things", api, (None, query, Bson::Undefined)).await;
            wrong.extend(self.differs("get all", find, &said));
            let said = self.site.ask("", "things", InstanceApi { kind: K::QueryStream, schema: true }, body()).await;
            wrong.extend(self.differs("stream", find, &said));
        }
        wrong
    }

    /// Updates and removals by filters : the rows a filter says, and no others.
    async fn written(&mut self, finds: &[Document]) -> Vec<String> {
        let mut wrong = Vec::new();
        for (number, find) in finds.iter().enumerate() {
            let api = InstanceApi { kind: K::UpdateMany, schema: number.is_multiple_of(2) };
            let mark = i32::try_from(number).unwrap_or(0) + 1;
            let body = bson!({ "find": find.clone(), "updateData": { "mark": mark } });
            let said = self.site.ask("", "things", api, (None, doc! {}, body)).await;
            if said.status >= 300 {
                wrong.extend(self.differs("update", find, &said));
                continue;
            }
            let read = InstanceApi { kind: K::Query, schema: true };
            let read = self.site.ask("", "things", read, (None, doc! {}, bson!({ "find": { "mark": mark } }))).await;
            wrong.extend(self.differs("update", find, &read));
        }
        // A filter which says something : the others are refused for a removal.
        for (number, find) in
            finds.iter().filter(|find| !super::flat::is_for_every_row(&Bson::from((*find).clone()))).enumerate()
        {
            let api = InstanceApi { kind: K::QueryDelete, schema: number.is_multiple_of(2) };
            let said = self.site.ask("", "things", api, (None, doc! {}, bson!({ "find": find.clone() }))).await;
            let gone = self.wanted(find);
            let count = said.data.as_document().and_then(|data| data.get("deletedRowsCount")).and_then(as_number);
            if said.status >= 300 {
                wrong.extend(self.differs("remove", find, &said));
                continue;
            }
            if count.map(whole) != i64::try_from(gone.len()).ok() {
                let shown = am_value::json::to_string(&Bson::from(find.clone()));
                wrong.push(format!("{} : {shown} : removes {count:?}, not {}", self.site.kind, gone.len()));
            }
            self.rows.retain(|row| as_number(&row["id"]).is_none_or(|id| !gone.contains(&whole(id))));
            let read = InstanceApi { kind: K::Query, schema: true };
            let read = self.site.ask("", "things", read, (None, doc! {}, bson!({ "find": {} }))).await;
            wrong.extend(self.differs("after a removal", &doc! {}, &read));
        }
        wrong
    }

    /// A filter which says nothing removes nothing.
    async fn nothing_is_removed_by_nothing(&mut self) {
        for schema in [true, false] {
            for find in [
                bson!({}),
                bson!({ "$and": [] }),
                bson!({ "$nor": [] }),
                bson!({ "$and": [{}] }),
                bson!({ "$or": [{}] }),
                bson!({ "$or": [{}, { "id": 1 }] }),
                bson!({ "$comment": "clean up" }),
            ] {
                let api = InstanceApi { kind: K::QueryDelete, schema };
                let said = self.site.ask("", "things", api, (None, doc! {}, bson!({ "find": find.clone() }))).await;
                self.site.check(
                    &format!("remove by {find}"),
                    said.status >= 400 && said.message.contains("having query to remove data"),
                    &format!("{} {}", said.status, said.message),
                );
            }
            // Any of no conditions is never true.
            for kind in [K::QueryDelete, K::UpdateMany, K::Count] {
                let body = bson!({ "find": { "$or": [] }, "updateData": { "mark": 9999 } });
                let said = self.site.ask("", "things", InstanceApi { kind, schema }, (None, doc! {}, body)).await;
                let count = match &said.data {
                    Bson::Document(data) => {
                        data.get("deletedRowsCount").or_else(|| data.get("updatedRowsCount")).and_then(as_number)
                    }
                    number => as_number(number),
                };
                self.site.check(
                    &format!("{kind:?} of any of no conditions"),
                    said.status < 300 && count == Some(0.0),
                    &format!("{} {} {}", said.status, said.data, said.message),
                );
            }
        }
        let read = InstanceApi { kind: K::Query, schema: true };
        let read = self.site.ask("", "things", read, (None, doc! {}, bson!({ "find": {} }))).await;
        let wrong = self.differs("every row is still there", &doc! {}, &read);
        self.site.wrong.extend(wrong);
    }
}

/// Every operator alone, on every type of column which takes it, and the forms a condition can have.
fn every_operator() -> Vec<Document> {
    let date = || Bson::DateTime(bson::DateTime::from_millis(DATES[1]));
    let mut finds = Vec::new();
    let mut add = |find: Bson| finds.extend(find.as_document().cloned());
    // A query which can match nothing, beside one which says nothing.
    for list in ["$nor", "$or", "$and"] {
        let never = || bson!({ "part": { "$in": [] } });
        add(bson!({ list: [{ "$comment": "a note" }, never()] }));
        add(bson!({ list: [{ "$comment": "a note" }, never()], "whole": { "$gt": 5 } }));
        add(bson!({ list: [never(), { "$nor": [{}, never()] }] }));
        add(bson!({ list: [never(), { "whole": { "$gt": 5 } }] }));
    }
    // A pattern as `$regex` beside one as `$like` : both are asked.
    for operators in [bson!({ "$regex": "a%", "$like": "%a" }), bson!({ "$like": "%b%", "$regex": "%a%" })] {
        add(bson!({ "plain": operators.clone() }));
        add(bson!({ "$nor": [{ "plain": operators.clone() }] }));
        add(bson!({ "words": { "$not": operators } }));
    }
    for (column, value, other) in [
        ("whole", bson!(5), bson!(12)),
        ("whole", bson!(5.5), bson!(3e9)),
        ("big", bson!(35), bson!(4_294_967_296_i64)),
        ("part", bson!(2.5), bson!(99.999)),
        ("wide", bson!(0.5), bson!(1e10)),
        ("plain", bson!("alpha"), bson!("beta")),
        ("words", bson!("~~plain"), bson!("__:1=1")),
        ("happened", date(), Bson::DateTime(bson::DateTime::from_millis(DATES[3]))),
        ("flag", bson!(true), bson!(false)),
    ] {
        add(bson!({ column: value.clone() }));
        for operator in ["$eq", "$ne"] {
            add(bson!({ column: { operator: value.clone() } }));
            add(bson!({ column: { operator: null } }));
        }
        for operator in ["$in", "$nin"] {
            for list in [vec![], vec![value.clone()], vec![value.clone(), other.clone(), Bson::Null], vec![Bson::Null]]
            {
                add(bson!({ column: { operator: list.clone() } }));
                add(bson!({ column: { "$not": { operator: list } } }));
            }
        }
        add(bson!({ column: null }));
        for flag in [true, false] {
            add(bson!({ column: { "$exists": flag } }));
            add(bson!({ column: { "$isNull": flag } }));
        }
        if column == "flag" {
            continue;
        }
        for operator in ["$gt", "$gte", "$lt", "$lte"] {
            // (Texts with signs in them stand in another order in every collation.)
            if column != "words" {
                add(bson!({ column: { operator: value.clone() } }));
                add(bson!({ column: { "$not": { operator: value.clone(), "$ne": other.clone() } } }));
                add(bson!({ "$expr": { operator: [format!("${column}"), value.clone()] } }));
            }
        }
        if column != "words" {
            add(bson!({ column: { "$between": { "$min": value.clone(), "$max": other.clone() } } }));
            add(bson!({ column: { "$not": { "$between": { "$min": value, "$max": other } } } }));
        }
    }
    for column in ["words", "long_words"] {
        for pattern in PATTERNS {
            add(bson!({ column: { "$like": pattern } }));
            add(bson!({ column: { "$not": { "$like": pattern } } }));
        }
        for expression in REGEXES {
            for options in ["", "i", "s", "m", "x"] {
                add(bson!({ column: { "$regex": expression, "$options": options } }));
            }
            add(bson!({ column: { "$regex": expression } }));
            add(bson!({ column: { "$not": { "$regex": expression } } }));
        }
        for part in ["%", "_", "\\", "[", "a", "~~", "'"] {
            for operator in ["$contains", "$startsWith", "$endsWith"] {
                add(bson!({ column: { operator: part } }));
                add(bson!({ column: { "$not": { operator: part } } }));
            }
        }
    }
    for column in ["whole", "big", "part", "wide"] {
        for pair in [[2, 0], [3, 1], [7, -1], [1, 0]] {
            add(bson!({ column: { "$mod": [pair[0], pair[1]] } }));
        }
    }
    for column in ["whole", "big"] {
        for operator in ["$bitsAllSet", "$bitsAnySet", "$bitsAllClear", "$bitsAnyClear"] {
            for mask in [bson!(0), bson!(34), bson!([]), bson!([1, 5]), bson!([40]), bson!(1_099_511_627_776_i64)] {
                add(bson!({ column: { operator: mask } }));
            }
        }
    }
    for expression in [
        bson!({ "$eq": ["$whole", null] }),
        bson!({ "$ne": [null, "$whole"] }),
        bson!({ "$gt": [{ "$divide": ["$whole", 2] }, 3] }),
        bson!({ "$eq": [{ "$divide": ["$whole", 2] }, 3.5] }),
        bson!({ "$gte": [{ "$divide": ["$whole", "$wide"] }, 1] }),
        bson!({ "$eq": [{ "$mod": ["$wide", "$whole"] }, 0.5] }),
        bson!({ "$eq": [{ "$mod": ["$part", 1] }, 0.5] }),
        // (No rest of a negative number, among others : -2.5.)
        bson!({ "$eq": [{ "$mod": ["$part", 2.5] }, 0] }),
        bson!({ "$gte": [{ "$mod": ["$part", -1.25] }, 0] }),
        bson!({ "$gt": [{ "$multiply": ["$whole", 1.18] }, "$id"] }),
        bson!({ "$gt": [{ "$multiply": ["$big", "$big", "$whole"] }, 1e20] }),
        bson!({ "$lt": [{ "$subtract": ["$whole", "$id"] }, { "$add": ["$part", "$wide", 1.5] }] }),
        bson!({ "$eq": [{ "$abs": "$whole" }, 7] }),
        bson!({ "$gt": [{ "$abs": -5 }, "$whole"] }),
        bson!({ "$gt": [10, 9] }),
        bson!({ "$lt": [10, 9] }),
        bson!({ "$eq": ["$plain", "$words"] }),
        bson!({ "$ne": ["$words", { "$literal": "$5" }] }),
        bson!({ "$or": [{ "$lt": ["$whole", 1] }, { "$and": [{ "$gt": ["$whole", 6] }, { "$not": [{ "$eq": ["$flag", true] }] }] }] }),
    ] {
        add(bson!({ "$expr": expression.clone() }));
        add(bson!({ "$nor": [{ "$expr": expression }] }));
    }
    finds
}

/// Lists of more values than some servers take one by one : of whole numbers, of others, and of texts.
fn long_lists() -> Vec<Document> {
    let numbers = |count: i32| -> Vec<Bson> { (3..3 + count).map(Bson::Int32).collect() };
    let texts = |count: i32| -> Vec<Bson> {
        // (The words with everything a statement or a list could take for more than itself.)
        let more = (0..count).map(|at| Bson::String(format!("no word {at}")));
        WORDS.iter().skip(5).map(|word| Bson::from(*word)).chain(more).collect()
    };
    let with = |mut list: Vec<Bson>, more: &[Bson]| {
        list.extend_from_slice(more);
        Bson::Array(list)
    };
    // One list each server takes value by value, and one none of those with an end does.
    let mut finds = Vec::new();
    for count in [900, 10_500] {
        finds.extend([
            doc! { "id": { "$in": numbers(count) } },
            doc! { "id": { "$nin": numbers(count) } },
            doc! { "whole": { "$in": with(numbers(count), &[Bson::Null]) } },
            doc! { "whole": { "$nin": with(numbers(count), &[Bson::Null]) } },
            doc! { "whole": { "$not": { "$in": numbers(count) } } },
            // A number no column of whole numbers holds is among them.
            doc! { "whole": { "$in": with(numbers(count), &[5.5.into(), (-7).into()]) } },
            doc! { "part": { "$nin": with(numbers(count), &[2.5.into(), 99.999.into()]) } },
            doc! { "wide": { "$in": with(numbers(count), &[0.5.into(), 1e10.into()]) } },
            doc! { "words": { "$in": texts(count) } },
            doc! { "words": { "$nin": texts(count) } },
            doc! { "words": { "$not": { "$in": with(texts(count), &["".into(), Bson::Null]) } } },
        ]);
    }
    let (many, words) = (numbers(10_500), texts(10_500));
    finds.push(doc! { "$or": [{ "id": { "$in": many.clone() }, "flag": true }, { "words": { "$in": words } }], "big": { "$nin": many } });
    // More than PostgreSQL can count.
    finds.push(doc! { "id": { "$in": numbers(70_000) } });
    finds
}

fn number_of(variable: &str, or: u64) -> u64 {
    std::env::var(variable).ok().and_then(|value| value.parse().ok()).unwrap_or(or)
}

/// Filters made by chance, on one kind of database.
async fn by_chance(name: &str, kind: &'static str, variable: &str) {
    let Some(mut things) = Things::open(name, kind, variable).await else {
        eprintln!("not tested : {kind} ({variable} is not set)");
        return;
    };
    let (count, seed) = (number_of("AM_TEST_FINDS", 400), number_of("AM_TEST_FINDS_SEED", 1));
    let made = (0..count).map(|number| {
        let mut chance = Chance::new(seed.wrapping_mul(1_000_003).wrapping_add(number));
        Maker { chance: &mut chance }.find(2)
    });
    let is_certain = |find: &Document| wanted_of(things.how, &things.rows, find).1;
    let made: Vec<Document> = made.filter(is_certain).collect();
    let left = u64::try_from(made.len()).unwrap_or(0);
    assert!(left * 20 >= count * 19, "{kind} : hardly any filter is in doubt : {left} of {count} are not");
    let mut finds = every_operator();
    finds.extend(long_lists());
    let in_doubt: Vec<&Document> = finds.iter().filter(|find| !is_certain(find)).collect();
    assert!(in_doubt.is_empty(), "no filter which is always asked is in doubt : {in_doubt:?}");
    finds.extend(made);
    if let Ok(only) = std::env::var("AM_TEST_FINDS_ONLY") {
        let Ok(Bson::Array(only)) = am_value::json::parse(&only) else { panic!("a list of filters") };
        // Each in every way it can be asked (`asked` goes by the number).
        finds = only.iter().filter_map(Bson::as_document).flat_map(|find| vec![find.clone(); 12]).collect();
    }
    let mut answers = futures_util::stream::iter(finds.iter().enumerate())
        .map(|(number, find)| things.asked(find, number))
        .buffer_unordered(6);
    let mut wrong: Vec<String> = Vec::new();
    while let Some(found) = answers.next().await {
        wrong.extend(found);
    }
    drop(answers);
    things.nothing_is_removed_by_nothing().await;
    // (The last ones : filters of several conditions. And a list which is one value.)
    let mut last = finds.split_off(finds.len().saturating_sub(50));
    last.extend(long_lists().pop());
    wrong.extend(things.written(&last).await);
    finds.append(&mut last);
    // The shortest filters say best what is wrong.
    wrong.sort_by_key(String::len);
    let all = wrong.len();
    wrong.truncate(usize::try_from(number_of("AM_TEST_FINDS_SHOWN", 12)).unwrap_or(12));
    wrong.splice(0..0, std::mem::take(&mut things.site.wrong));
    things.site.close().await;
    assert!(
        wrong.is_empty(),
        "{kind} : {all} answers to {} filters, the shortest ones :\n{}",
        finds.len(),
        wrong.join("\n")
    );
}

macro_rules! on_each {
    ($($test:ident($kind:literal, $variable:literal);)*) => {
        $(
            #[tokio::test(flavor = "multi_thread")]
            async fn $test() {
                by_chance(concat!("find_", stringify!($test)), $kind, $variable).await;
            }
        )*
    };
}

on_each! {
    mysql("MYSQL_DB", "AM_TEST_MYSQL");
    percona("MYSQL_DB", "AM_TEST_PERCONA");
    tidb("MYSQL_DB", "AM_TEST_TIDB");
    mariadb("MARIA_DB", "AM_TEST_MARIADB");
    postgresql("POSTGRE_SQL_DB", "AM_TEST_POSTGRESQL");
}
