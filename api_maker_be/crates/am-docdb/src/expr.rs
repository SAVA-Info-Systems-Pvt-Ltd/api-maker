//! The expressions of the aggregation framework (`$add`, `$cond`, `$dateToString`, `"$field"`…), as `$expr`,
//! `$project`, `$addFields`, `$group` and the other stages evaluate them.
//!
//! An expression is parsed once ([`parse`]) and evaluated against a document ([`Expression::evaluate`]). A value
//! which is missing is `None` (a field which is not there, `$$REMOVE`) : `$project` leaves such a field out, `$eq`
//! puts it below `null`. Errors are MongoDB's, with its codes ; an operator this crate does not run is
//! [`Error::Unsupported`].

use std::cmp::Ordering;

use bson::oid::ObjectId;
use bson::{Bson, Document};
use chrono::{Datelike, TimeZone, Timelike};

use crate::number::{self, Number, Overflow};
use crate::order::{compare, compare_maybe, equal, truthy, type_name};
use crate::path::get_expression_path;
use crate::regex::Regex;
use crate::{Error, Result};

/// The variables an expression sees : `$$NOW`, and those of `$let`, `$map`, `$filter`, `$reduce` and of the `let`
/// of a `$lookup`.
#[derive(Debug, Clone)]
pub struct Variables {
    /// `$$NOW`.
    pub now: bson::DateTime,
    values: Vec<(String, Option<Bson>)>,
}

impl Default for Variables {
    fn default() -> Self {
        Self { now: bson::DateTime::now(), values: Vec::new() }
    }
}

impl Variables {
    /// Variables with a time for `$$NOW`.
    #[must_use]
    pub fn at(now: bson::DateTime) -> Self {
        Self { now, values: Vec::new() }
    }

    /// These variables, with one more.
    #[must_use]
    pub fn with(&self, name: &str, value: Option<Bson>) -> Self {
        let mut values = self.values.clone();
        values.push((name.to_owned(), value));
        Self { now: self.now, values }
    }

    fn get(&self, name: &str) -> Option<&Option<Bson>> {
        self.values.iter().rev().find(|(known, _)| known == name).map(|(_, value)| value)
    }
}

/// A parsed expression. The fields of the variants are the arguments of their operators, by their names.
#[derive(Debug, Clone)]
#[allow(missing_docs)]
pub enum Expression {
    /// A value as it is (`$literal`, numbers, texts which are no paths…).
    Constant(Bson),
    /// A path : `"$a.b"`, `"$$ROOT.a"`, `"$$name.a"`.
    Path {
        /// Where the path starts.
        base: Base,
        /// Its parts after the start.
        parts: Vec<String>,
    },
    /// A document whose fields are expressions.
    Object(Vec<(String, Expression)>),
    /// A list whose elements are expressions.
    Array(Vec<Expression>),
    /// An operator and its arguments.
    Call(Op, Vec<Expression>),
    /// `$cond`.
    Cond(Box<Expression>, Box<Expression>, Box<Expression>),
    /// `$switch`.
    Switch(Vec<(Expression, Expression)>, Option<Box<Expression>>),
    /// `$let`.
    Let(Vec<(String, Expression)>, Box<Expression>),
    /// `$map`.
    Map { input: Box<Expression>, name: String, body: Box<Expression> },
    /// `$filter`.
    Filter { input: Box<Expression>, name: String, cond: Box<Expression>, limit: Option<Box<Expression>> },
    /// `$reduce`.
    Reduce { input: Box<Expression>, initial: Box<Expression>, body: Box<Expression> },
    /// `$dateToString`.
    DateToString {
        /// The date.
        date: Box<Expression>,
        /// The format ; MongoDB's by default.
        format: Option<Box<Expression>>,
        /// The time zone ; UTC by default.
        timezone: Option<Box<Expression>>,
        /// What a missing or null date gives.
        on_null: Option<Box<Expression>>,
    },
    /// `$year`, `$hour`, `$dayOfWeek`… of a date.
    DatePart(DatePart, Box<Expression>, Option<Box<Expression>>),
    /// `$convert` and its short forms.
    Convert {
        input: Box<Expression>,
        to: Box<Expression>,
        on_error: Option<Box<Expression>>,
        on_null: Option<Box<Expression>>,
    },
    /// `$regexMatch`, `$regexFind`, `$regexFindAll`.
    Regex { kind: RegexKind, input: Box<Expression>, regex: Box<Expression>, options: Option<Box<Expression>> },
    /// `$replaceOne`, `$replaceAll`.
    Replace { all: bool, input: Box<Expression>, find: Box<Expression>, replacement: Box<Expression> },
    /// `$trim`, `$ltrim`, `$rtrim`.
    Trim { start: bool, end: bool, input: Box<Expression>, chars: Option<Box<Expression>> },
    /// `$getField`.
    GetField { field: Box<Expression>, input: Option<Box<Expression>> },
    /// `$dateAdd`, `$dateSubtract`.
    DateAdd {
        subtract: bool,
        start: Box<Expression>,
        unit: Box<Expression>,
        amount: Box<Expression>,
        timezone: Option<Box<Expression>>,
    },
    /// `$sortArray`.
    SortArray { input: Box<Expression>, sort_by: Bson },
}

/// Where a path starts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Base {
    /// `$$CURRENT` (what `"$a"` reads).
    Current,
    /// `$$ROOT`.
    Root,
    /// `$$NOW`.
    Now,
    /// `$$REMOVE` : a missing value.
    Remove,
    /// A variable of `$let`, `$map`…
    Variable(String),
}

/// What a `$regex…` expression gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegexKind {
    /// `$regexMatch` : true or false.
    Match,
    /// `$regexFind` : the first match.
    Find,
    /// `$regexFindAll` : every match.
    FindAll,
}

/// The part of a date an expression gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DatePart {
    /// `$year`.
    Year,
    /// `$month`.
    Month,
    /// `$dayOfMonth`.
    DayOfMonth,
    /// `$dayOfWeek` (1 = Sunday).
    DayOfWeek,
    /// `$dayOfYear`.
    DayOfYear,
    /// `$hour`.
    Hour,
    /// `$minute`.
    Minute,
    /// `$second`.
    Second,
    /// `$millisecond`.
    Millisecond,
    /// `$week` (0 to 53, weeks start on Sunday).
    Week,
    /// `$isoWeek`.
    IsoWeek,
    /// `$isoWeekYear`.
    IsoWeekYear,
    /// `$isoDayOfWeek` (1 = Monday).
    IsoDayOfWeek,
}

/// The operators which take a list of arguments.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(missing_docs)]
pub enum Op {
    Add,
    Subtract,
    Multiply,
    Divide,
    Mod,
    Abs,
    Ceil,
    Floor,
    Round,
    Trunc,
    Sqrt,
    Pow,
    Exp,
    Ln,
    Log,
    Log10,
    Eq,
    Ne,
    Gt,
    Gte,
    Lt,
    Lte,
    Cmp,
    And,
    Or,
    Not,
    IfNull,
    Type,
    IsNumber,
    IsArray,
    Concat,
    SubstrBytes,
    SubstrCP,
    ToLower,
    ToUpper,
    StrLenBytes,
    StrLenCP,
    Split,
    IndexOfBytes,
    IndexOfCP,
    Strcasecmp,
    Size,
    ArrayElemAt,
    First,
    Last,
    ConcatArrays,
    In,
    IndexOfArray,
    ReverseArray,
    Slice,
    Range,
    ArrayToObject,
    ObjectToArray,
    MergeObjects,
    Sum,
    Avg,
    Min,
    Max,
    StdDevPop,
    StdDevSamp,
    SetUnion,
    SetIntersection,
    SetDifference,
    SetEquals,
    SetIsSubset,
    AnyElementTrue,
    AllElementsTrue,
    ToHashedIndexKey,
}

// ───────────────────────────────────────────── parsing ─────────────────────────────────────────────

/// Parses an expression, then optimizes it as MongoDB does : what is constant is evaluated once, now. A constant
/// part which fails fails the parse, as MongoDB fails a pipeline it optimizes (`Failed to optimize pipeline`), even
/// when no document would reach it.
///
/// # Errors
///
/// What MongoDB refuses in it ; an operator this crate does not run ; a constant part which fails.
pub fn parse(value: &Bson) -> Result<Expression> {
    let parsed = parse_at(value, 0)?;
    if OPTIMIZE.with(std::cell::Cell::get) { parsed.optimize() } else { Ok(parsed) }
}

thread_local! {
    /// Whether [`parse`] optimizes : not for the pipelines of updates, which MongoDB runs as they are written.
    static OPTIMIZE: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
}

/// Runs `work` with expressions parsed as they are written (no constant evaluated while parsing) : the pipeline of
/// an update.
pub fn as_written<T>(work: impl FnOnce() -> T) -> T {
    let before = OPTIMIZE.with(|optimize| optimize.replace(false));
    let result = work();
    OPTIMIZE.with(|optimize| optimize.set(before));
    result
}

const MOST_DEPTH: usize = 150;

fn parse_at(value: &Bson, depth: usize) -> Result<Expression> {
    if depth > MOST_DEPTH {
        return Err(Error::bad_value("the expression is nested too deep"));
    }
    match value {
        Bson::String(text) if text.starts_with('$') => parse_path(text),
        Bson::Document(document) => parse_document(document, depth),
        Bson::Array(items) => {
            Ok(Expression::Array(items.iter().map(|item| parse_at(item, depth + 1)).collect::<Result<_>>()?))
        }
        other => Ok(Expression::Constant(other.clone())),
    }
}

/// A path (`$a.b`) or a variable (`$$name.a`).
fn parse_path(text: &str) -> Result<Expression> {
    if let Some(variable) = text.strip_prefix("$$") {
        let mut parts = variable.split('.');
        let name = parts.next().unwrap_or_default();
        let rest: Vec<String> = parts.map(str::to_owned).collect();
        if rest.iter().any(String::is_empty) {
            return Err(Error::location(15998, "FieldPath field names may not be empty strings."));
        }
        let base = match name {
            "CURRENT" => Base::Current,
            "ROOT" => Base::Root,
            "NOW" => Base::Now,
            "REMOVE" => Base::Remove,
            "CLUSTER_TIME" | "SEARCH_META" | "USER_ROLES" | "SEARCH_SCORE" => {
                return Err(Error::unsupported("variable", format!("$${name}")));
            }
            "" => return Err(Error::location(16869, "empty variable names are not allowed")),
            other => {
                let valid_first = other.chars().next().is_some_and(|first| first.is_lowercase() || !first.is_ascii());
                if !valid_first {
                    return Err(Error::failed_to_parse(format!("Use of undefined variable: {other}")));
                }
                Base::Variable(other.to_owned())
            }
        };
        return Ok(Expression::Path { base, parts: rest });
    }
    let path = &text[1..];
    if path.is_empty() {
        return Err(Error::location(16872, "'$' by itself is not a valid FieldPath"));
    }
    let parts: Vec<String> = path.split('.').map(str::to_owned).collect();
    if parts.iter().any(String::is_empty) {
        return Err(Error::location(15998, "FieldPath field names may not be empty strings."));
    }
    if parts.iter().any(|part| part.starts_with('$')) {
        return Err(Error::location(16410, "FieldPath field names may not start with '$'."));
    }
    Ok(Expression::Path { base: Base::Current, parts })
}

fn parse_document(document: &Document, depth: usize) -> Result<Expression> {
    let operator = document.keys().next().filter(|first| first.starts_with('$'));
    let Some(operator) = operator else {
        // A document of expressions.
        let mut fields = Vec::with_capacity(document.len());
        for (name, value) in document {
            if name.starts_with('$') {
                return Err(Error::location(16404, format!("a field name may not start with '$' : {name}")));
            }
            if name.contains('.') {
                return Err(Error::location(16412, "FieldPath field names may not contain '.'."));
            }
            fields.push((name.clone(), parse_at(value, depth + 1)?));
        }
        return Ok(Expression::Object(fields));
    };
    if document.len() != 1 {
        return Err(Error::location(
            15983,
            format!(
                "an expression specification must contain exactly one field, the name of the expression. Found {} fields in {document}",
                document.len()
            ),
        ));
    }
    let argument = document.get(operator).unwrap_or(&Bson::Null);
    parse_operator(operator, argument, depth)
}

/// The arguments of an operator : a list, or one argument alone.
fn arguments(argument: &Bson, depth: usize) -> Result<Vec<Expression>> {
    match argument {
        Bson::Array(items) => items.iter().map(|item| parse_at(item, depth + 1)).collect(),
        other => Ok(vec![parse_at(other, depth + 1)?]),
    }
}

fn exactly(name: &str, args: Vec<Expression>, count: usize) -> Result<Vec<Expression>> {
    if args.len() != count {
        return Err(Error::location(
            16020,
            format!("Expression {name} takes exactly {count} arguments. {} were passed in.", args.len()),
        ));
    }
    Ok(args)
}

fn between(name: &str, args: Vec<Expression>, least: usize, most: usize) -> Result<Vec<Expression>> {
    if args.len() < least || args.len() > most {
        return Err(Error::location(
            28667,
            format!(
                "Expression {name} takes at least {least} arguments, and at most {most}, but {} were passed in.",
                args.len()
            ),
        ));
    }
    Ok(args)
}

/// The named arguments of an operator written as a document (`{ input: …, as: …, in: … }`).
fn named<'a>(name: &str, argument: &'a Bson, allowed: &[&str], required: &[&str]) -> Result<&'a Document> {
    let Bson::Document(document) = argument else {
        return Err(Error::failed_to_parse(format!("{name} only supports an object as its argument")));
    };
    for key in document.keys() {
        if !allowed.contains(&key.as_str()) {
            return Err(Error::failed_to_parse(format!("{name} found an unknown argument: {key}")));
        }
    }
    for key in required {
        if !document.contains_key(*key) {
            return Err(Error::failed_to_parse(format!("Missing '{key}' parameter to {name}")));
        }
    }
    Ok(document)
}

fn optional(document: &Document, key: &str, depth: usize) -> Result<Option<Box<Expression>>> {
    document.get(key).map(|value| parse_at(value, depth + 1).map(Box::new)).transpose()
}

fn required(document: &Document, key: &str, depth: usize) -> Result<Box<Expression>> {
    Ok(Box::new(parse_at(document.get(key).unwrap_or(&Bson::Null), depth + 1)?))
}

/// A variable name of `$let`, `$map`, `$filter` (`as`).
fn variable_name(name: &str) -> Result<String> {
    let valid = name.chars().next().is_some_and(|first| first.is_lowercase() || !first.is_ascii())
        && name.chars().all(|character| character.is_alphanumeric() || character == '_' || !character.is_ascii());
    if !valid {
        return Err(Error::failed_to_parse(format!(
            "'{name}' starts with an invalid character for a user variable name"
        )));
    }
    Ok(name.to_owned())
}

#[allow(clippy::too_many_lines)]
fn parse_operator(operator: &str, argument: &Bson, depth: usize) -> Result<Expression> {
    let simple = |op: Op| -> Result<Expression> { Ok(Expression::Call(op, arguments(argument, depth)?)) };
    let fixed = |op: Op, count: usize| -> Result<Expression> {
        Ok(Expression::Call(op, exactly(operator, arguments(argument, depth)?, count)?))
    };
    match operator {
        "$literal" => Ok(Expression::Constant(argument.clone())),
        "$add" => simple(Op::Add),
        "$multiply" => simple(Op::Multiply),
        "$subtract" => fixed(Op::Subtract, 2),
        "$divide" => fixed(Op::Divide, 2),
        "$mod" => fixed(Op::Mod, 2),
        "$abs" => fixed(Op::Abs, 1),
        "$ceil" => fixed(Op::Ceil, 1),
        "$floor" => fixed(Op::Floor, 1),
        "$sqrt" => fixed(Op::Sqrt, 1),
        "$exp" => fixed(Op::Exp, 1),
        "$ln" => fixed(Op::Ln, 1),
        "$log10" => fixed(Op::Log10, 1),
        "$log" => fixed(Op::Log, 2),
        "$pow" => fixed(Op::Pow, 2),
        "$round" => Ok(Expression::Call(Op::Round, between(operator, arguments(argument, depth)?, 1, 2)?)),
        "$trunc" => Ok(Expression::Call(Op::Trunc, between(operator, arguments(argument, depth)?, 1, 2)?)),
        "$eq" => fixed(Op::Eq, 2),
        "$ne" => fixed(Op::Ne, 2),
        "$gt" => fixed(Op::Gt, 2),
        "$gte" => fixed(Op::Gte, 2),
        "$lt" => fixed(Op::Lt, 2),
        "$lte" => fixed(Op::Lte, 2),
        "$cmp" => fixed(Op::Cmp, 2),
        "$and" => simple(Op::And),
        "$or" => simple(Op::Or),
        "$not" => fixed(Op::Not, 1),
        "$ifNull" => {
            let args = arguments(argument, depth)?;
            if args.len() < 2 {
                return Err(Error::location(1257300, "$ifNull needs at least two arguments, had: 1"));
            }
            Ok(Expression::Call(Op::IfNull, args))
        }
        "$type" => fixed(Op::Type, 1),
        "$isNumber" => fixed(Op::IsNumber, 1),
        "$isArray" => fixed(Op::IsArray, 1),
        "$concat" => simple(Op::Concat),
        "$substr" | "$substrBytes" => fixed(Op::SubstrBytes, 3),
        "$substrCP" => fixed(Op::SubstrCP, 3),
        "$toLower" => fixed(Op::ToLower, 1),
        "$toUpper" => fixed(Op::ToUpper, 1),
        "$strLenBytes" => fixed(Op::StrLenBytes, 1),
        "$strLenCP" => fixed(Op::StrLenCP, 1),
        "$split" => fixed(Op::Split, 2),
        "$indexOfBytes" => {
            Ok(Expression::Call(Op::IndexOfBytes, between(operator, arguments(argument, depth)?, 2, 4)?))
        }
        "$indexOfCP" => Ok(Expression::Call(Op::IndexOfCP, between(operator, arguments(argument, depth)?, 2, 4)?)),
        "$strcasecmp" => fixed(Op::Strcasecmp, 2),
        "$size" => fixed(Op::Size, 1),
        "$arrayElemAt" => fixed(Op::ArrayElemAt, 2),
        "$first" => fixed(Op::First, 1),
        "$last" => fixed(Op::Last, 1),
        "$concatArrays" => simple(Op::ConcatArrays),
        "$in" => fixed(Op::In, 2),
        "$indexOfArray" => {
            Ok(Expression::Call(Op::IndexOfArray, between(operator, arguments(argument, depth)?, 2, 4)?))
        }
        "$reverseArray" => fixed(Op::ReverseArray, 1),
        "$slice" => Ok(Expression::Call(Op::Slice, between(operator, arguments(argument, depth)?, 2, 3)?)),
        "$range" => Ok(Expression::Call(Op::Range, between(operator, arguments(argument, depth)?, 2, 3)?)),
        "$arrayToObject" => fixed(Op::ArrayToObject, 1),
        "$objectToArray" => fixed(Op::ObjectToArray, 1),
        "$mergeObjects" => simple(Op::MergeObjects),
        "$sum" => simple(Op::Sum),
        "$avg" => simple(Op::Avg),
        "$min" => simple(Op::Min),
        "$max" => simple(Op::Max),
        "$stdDevPop" => simple(Op::StdDevPop),
        "$stdDevSamp" => simple(Op::StdDevSamp),
        "$setUnion" => simple(Op::SetUnion),
        "$setIntersection" => simple(Op::SetIntersection),
        "$setDifference" => fixed(Op::SetDifference, 2),
        "$setEquals" => simple(Op::SetEquals),
        "$setIsSubset" => fixed(Op::SetIsSubset, 2),
        "$anyElementTrue" => fixed(Op::AnyElementTrue, 1),
        "$allElementsTrue" => fixed(Op::AllElementsTrue, 1),
        "$toHashedIndexKey" => fixed(Op::ToHashedIndexKey, 1),
        "$cond" => match argument {
            Bson::Document(_) => {
                let document = named(operator, argument, &["if", "then", "else"], &[])?;
                for key in ["if", "then", "else"] {
                    if !document.contains_key(key) {
                        return Err(Error::location(17080, format!("Missing '{key}' parameter to $cond")));
                    }
                }
                Ok(Expression::Cond(
                    required(document, "if", depth)?,
                    required(document, "then", depth)?,
                    required(document, "else", depth)?,
                ))
            }
            _ => {
                let mut args = exactly(operator, arguments(argument, depth)?, 3)?.into_iter();
                let (Some(test), Some(then), Some(otherwise)) = (args.next(), args.next(), args.next()) else {
                    return Err(Error::location(16020, "Expression $cond takes exactly 3 arguments."));
                };
                Ok(Expression::Cond(Box::new(test), Box::new(then), Box::new(otherwise)))
            }
        },
        "$switch" => {
            let document = named(operator, argument, &["branches", "default"], &[])?;
            let Some(Bson::Array(branches)) = document.get("branches") else {
                return Err(Error::location(40061, "$switch expected an array for 'branches'"));
            };
            let mut parsed = Vec::with_capacity(branches.len());
            for branch in branches {
                let Bson::Document(branch) = branch else {
                    return Err(Error::location(40062, "$switch expected each branch to be an object"));
                };
                let (Some(case), Some(then)) = (branch.get("case"), branch.get("then")) else {
                    return Err(Error::location(40064, "$switch requires each branch have a 'case' expression"));
                };
                parsed.push((parse_at(case, depth + 1)?, parse_at(then, depth + 1)?));
            }
            if parsed.is_empty() {
                return Err(Error::location(40068, "$switch requires at least one branch."));
            }
            Ok(Expression::Switch(parsed, optional(document, "default", depth)?))
        }
        "$let" => {
            let document = named(operator, argument, &["vars", "in"], &["vars", "in"])?;
            let Some(Bson::Document(vars)) = document.get("vars") else {
                return Err(Error::location(16876, "invalid parameter: expected an object (vars)"));
            };
            let mut parsed = Vec::with_capacity(vars.len());
            for (name, value) in vars {
                parsed.push((variable_name(name)?, parse_at(value, depth + 1)?));
            }
            Ok(Expression::Let(parsed, required(document, "in", depth)?))
        }
        "$map" => {
            let document = named(operator, argument, &["input", "as", "in"], &["input", "in"])?;
            let name = match document.get("as") {
                Some(Bson::String(name)) => variable_name(name)?,
                None => "this".to_owned(),
                Some(_) => return Err(Error::failed_to_parse("$map 'as' must be a string")),
            };
            Ok(Expression::Map {
                input: required(document, "input", depth)?,
                name,
                body: required(document, "in", depth)?,
            })
        }
        "$filter" => {
            let document = named(operator, argument, &["input", "as", "cond", "limit"], &["input", "cond"])?;
            let name = match document.get("as") {
                Some(Bson::String(name)) => variable_name(name)?,
                None => "this".to_owned(),
                Some(_) => return Err(Error::failed_to_parse("$filter 'as' must be a string")),
            };
            Ok(Expression::Filter {
                input: required(document, "input", depth)?,
                name,
                cond: required(document, "cond", depth)?,
                limit: optional(document, "limit", depth)?,
            })
        }
        "$reduce" => {
            let document =
                named(operator, argument, &["input", "initialValue", "in"], &["input", "initialValue", "in"])?;
            Ok(Expression::Reduce {
                input: required(document, "input", depth)?,
                initial: required(document, "initialValue", depth)?,
                body: required(document, "in", depth)?,
            })
        }
        "$dateToString" => {
            let document = named(operator, argument, &["date", "format", "timezone", "onNull"], &["date"])?;
            Ok(Expression::DateToString {
                date: required(document, "date", depth)?,
                format: optional(document, "format", depth)?,
                timezone: optional(document, "timezone", depth)?,
                on_null: optional(document, "onNull", depth)?,
            })
        }
        "$year" | "$month" | "$dayOfMonth" | "$dayOfWeek" | "$dayOfYear" | "$hour" | "$minute" | "$second"
        | "$millisecond" | "$week" | "$isoWeek" | "$isoWeekYear" | "$isoDayOfWeek" => {
            let part = match operator {
                "$year" => DatePart::Year,
                "$month" => DatePart::Month,
                "$dayOfMonth" => DatePart::DayOfMonth,
                "$dayOfWeek" => DatePart::DayOfWeek,
                "$dayOfYear" => DatePart::DayOfYear,
                "$hour" => DatePart::Hour,
                "$minute" => DatePart::Minute,
                "$second" => DatePart::Second,
                "$millisecond" => DatePart::Millisecond,
                "$week" => DatePart::Week,
                "$isoWeek" => DatePart::IsoWeek,
                "$isoWeekYear" => DatePart::IsoWeekYear,
                _ => DatePart::IsoDayOfWeek,
            };
            match argument {
                Bson::Document(document)
                    if document.contains_key("date") && !document.keys().any(|key| key.starts_with('$')) =>
                {
                    let document = named(operator, argument, &["date", "timezone"], &["date"])?;
                    Ok(Expression::DatePart(
                        part,
                        required(document, "date", depth)?,
                        optional(document, "timezone", depth)?,
                    ))
                }
                Bson::Array(items) => {
                    let mut args = exactly(
                        operator,
                        items.iter().map(|item| parse_at(item, depth + 1)).collect::<Result<_>>()?,
                        1,
                    )?;
                    Ok(Expression::DatePart(part, Box::new(args.remove(0)), None))
                }
                other => Ok(Expression::DatePart(part, Box::new(parse_at(other, depth + 1)?), None)),
            }
        }
        "$convert" => {
            let document =
                named(operator, argument, &["input", "to", "onError", "onNull", "format", "base"], &["input", "to"])?;
            if document.contains_key("format") || document.contains_key("base") {
                return Err(Error::unsupported("expression", "$convert with format or base"));
            }
            Ok(Expression::Convert {
                input: required(document, "input", depth)?,
                to: required(document, "to", depth)?,
                on_error: optional(document, "onError", depth)?,
                on_null: optional(document, "onNull", depth)?,
            })
        }
        "$toBool" | "$toDate" | "$toDecimal" | "$toDouble" | "$toInt" | "$toLong" | "$toObjectId" | "$toString" => {
            let target = match operator {
                "$toBool" => "bool",
                "$toDate" => "date",
                "$toDecimal" => "decimal",
                "$toDouble" => "double",
                "$toInt" => "int",
                "$toLong" => "long",
                "$toObjectId" => "objectId",
                _ => "string",
            };
            let mut args = exactly(operator, arguments(argument, depth)?, 1)?;
            Ok(Expression::Convert {
                input: Box::new(args.remove(0)),
                to: Box::new(Expression::Constant(Bson::String(target.to_owned()))),
                on_error: None,
                on_null: None,
            })
        }
        "$regexMatch" | "$regexFind" | "$regexFindAll" => {
            let document = named(operator, argument, &["input", "regex", "options"], &["input", "regex"])?;
            let kind = match operator {
                "$regexMatch" => RegexKind::Match,
                "$regexFind" => RegexKind::Find,
                _ => RegexKind::FindAll,
            };
            Ok(Expression::Regex {
                kind,
                input: required(document, "input", depth)?,
                regex: required(document, "regex", depth)?,
                options: optional(document, "options", depth)?,
            })
        }
        "$replaceOne" | "$replaceAll" => {
            let document =
                named(operator, argument, &["input", "find", "replacement"], &["input", "find", "replacement"])?;
            Ok(Expression::Replace {
                all: operator == "$replaceAll",
                input: required(document, "input", depth)?,
                find: required(document, "find", depth)?,
                replacement: required(document, "replacement", depth)?,
            })
        }
        "$trim" | "$ltrim" | "$rtrim" => {
            let document = named(operator, argument, &["input", "chars"], &["input"])?;
            Ok(Expression::Trim {
                start: operator != "$rtrim",
                end: operator != "$ltrim",
                input: required(document, "input", depth)?,
                chars: optional(document, "chars", depth)?,
            })
        }
        "$getField" => match argument {
            Bson::Document(document) if document.contains_key("field") => {
                let document = named(operator, argument, &["field", "input"], &["field"])?;
                Ok(Expression::GetField {
                    field: required(document, "field", depth)?,
                    input: optional(document, "input", depth)?,
                })
            }
            other => Ok(Expression::GetField { field: Box::new(parse_at(other, depth + 1)?), input: None }),
        },
        "$dateAdd" | "$dateSubtract" => {
            let document = named(
                operator,
                argument,
                &["startDate", "unit", "amount", "timezone"],
                &["startDate", "unit", "amount"],
            )?;
            Ok(Expression::DateAdd {
                subtract: operator == "$dateSubtract",
                start: required(document, "startDate", depth)?,
                unit: required(document, "unit", depth)?,
                amount: required(document, "amount", depth)?,
                timezone: optional(document, "timezone", depth)?,
            })
        }
        "$sortArray" => {
            let document = named(operator, argument, &["input", "sortBy"], &["input", "sortBy"])?;
            Ok(Expression::SortArray {
                input: required(document, "input", depth)?,
                sort_by: document.get("sortBy").cloned().unwrap_or(Bson::Null),
            })
        }
        other => {
            const KNOWN_ELSEWHERE: &[&str] = &[
                "$function",
                "$accumulator",
                "$where",
                "$jsonSchema",
                "$meta",
                "$dateFromString",
                "$dateFromParts",
                "$dateToParts",
                "$dateDiff",
                "$dateTrunc",
                "$zip",
                "$median",
                "$percentile",
                "$bsonSize",
                "$binarySize",
                "$rand",
                "$sampleRate",
                "$setField",
                "$unsetField",
                "$tsSecond",
                "$tsIncrement",
                "$sin",
                "$cos",
                "$tan",
                "$asin",
                "$acos",
                "$atan",
                "$atan2",
                "$asinh",
                "$acosh",
                "$atanh",
                "$sinh",
                "$cosh",
                "$tanh",
                "$degreesToRadians",
                "$radiansToDegrees",
                "$bitAnd",
                "$bitOr",
                "$bitXor",
                "$bitNot",
                "$firstN",
                "$lastN",
                "$maxN",
                "$minN",
                "$top",
                "$topN",
                "$bottom",
                "$bottomN",
                "$covariancePop",
                "$covarianceSamp",
                "$integral",
                "$derivative",
                "$expMovingAvg",
                "$shift",
                "$documentNumber",
                "$rank",
                "$denseRank",
                "$locf",
                "$linearFill",
                "$toUUID",
                "$createObjectId",
            ];
            if KNOWN_ELSEWHERE.contains(&other) || other.starts_with("$_internal") {
                Err(Error::unsupported("expression", other))
            } else {
                Err(Error::location(168, format!("Unrecognized expression '{other}'")))
            }
        }
    }
}

// ───────────────────────────────────────────── dependencies ─────────────────────────────────────────────

impl Expression {
    /// The paths of the document the expression reads (`"$a.b"` reads `a.b`) ; `None` when it reads the whole
    /// document (`$$ROOT`, `$$CURRENT`).
    #[must_use]
    pub fn paths(&self) -> Option<Vec<String>> {
        let mut out = Vec::new();
        if self.collect_paths(&mut out) { Some(out) } else { None }
    }

    /// Adds the paths the expression reads ; `false` when it reads the whole document.
    fn collect_paths(&self, out: &mut Vec<String>) -> bool {
        let all = |items: &[&Self], out: &mut Vec<String>| items.iter().all(|item| item.collect_paths(out));
        let some =
            |item: &Option<Box<Self>>, out: &mut Vec<String>| item.as_ref().is_none_or(|item| item.collect_paths(out));
        match self {
            Self::Constant(_) => true,
            Self::Path { base, parts } => match base {
                Base::Current | Base::Root => {
                    if parts.is_empty() {
                        return false;
                    }
                    out.push(parts.join("."));
                    true
                }
                // A variable may hold the whole document (`$let: { vars: { d: "$$ROOT" } }`) : taken as all of it.
                Base::Variable(_) => false,
                Base::Now | Base::Remove => true,
            },
            Self::Object(fields) => fields.iter().all(|(_, expression)| expression.collect_paths(out)),
            Self::Array(items) | Self::Call(_, items) => items.iter().all(|item| item.collect_paths(out)),
            Self::Cond(test, then, otherwise) => all(&[test, then, otherwise], out),
            Self::Switch(branches, default) => {
                branches.iter().all(|(case, then)| case.collect_paths(out) && then.collect_paths(out))
                    && some(default, out)
            }
            Self::Let(definitions, body) => {
                definitions.iter().all(|(_, expression)| expression.collect_paths(out)) && body.collect_paths(out)
            }
            Self::Map { input, body, .. } => input.collect_paths(out) && body.collect_paths(out),
            Self::Filter { input, cond, limit, .. } => {
                input.collect_paths(out) && cond.collect_paths(out) && some(limit, out)
            }
            Self::Reduce { input, initial, body } => all(&[input, initial, body], out),
            Self::DateToString { date, format, timezone, on_null } => {
                date.collect_paths(out) && some(format, out) && some(timezone, out) && some(on_null, out)
            }
            Self::DatePart(_, date, timezone) => date.collect_paths(out) && some(timezone, out),
            Self::Convert { input, to, on_error, on_null } => {
                all(&[input, to], out) && some(on_error, out) && some(on_null, out)
            }
            Self::Regex { input, regex, options, .. } => all(&[input, regex], out) && some(options, out),
            Self::Replace { input, find, replacement, .. } => all(&[input, find, replacement], out),
            Self::Trim { input, chars, .. } => input.collect_paths(out) && some(chars, out),
            Self::GetField { field, input } => {
                field.collect_paths(out) && input.as_ref().is_some_and(|input| input.collect_paths(out))
            }
            Self::DateAdd { start, unit, amount, timezone, .. } => {
                all(&[start, unit, amount], out) && some(timezone, out)
            }
            Self::SortArray { input, .. } => input.collect_paths(out),
        }
    }
}

// ───────────────────────────────────────────── optimization ─────────────────────────────────────────────

/// The operators whose arguments may be grouped (`$add: [a, 1, 2]` is `$add: [a, 3]`) : MongoDB folds their
/// consecutive constant arguments, and the arguments of the same operator inside them.
fn is_associative(op: Op) -> bool {
    matches!(
        op,
        Op::Add | Op::Multiply | Op::And | Op::Or | Op::Concat | Op::ConcatArrays | Op::SetUnion | Op::SetIntersection
    )
}

impl Expression {
    /// Whether the expression is a constant (a value, or missing).
    fn is_constant(&self) -> bool {
        matches!(self, Self::Constant(_) | Self::Path { base: Base::Remove, .. })
    }

    /// A constant expression of what an expression gives with no document.
    fn folded(self) -> Result<Self> {
        let empty = Bson::Document(Document::new());
        Ok(match self.eval(&empty, &Variables::at(bson::DateTime::from_millis(0)))? {
            Some(value) => Self::Constant(value),
            None => Self::Path { base: Base::Remove, parts: Vec::new() },
        })
    }

    /// MongoDB's `optimize` : children first, then a node whose children are all constant becomes a constant.
    fn optimize(self) -> Result<Self> {
        let boxed = |expression: Box<Self>| -> Result<Box<Self>> { Ok(Box::new(expression.optimize()?)) };
        let optional =
            |expression: Option<Box<Self>>| -> Result<Option<Box<Self>>> { expression.map(boxed).transpose() };
        let optimized = match self {
            Self::Constant(_) | Self::Path { .. } => return Ok(self),
            Self::Object(fields) => Self::Object(
                fields
                    .into_iter()
                    .map(|(name, expression)| Ok((name, expression.optimize()?)))
                    .collect::<Result<_>>()?,
            ),
            Self::Array(items) => Self::Array(items.into_iter().map(Self::optimize).collect::<Result<_>>()?),
            Self::Call(op, args) => return optimize_call(op, args),
            Self::Cond(test, then, otherwise) => Self::Cond(boxed(test)?, boxed(then)?, boxed(otherwise)?),
            Self::Switch(branches, default) => Self::Switch(
                branches
                    .into_iter()
                    .map(|(case, then)| Ok((case.optimize()?, then.optimize()?)))
                    .collect::<Result<_>>()?,
                optional(default)?,
            ),
            Self::Let(definitions, body) => {
                return Ok(Self::Let(
                    definitions
                        .into_iter()
                        .map(|(name, expression)| Ok((name, expression.optimize()?)))
                        .collect::<Result<_>>()?,
                    boxed(body)?,
                ));
            }
            Self::Map { input, name, body } => return Ok(Self::Map { input: boxed(input)?, name, body: boxed(body)? }),
            Self::Filter { input, name, cond, limit } => {
                return Ok(Self::Filter { input: boxed(input)?, name, cond: boxed(cond)?, limit: optional(limit)? });
            }
            Self::Reduce { input, initial, body } => {
                return Ok(Self::Reduce { input: boxed(input)?, initial: boxed(initial)?, body: boxed(body)? });
            }
            Self::DateToString { date, format, timezone, on_null } => Self::DateToString {
                date: boxed(date)?,
                format: optional(format)?,
                timezone: optional(timezone)?,
                on_null: optional(on_null)?,
            },
            Self::DatePart(part, date, timezone) => Self::DatePart(part, boxed(date)?, optional(timezone)?),
            Self::Convert { input, to, on_error, on_null } => Self::Convert {
                input: boxed(input)?,
                to: boxed(to)?,
                on_error: optional(on_error)?,
                on_null: optional(on_null)?,
            },
            // MongoDB does not evaluate `$regexMatch` and its kin while it optimizes : they stay.
            Self::Regex { kind, input, regex, options } => {
                return Ok(Self::Regex {
                    kind,
                    input: boxed(input)?,
                    regex: boxed(regex)?,
                    options: optional(options)?,
                });
            }
            Self::Replace { all, input, find, replacement } => {
                Self::Replace { all, input: boxed(input)?, find: boxed(find)?, replacement: boxed(replacement)? }
            }
            Self::Trim { start, end, input, chars } => {
                Self::Trim { start, end, input: boxed(input)?, chars: optional(chars)? }
            }
            Self::GetField { field, input } => Self::GetField { field: boxed(field)?, input: optional(input)? },
            Self::DateAdd { subtract, start, unit, amount, timezone } => Self::DateAdd {
                subtract,
                start: boxed(start)?,
                unit: boxed(unit)?,
                amount: boxed(amount)?,
                timezone: optional(timezone)?,
            },
            Self::SortArray { input, sort_by } => Self::SortArray { input: boxed(input)?, sort_by },
        };
        if optimized.children_constant() { optimized.folded() } else { Ok(optimized) }
    }

    /// Whether every child of a node is a constant.
    fn children_constant(&self) -> bool {
        let all = |items: &[&Self]| items.iter().all(|item| item.is_constant());
        let some = |item: &Option<Box<Self>>| item.as_ref().is_none_or(|item| item.is_constant());
        match self {
            Self::Constant(_) | Self::Path { .. } => true,
            Self::Object(fields) => fields.iter().all(|(_, expression)| expression.is_constant()),
            Self::Array(items) | Self::Call(_, items) => items.iter().all(Self::is_constant),
            Self::Cond(test, then, otherwise) => all(&[test, then, otherwise]),
            Self::Switch(branches, default) => {
                branches.iter().all(|(case, then)| case.is_constant() && then.is_constant()) && some(default)
            }
            Self::DateToString { date, format, timezone, on_null } => {
                date.is_constant() && some(format) && some(timezone) && some(on_null)
            }
            Self::DatePart(_, date, timezone) => date.is_constant() && some(timezone),
            Self::Convert { input, to, on_error, on_null } => all(&[input, to]) && some(on_error) && some(on_null),
            Self::Regex { input, regex, options, .. } => all(&[input, regex]) && some(options),
            Self::Replace { input, find, replacement, .. } => all(&[input, find, replacement]),
            Self::Trim { input, chars, .. } => input.is_constant() && some(chars),
            Self::GetField { field, input } => field.is_constant() && input.is_some() && some(input),
            Self::DateAdd { start, unit, amount, timezone, .. } => all(&[start, unit, amount]) && some(timezone),
            Self::SortArray { input, .. } => input.is_constant(),
            Self::Let(..) | Self::Map { .. } | Self::Filter { .. } | Self::Reduce { .. } => false,
        }
    }
}

/// `ExpressionNary::optimize` and the special cases of `$and` and `$or`.
fn optimize_call(op: Op, args: Vec<Expression>) -> Result<Expression> {
    let mut args: Vec<Expression> = args.into_iter().map(Expression::optimize).collect::<Result<_>>()?;
    if args.iter().all(Expression::is_constant) {
        return Expression::Call(op, args).folded();
    }
    if is_associative(op) {
        // The same operator inside takes its place : `$add: [a, $add: [b, c]]` is `$add: [a, b, c]`.
        let mut flat = Vec::with_capacity(args.len());
        for arg in args {
            match arg {
                Expression::Call(inner, inner_args) if inner == op => flat.extend(inner_args),
                other => flat.push(other),
            }
        }
        // Consecutive constants become one.
        let mut grouped: Vec<Expression> = Vec::with_capacity(flat.len());
        let mut run: Vec<Expression> = Vec::new();
        let flush = |run: &mut Vec<Expression>, grouped: &mut Vec<Expression>| -> Result<()> {
            if run.len() > 1 {
                grouped.push(Expression::Call(op, std::mem::take(run)).folded()?);
            } else {
                grouped.append(run);
            }
            Ok(())
        };
        for arg in flat {
            if arg.is_constant() {
                run.push(arg);
            } else {
                flush(&mut run, &mut grouped)?;
                grouped.push(arg);
            }
        }
        flush(&mut run, &mut grouped)?;
        args = grouped;
        // `$and` ending with a constant false is false, with true it does not need it ; `$or` the other way.
        if matches!(op, Op::And | Op::Or)
            && args.len() > 1
            && let Some(last) = args.last().filter(|last| last.is_constant())
        {
            let truth = match last {
                Expression::Constant(value) => truthy(Some(value)),
                _ => false,
            };
            let decisive = if op == Op::And { !truth } else { truth };
            if decisive {
                return Ok(Expression::Constant(Bson::Boolean(truth)));
            }
            args.pop();
        }
    }
    Ok(Expression::Call(op, args))
}

// ───────────────────────────────────────────── evaluation ─────────────────────────────────────────────

/// The name of the type of a value which may be missing.
fn named_type(value: Option<&Bson>) -> &'static str {
    value.map_or("missing", type_name)
}

/// Whether a value is null, `undefined` or missing.
fn nullish(value: Option<&Bson>) -> bool {
    matches!(value, None | Some(Bson::Null | Bson::Undefined))
}

impl Expression {
    /// The value of the expression for a document (`root` is `$$ROOT` and `$$CURRENT`).
    ///
    /// # Errors
    ///
    /// What MongoDB refuses while it evaluates (a division by zero, a text given to `$add`…).
    pub fn evaluate(&self, root: &Bson, variables: &Variables) -> Result<Option<Bson>> {
        self.eval(root, variables)
    }

    #[allow(clippy::too_many_lines)]
    fn eval(&self, root: &Bson, vars: &Variables) -> Result<Option<Bson>> {
        Ok(match self {
            Self::Constant(value) => Some(value.clone()),
            Self::Path { base, parts } => {
                let start: Option<Bson> = match base {
                    Base::Current | Base::Root => Some(root.clone()),
                    Base::Now => Some(Bson::DateTime(vars.now)),
                    Base::Remove => None,
                    Base::Variable(name) => match vars.get(name) {
                        Some(value) => value.clone(),
                        None => return Err(Error::location(17276, format!("Use of undefined variable: {name}"))),
                    },
                };
                let Some(start) = start else { return Ok(None) };
                if parts.is_empty() {
                    Some(start)
                } else {
                    let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
                    get_expression_path(&start, &parts)
                }
            }
            Self::Object(fields) => {
                let mut document = Document::new();
                for (name, expression) in fields {
                    if let Some(value) = expression.eval(root, vars)? {
                        document.insert(name.clone(), value);
                    }
                }
                Some(Bson::Document(document))
            }
            Self::Array(items) => {
                let mut values = Vec::with_capacity(items.len());
                for item in items {
                    // A missing element is null in a list.
                    values.push(item.eval(root, vars)?.unwrap_or(Bson::Null));
                }
                Some(Bson::Array(values))
            }
            Self::Call(op, args) => call(*op, args, root, vars)?,
            Self::Cond(test, then, otherwise) => {
                if truthy(test.eval(root, vars)?.as_ref()) {
                    then.eval(root, vars)?
                } else {
                    otherwise.eval(root, vars)?
                }
            }
            Self::Switch(branches, default) => {
                for (case, then) in branches {
                    if truthy(case.eval(root, vars)?.as_ref()) {
                        return then.eval(root, vars);
                    }
                }
                match default {
                    Some(default) => default.eval(root, vars)?,
                    None => {
                        return Err(Error::location(
                            40066,
                            "$switch could not find a matching branch for an input, and no default was specified.",
                        ));
                    }
                }
            }
            Self::Let(definitions, body) => {
                let mut inner = vars.clone();
                for (name, expression) in definitions {
                    // The variables are defined with the values of the outer ones.
                    let value = expression.eval(root, vars)?;
                    inner = inner.with(name, value);
                }
                body.eval(root, &inner)?
            }
            Self::Map { input, name, body } => {
                let input = input.eval(root, vars)?;
                if nullish(input.as_ref()) {
                    return Ok(Some(Bson::Null));
                }
                let Some(Bson::Array(items)) = input else {
                    return Err(Error::location(
                        16883,
                        format!("input to $map must be an array not {}", named_type(input.as_ref())),
                    ));
                };
                let mut out = Vec::with_capacity(items.len());
                for item in items {
                    out.push(body.eval(root, &vars.with(name, Some(item)))?.unwrap_or(Bson::Null));
                }
                Some(Bson::Array(out))
            }
            Self::Filter { input, name, cond, limit } => {
                let input = input.eval(root, vars)?;
                if nullish(input.as_ref()) {
                    return Ok(Some(Bson::Null));
                }
                let Some(Bson::Array(items)) = input else {
                    return Err(Error::location(
                        28651,
                        format!("input to $filter must be an array not {}", named_type(input.as_ref())),
                    ));
                };
                let limit = match limit {
                    Some(limit) => {
                        let value = limit.eval(root, vars)?;
                        if nullish(value.as_ref()) {
                            None
                        } else {
                            let number = value.as_ref().and_then(Number::of).filter(|number| number.is_integral());
                            match number.and_then(Number::truncated_long) {
                                Some(limit) if limit > 0 => Some(usize::try_from(limit).unwrap_or(usize::MAX)),
                                _ => return Err(Error::location(327391, "$filter: limit must be greater than 0")),
                            }
                        }
                    }
                    None => None,
                };
                let mut out = Vec::new();
                for item in items {
                    if limit.is_some_and(|limit| out.len() >= limit) {
                        break;
                    }
                    if truthy(cond.eval(root, &vars.with(name, Some(item.clone())))?.as_ref()) {
                        out.push(item);
                    }
                }
                Some(Bson::Array(out))
            }
            Self::Reduce { input, initial, body } => {
                let input = input.eval(root, vars)?;
                if nullish(input.as_ref()) {
                    return Ok(Some(Bson::Null));
                }
                let Some(Bson::Array(items)) = input else {
                    return Err(Error::location(
                        40080,
                        format!(
                            "$reduce requires an array as the 'input' argument, found: {}",
                            named_type(input.as_ref())
                        ),
                    ));
                };
                let mut value = initial.eval(root, vars)?;
                for item in items {
                    let inner = vars.with("value", value).with("this", Some(item));
                    value = body.eval(root, &inner)?;
                }
                value
            }
            Self::DateToString { date, format, timezone, on_null } => {
                let date_value = date.eval(root, vars)?;
                if nullish(date_value.as_ref()) {
                    return match on_null {
                        Some(on_null) => on_null.eval(root, vars),
                        None => Ok(Some(Bson::Null)),
                    };
                }
                let format = match format {
                    Some(format) => match format.eval(root, vars)? {
                        Some(Bson::String(format)) => format,
                        value if nullish(value.as_ref()) => return Ok(Some(Bson::Null)),
                        value => {
                            return Err(Error::location(
                                18533,
                                format!(
                                    "$dateToString requires that 'format' be a string, found: {}",
                                    named_type(value.as_ref())
                                ),
                            ));
                        }
                    },
                    // In another zone than UTC the default format has no `Z`.
                    None => String::new(),
                };
                let zone = match timezone {
                    Some(timezone) => match zone_of(timezone.eval(root, vars)?.as_ref())? {
                        Some(zone) => zone,
                        None => return Ok(Some(Bson::Null)),
                    },
                    None => Zone::Utc,
                };
                let millis = date_millis(date_value.as_ref(), "$dateToString")?;
                let format = if format.is_empty() && format_given_empty(self) {
                    format
                } else if format.is_empty() {
                    if matches!(zone, Zone::Utc) { "%Y-%m-%dT%H:%M:%S.%LZ" } else { "%Y-%m-%dT%H:%M:%S.%L" }.to_owned()
                } else {
                    format
                };
                Some(Bson::String(format_date(&format, millis, &zone)?))
            }
            Self::DatePart(part, date, timezone) => {
                let date_value = date.eval(root, vars)?;
                if nullish(date_value.as_ref()) {
                    return Ok(Some(Bson::Null));
                }
                let zone = match timezone {
                    Some(timezone) => match zone_of(timezone.eval(root, vars)?.as_ref())? {
                        Some(zone) => zone,
                        None => return Ok(Some(Bson::Null)),
                    },
                    None => Zone::Utc,
                };
                let millis = date_millis(date_value.as_ref(), "date part")?;
                Some(Bson::Int32(date_part(*part, millis, &zone)?))
            }
            Self::Convert { input, to, on_error, on_null } => {
                let value = input.eval(root, vars)?;
                let target = to.eval(root, vars)?;
                if nullish(target.as_ref()) {
                    return Ok(Some(Bson::Null));
                }
                let target = convert_target(target.as_ref())?;
                if nullish(value.as_ref()) {
                    return match on_null {
                        Some(on_null) => on_null.eval(root, vars),
                        None => Ok(Some(Bson::Null)),
                    };
                }
                match convert(value.as_ref().unwrap_or(&Bson::Null), target) {
                    Ok(converted) => Some(converted),
                    Err(error) => match on_error {
                        Some(on_error) => on_error.eval(root, vars)?,
                        None => return Err(error),
                    },
                }
            }
            Self::Regex { kind, input, regex, options } => {
                let input = input.eval(root, vars)?;
                let regex = regex.eval(root, vars)?;
                let options = match options {
                    Some(options) => options.eval(root, vars)?,
                    None => None,
                };
                evaluate_regex(*kind, input.as_ref(), regex.as_ref(), options.as_ref())?
            }
            Self::Replace { all, input, find, replacement } => {
                let (input, find, replacement) =
                    (input.eval(root, vars)?, find.eval(root, vars)?, replacement.eval(root, vars)?);
                let name = if *all { "$replaceAll" } else { "$replaceOne" };
                for (what, value) in [("input", &input), ("find", &find), ("replacement", &replacement)] {
                    if !nullish(value.as_ref()) && !matches!(value, Some(Bson::String(_))) {
                        return Err(Error::location(
                            51746,
                            format!("{name} requires that '{what}' be a string, found: {}", named_type(value.as_ref())),
                        ));
                    }
                }
                match (input, find, replacement) {
                    (Some(Bson::String(input)), Some(Bson::String(find)), Some(Bson::String(replacement))) => {
                        Some(Bson::String(if *all {
                            if find.is_empty() {
                                // Every place, as MongoDB : around every character.
                                let mut out = replacement.clone();
                                for character in input.chars() {
                                    out.push(character);
                                    out.push_str(&replacement);
                                }
                                out
                            } else {
                                input.replace(&find, &replacement)
                            }
                        } else {
                            input.replacen(&find, &replacement, 1)
                        }))
                    }
                    _ => Some(Bson::Null),
                }
            }
            Self::Trim { start, end, input, chars } => {
                let name = match (start, end) {
                    (true, true) => "$trim",
                    (true, false) => "$ltrim",
                    _ => "$rtrim",
                };
                let input = input.eval(root, vars)?;
                if nullish(input.as_ref()) {
                    return Ok(Some(Bson::Null));
                }
                let Some(Bson::String(text)) = input else {
                    return Err(Error::location(
                        50699,
                        format!(
                            "{name} requires its input to be a string, got {} instead.",
                            named_type(input.as_ref())
                        ),
                    ));
                };
                let set: Vec<char> = match chars {
                    Some(chars) => match chars.eval(root, vars)? {
                        Some(Bson::String(chars)) => chars.chars().collect(),
                        value if nullish(value.as_ref()) => return Ok(Some(Bson::Null)),
                        value => {
                            return Err(Error::location(
                                50700,
                                format!(
                                    "{name} requires 'chars' to be a string, got {} instead.",
                                    named_type(value.as_ref())
                                ),
                            ));
                        }
                    },
                    // MongoDB's whitespace : these code points.
                    None => vec![
                        '\0', ' ', '\t', '\n', '\u{0B}', '\u{0C}', '\r', '\u{A0}', '\u{1680}', '\u{2000}', '\u{2001}',
                        '\u{2002}', '\u{2003}', '\u{2004}', '\u{2005}', '\u{2006}', '\u{2007}', '\u{2008}', '\u{2009}',
                        '\u{200A}',
                    ],
                };
                let mut trimmed: &str = &text;
                if *start {
                    trimmed = trimmed.trim_start_matches(|character| set.contains(&character));
                }
                if *end {
                    trimmed = trimmed.trim_end_matches(|character| set.contains(&character));
                }
                Some(Bson::String(trimmed.to_owned()))
            }
            Self::GetField { field, input } => {
                let Some(Bson::String(field)) = field.eval(root, vars)? else {
                    return Err(Error::location(3041704, "$getField requires 'field' to evaluate to type String"));
                };
                let source = match input {
                    Some(input) => input.eval(root, vars)?,
                    None => Some(root.clone()),
                };
                match source {
                    Some(Bson::Document(document)) => document.get(&field).cloned(),
                    value if nullish(value.as_ref()) => Some(Bson::Null),
                    value => {
                        return Err(Error::location(
                            3041705,
                            format!(
                                "$getField requires 'input' to evaluate to type Object, but got {}",
                                named_type(value.as_ref())
                            ),
                        ));
                    }
                }
            }
            Self::DateAdd { subtract, start, unit, amount, timezone } => {
                let start = start.eval(root, vars)?;
                let unit = unit.eval(root, vars)?;
                let amount = amount.eval(root, vars)?;
                let zone = match timezone {
                    Some(timezone) => zone_of(timezone.eval(root, vars)?.as_ref())?,
                    None => Some(Zone::Utc),
                };
                if nullish(start.as_ref()) || nullish(unit.as_ref()) || nullish(amount.as_ref()) {
                    return Ok(Some(Bson::Null));
                }
                let Some(zone) = zone else { return Ok(Some(Bson::Null)) };
                let millis = date_millis(start.as_ref(), if *subtract { "$dateSubtract" } else { "$dateAdd" })?;
                let Some(Bson::String(unit)) = unit else {
                    return Err(Error::location(5166402, "$dateAdd expects 'unit' to be a string"));
                };
                let amount = amount
                    .as_ref()
                    .and_then(Number::of)
                    .filter(|amount| amount.is_integral())
                    .and_then(Number::truncated_long)
                    .ok_or_else(|| Error::location(5166403, "$dateAdd expects integer amount of time units"))?;
                let amount = if *subtract { amount.checked_neg().unwrap_or(i64::MAX) } else { amount };
                Some(Bson::DateTime(bson::DateTime::from_millis(add_to_date(millis, &unit, amount, &zone)?)))
            }
            Self::SortArray { input, sort_by } => {
                let value = input.eval(root, vars)?;
                if nullish(value.as_ref()) {
                    return Ok(Some(Bson::Null));
                }
                let Some(Bson::Array(mut items)) = value else {
                    return Err(Error::location(
                        2942504,
                        format!(
                            "The input argument to $sortArray must be an array, but was of type: {}",
                            named_type(value.as_ref())
                        ),
                    ));
                };
                match sort_by {
                    Bson::Document(spec) => {
                        let sort = crate::sort::Sort::parse(spec)?;
                        items.sort_by(|left, right| match (left, right) {
                            (Bson::Document(left), Bson::Document(right)) => sort.compare(left, right),
                            _ => compare(left, right),
                        });
                    }
                    other => {
                        let descending = Number::of(other).is_some_and(|number| number.to_f64() < 0.0);
                        items.sort_by(|left, right| {
                            let order = compare(left, right);
                            if descending { order.reverse() } else { order }
                        });
                    }
                }
                Some(Bson::Array(items))
            }
        })
    }
}

/// Whether a `$dateToString` was given a format (an empty one is a format).
fn format_given_empty(expression: &Expression) -> bool {
    matches!(expression, Expression::DateToString { format: Some(_), .. })
}

/// Evaluates every argument.
fn values(args: &[Expression], root: &Bson, vars: &Variables) -> Result<Vec<Option<Bson>>> {
    args.iter().map(|arg| arg.eval(root, vars)).collect()
}

fn one(args: &[Expression], root: &Bson, vars: &Variables) -> Result<Option<Bson>> {
    match args.first() {
        Some(arg) => arg.eval(root, vars),
        None => Ok(None),
    }
}

#[allow(clippy::too_many_lines)]
fn call(op: Op, args: &[Expression], root: &Bson, vars: &Variables) -> Result<Option<Bson>> {
    Ok(match op {
        Op::Add | Op::Multiply => arithmetic_many(op, args, root, vars)?,
        Op::Subtract => {
            let operands = values(args, root, vars)?;
            subtract_values(operands[0].as_ref(), operands[1].as_ref())?
        }
        Op::Divide => {
            let operands = values(args, root, vars)?;
            let (left, right) = (operands[0].as_ref(), operands[1].as_ref());
            match (left.and_then(Number::of), right.and_then(Number::of)) {
                (Some(left), Some(right)) => Some(number::divide(left, right)?.to_bson()),
                _ if nullish(left) || nullish(right) => Some(Bson::Null),
                _ => {
                    return Err(Error::type_mismatch(format!(
                        "$divide only supports numeric types, not {} and {}",
                        named_type(left),
                        named_type(right)
                    )));
                }
            }
        }
        Op::Mod => {
            let operands = values(args, root, vars)?;
            let (left, right) = (operands[0].as_ref(), operands[1].as_ref());
            match (left.and_then(Number::of), right.and_then(Number::of)) {
                (Some(left), Some(right)) => Some(number::modulo(left, right)?.to_bson()),
                _ if nullish(left) || nullish(right) => Some(Bson::Null),
                _ => {
                    return Err(Error::location(
                        16611,
                        format!("$mod only supports numeric types, not {} and {}", named_type(left), named_type(right)),
                    ));
                }
            }
        }
        Op::Abs | Op::Ceil | Op::Floor | Op::Sqrt | Op::Exp | Op::Ln | Op::Log10 => {
            let value = one(args, root, vars)?;
            unary_math(op, value.as_ref())?
        }
        Op::Log | Op::Pow => {
            let operands = values(args, root, vars)?;
            binary_math(op, operands[0].as_ref(), operands[1].as_ref())?
        }
        Op::Round | Op::Trunc => {
            let operands = values(args, root, vars)?;
            round(op, operands[0].as_ref(), operands.get(1).and_then(Option::as_ref))?
        }
        Op::Eq | Op::Ne | Op::Gt | Op::Gte | Op::Lt | Op::Lte | Op::Cmp => {
            let operands = values(args, root, vars)?;
            let order = compare_maybe(operands[0].as_ref(), operands[1].as_ref());
            Some(match op {
                Op::Eq => Bson::Boolean(order == Ordering::Equal),
                Op::Ne => Bson::Boolean(order != Ordering::Equal),
                Op::Gt => Bson::Boolean(order == Ordering::Greater),
                Op::Gte => Bson::Boolean(order != Ordering::Less),
                Op::Lt => Bson::Boolean(order == Ordering::Less),
                Op::Lte => Bson::Boolean(order != Ordering::Greater),
                _ => Bson::Int32(match order {
                    Ordering::Less => -1,
                    Ordering::Equal => 0,
                    Ordering::Greater => 1,
                }),
            })
        }
        Op::And => {
            for arg in args {
                if !truthy(arg.eval(root, vars)?.as_ref()) {
                    return Ok(Some(Bson::Boolean(false)));
                }
            }
            Some(Bson::Boolean(true))
        }
        Op::Or => {
            for arg in args {
                if truthy(arg.eval(root, vars)?.as_ref()) {
                    return Ok(Some(Bson::Boolean(true)));
                }
            }
            Some(Bson::Boolean(false))
        }
        Op::Not => Some(Bson::Boolean(!truthy(one(args, root, vars)?.as_ref()))),
        Op::IfNull => {
            let (last, first) = args.split_last().unwrap_or((&args[0], &[]));
            for arg in first {
                let value = arg.eval(root, vars)?;
                if !nullish(value.as_ref()) {
                    return Ok(value);
                }
            }
            last.eval(root, vars)?
        }
        Op::Type => Some(Bson::String(named_type(one(args, root, vars)?.as_ref()).to_owned())),
        Op::IsNumber => Some(Bson::Boolean(one(args, root, vars)?.as_ref().and_then(Number::of).is_some())),
        Op::IsArray => Some(Bson::Boolean(matches!(one(args, root, vars)?, Some(Bson::Array(_))))),
        Op::Concat => {
            let mut out = String::new();
            for arg in args {
                match arg.eval(root, vars)? {
                    Some(Bson::String(text)) => out.push_str(&text),
                    other if nullish(other.as_ref()) => return Ok(Some(Bson::Null)),
                    other => {
                        return Err(Error::location(
                            16702,
                            format!("$concat only supports strings, not {}", named_type(other.as_ref())),
                        ));
                    }
                }
            }
            Some(Bson::String(out))
        }
        Op::SubstrBytes => {
            let operands = values(args, root, vars)?;
            let text = coerce_to_string(operands[0].as_ref(), "$substrBytes")?;
            let start = operands[1].as_ref().and_then(Number::of).ok_or_else(|| {
                Error::location(
                    16034,
                    format!(
                        "$substrBytes:  starting index must be a numeric type (is BSON type {})",
                        named_type(operands[1].as_ref())
                    ),
                )
            })?;
            let length = operands[2].as_ref().and_then(Number::of).ok_or_else(|| {
                Error::location(
                    16035,
                    format!(
                        "$substrBytes:  length must be a numeric type (is BSON type {})",
                        named_type(operands[2].as_ref())
                    ),
                )
            })?;
            let start = usize::try_from(start.truncated_long().unwrap_or(0).max(0)).unwrap_or(usize::MAX);
            let length = length.truncated_long().unwrap_or(-1);
            let bytes = text.as_bytes();
            if start >= bytes.len() {
                return Ok(Some(Bson::String(String::new())));
            }
            if !text.is_char_boundary(start) {
                return Err(Error::location(
                    28656,
                    "$substrBytes:  Invalid range, starting index is a UTF-8 continuation byte.",
                ));
            }
            let end = if length < 0 {
                bytes.len()
            } else {
                start.saturating_add(usize::try_from(length).unwrap_or(usize::MAX)).min(bytes.len())
            };
            if !text.is_char_boundary(end) {
                return Err(Error::location(
                    28657,
                    "$substrBytes:  Invalid range, ending index is in the middle of a UTF-8 character.",
                ));
            }
            Some(Bson::String(text[start..end].to_owned()))
        }
        Op::SubstrCP => {
            let operands = values(args, root, vars)?;
            let text = coerce_to_string(operands[0].as_ref(), "$substrCP")?;
            let start = operands[1].as_ref().and_then(Number::of).ok_or_else(|| {
                Error::location(
                    34450,
                    format!(
                        "$substrCP: starting index must be a numeric type (is BSON type {})",
                        named_type(operands[1].as_ref())
                    ),
                )
            })?;
            if !start.is_integral() {
                return Err(Error::location(
                    34451,
                    "$substrCP: starting index cannot be represented as a 32-bit integral value",
                ));
            }
            let length = operands[2].as_ref().and_then(Number::of).ok_or_else(|| {
                Error::location(
                    34452,
                    format!(
                        "$substrCP: length must be a numeric type (is BSON type {})",
                        named_type(operands[2].as_ref())
                    ),
                )
            })?;
            if !length.is_integral() {
                return Err(Error::location(
                    34453,
                    "$substrCP: length cannot be represented as a 32-bit integral value",
                ));
            }
            let start = start.truncated_long().unwrap_or(0);
            let length = length.truncated_long().unwrap_or(0);
            if start < 0 {
                return Err(Error::location(34455, "$substrCP: the starting index must be nonnegative integer."));
            }
            if length < 0 {
                return Err(Error::location(34454, "$substrCP: length must be a nonnegative integer."));
            }
            let taken: String = text
                .chars()
                .skip(usize::try_from(start).unwrap_or(usize::MAX))
                .take(usize::try_from(length).unwrap_or(usize::MAX))
                .collect();
            Some(Bson::String(taken))
        }
        Op::ToLower | Op::ToUpper => {
            let text = coerce_to_string(
                one(args, root, vars)?.as_ref(),
                if op == Op::ToLower { "$toLower" } else { "$toUpper" },
            )?;
            // MongoDB changes the case of ASCII letters only.
            Some(Bson::String(if op == Op::ToLower { text.to_ascii_lowercase() } else { text.to_ascii_uppercase() }))
        }
        Op::StrLenBytes | Op::StrLenCP => {
            let value = one(args, root, vars)?;
            let Some(Bson::String(text)) = value else {
                let (code, name) = if op == Op::StrLenBytes { (34473, "$strLenBytes") } else { (34471, "$strLenCP") };
                return Err(Error::location(
                    code,
                    format!("{name} requires a string argument, found: {}", named_type(value.as_ref())),
                ));
            };
            let length = if op == Op::StrLenBytes { text.len() } else { text.chars().count() };
            Some(Bson::Int32(i32::try_from(length).unwrap_or(i32::MAX)))
        }
        Op::Split => {
            let operands = values(args, root, vars)?;
            match (operands[0].as_ref(), operands[1].as_ref()) {
                (left, right) if nullish(left) || nullish(right) => Some(Bson::Null),
                (Some(Bson::String(text)), Some(Bson::String(separator))) => {
                    if separator.is_empty() {
                        return Err(Error::location(40087, "$split requires a non-empty separator"));
                    }
                    Some(Bson::Array(
                        text.split(separator.as_str()).map(|piece| Bson::String(piece.to_owned())).collect(),
                    ))
                }
                (Some(Bson::String(_)), other) => {
                    return Err(Error::location(
                        40086,
                        format!("$split requires a string as the second argument, found: {}", named_type(other)),
                    ));
                }
                (other, _) => {
                    return Err(Error::location(
                        40085,
                        format!(
                            "$split requires an expression that evaluates to a string as a first argument, found: {}",
                            named_type(other)
                        ),
                    ));
                }
            }
        }
        Op::IndexOfBytes | Op::IndexOfCP => {
            let operands = values(args, root, vars)?;
            let name = if op == Op::IndexOfBytes { "$indexOfBytes" } else { "$indexOfCP" };
            let text = match operands[0].as_ref() {
                value if nullish(value) => return Ok(Some(Bson::Null)),
                Some(Bson::String(text)) => text.clone(),
                other => {
                    return Err(Error::location(
                        40091,
                        format!("{name} requires a string as the first argument, found: {}", named_type(other)),
                    ));
                }
            };
            let Some(Bson::String(token)) = operands[1].as_ref() else {
                return Err(Error::location(
                    40092,
                    format!(
                        "{name} requires a string as the second argument, found: {}",
                        named_type(operands[1].as_ref())
                    ),
                ));
            };
            let index = |at: usize| -> Result<usize> {
                match operands.get(at).and_then(Option::as_ref) {
                    None => Ok(if at == 2 { 0 } else { usize::MAX }),
                    Some(value) => {
                        let number =
                            Number::of(value).filter(|number| number.is_integral()).and_then(Number::truncated_long);
                        match number {
                            Some(number) if number >= 0 => Ok(usize::try_from(number).unwrap_or(usize::MAX)),
                            _ => Err(Error::location(
                                40096,
                                format!("{name} requires an integral and nonnegative index"),
                            )),
                        }
                    }
                }
            };
            let (start, end) = (index(2)?, index(3)?);
            let found = if op == Op::IndexOfBytes {
                let end = end.min(text.len());
                if start > end {
                    None
                } else {
                    let window = &text.as_bytes()[start..end];
                    window
                        .windows(token.len().max(1))
                        .position(|piece| piece == token.as_bytes())
                        .map(|at| at + start)
                        .or_else(|| token.is_empty().then_some(start))
                }
            } else {
                let chars: Vec<char> = text.chars().collect();
                let needle: Vec<char> = token.chars().collect();
                let end = end.min(chars.len());
                if start > end {
                    None
                } else if needle.is_empty() {
                    Some(start)
                } else {
                    (start..end).find(|at| at + needle.len() <= end && chars[*at..*at + needle.len()] == needle[..])
                }
            };
            Some(Bson::Int32(found.map_or(-1, |at| i32::try_from(at).unwrap_or(i32::MAX))))
        }
        Op::Strcasecmp => {
            let operands = values(args, root, vars)?;
            let left = coerce_to_string(operands[0].as_ref(), "$strcasecmp")?.to_ascii_lowercase();
            let right = coerce_to_string(operands[1].as_ref(), "$strcasecmp")?.to_ascii_lowercase();
            Some(Bson::Int32(match left.as_bytes().cmp(right.as_bytes()) {
                Ordering::Less => -1,
                Ordering::Equal => 0,
                Ordering::Greater => 1,
            }))
        }
        Op::Size => {
            let value = one(args, root, vars)?;
            let Some(Bson::Array(items)) = value else {
                return Err(Error::location(
                    17124,
                    format!(
                        "The argument to $size must be an array. Type of the argument: {}",
                        named_type(value.as_ref())
                    ),
                ));
            };
            Some(Bson::Int32(i32::try_from(items.len()).unwrap_or(i32::MAX)))
        }
        Op::ArrayElemAt => {
            let operands = values(args, root, vars)?;
            match (operands[0].as_ref(), operands[1].as_ref()) {
                (left, right) if nullish(left) || nullish(right) => Some(Bson::Null),
                (Some(Bson::Array(items)), Some(index)) => {
                    let Some(index) =
                        Number::of(index).filter(|number| number.is_integral()).and_then(Number::truncated_long)
                    else {
                        return Err(Error::location(
                            28691,
                            format!(
                                "$arrayElemAt's second argument must be a numeric value, but is {}",
                                named_type(Some(index))
                            ),
                        ));
                    };
                    element_at(items, index).cloned()
                }
                (other, _) => {
                    return Err(Error::location(
                        28689,
                        format!("$arrayElemAt's first argument must be an array, but is {}", named_type(other)),
                    ));
                }
            }
        }
        Op::First | Op::Last => {
            let value = one(args, root, vars)?;
            match value {
                Some(Bson::Array(items)) => {
                    if op == Op::First {
                        items.first().cloned()
                    } else {
                        items.last().cloned()
                    }
                }
                other if nullish(other.as_ref()) => Some(Bson::Null),
                other => {
                    let name = if op == Op::First { "$first" } else { "$last" };
                    return Err(Error::location(
                        28689,
                        format!("{name}'s argument must be an array, but is {}", named_type(other.as_ref())),
                    ));
                }
            }
        }
        Op::ConcatArrays => {
            let mut out = Vec::new();
            for arg in args {
                match arg.eval(root, vars)? {
                    Some(Bson::Array(items)) => out.extend(items),
                    other if nullish(other.as_ref()) => return Ok(Some(Bson::Null)),
                    other => {
                        return Err(Error::location(
                            28664,
                            format!("$concatArrays only supports arrays, not {}", named_type(other.as_ref())),
                        ));
                    }
                }
            }
            Some(Bson::Array(out))
        }
        Op::In => {
            let operands = values(args, root, vars)?;
            let Some(Bson::Array(items)) = operands[1].as_ref() else {
                return Err(Error::location(
                    40081,
                    format!("$in requires an array as a second argument, found: {}", named_type(operands[1].as_ref())),
                ));
            };
            let needle = operands[0].as_ref();
            Some(Bson::Boolean(items.iter().any(|item| compare_maybe(needle, Some(item)) == Ordering::Equal)))
        }
        Op::IndexOfArray => {
            let operands = values(args, root, vars)?;
            match operands[0].as_ref() {
                value if nullish(value) => Some(Bson::Null),
                Some(Bson::Array(items)) => {
                    let bound = |at: usize, default: usize| -> Result<usize> {
                        match operands.get(at).and_then(Option::as_ref) {
                            None => Ok(default),
                            Some(value) => match Number::of(value)
                                .filter(|number| number.is_integral())
                                .and_then(Number::truncated_long)
                            {
                                Some(number) if number >= 0 => Ok(usize::try_from(number).unwrap_or(usize::MAX)),
                                _ => Err(Error::location(
                                    40097,
                                    "$indexOfArray requires an integral and nonnegative index",
                                )),
                            },
                        }
                    };
                    let (start, end) = (bound(2, 0)?, bound(3, items.len())?.min(items.len()));
                    let needle = operands[1].as_ref();
                    let found = (start..end).find(|at| compare_maybe(Some(&items[*at]), needle) == Ordering::Equal);
                    Some(Bson::Int32(found.map_or(-1, |at| i32::try_from(at).unwrap_or(i32::MAX))))
                }
                other => {
                    return Err(Error::location(
                        40090,
                        format!("$indexOfArray requires an array as a first argument, found: {}", named_type(other)),
                    ));
                }
            }
        }
        Op::ReverseArray => match one(args, root, vars)? {
            Some(Bson::Array(mut items)) => {
                items.reverse();
                Some(Bson::Array(items))
            }
            other if nullish(other.as_ref()) => Some(Bson::Null),
            other => {
                return Err(Error::location(
                    34435,
                    format!(
                        "The argument to $reverseArray must be an array, but was of type: {}",
                        named_type(other.as_ref())
                    ),
                ));
            }
        },
        Op::Slice => {
            let operands = values(args, root, vars)?;
            if operands.iter().any(|value| nullish(value.as_ref())) {
                return Ok(Some(Bson::Null));
            }
            let Some(Bson::Array(items)) = operands[0].as_ref() else {
                return Err(Error::location(
                    28724,
                    format!(
                        "First argument to $slice must be an array, but is of type: {}",
                        named_type(operands[0].as_ref())
                    ),
                ));
            };
            let whole = |at: usize| -> Result<i64> {
                operands[at]
                    .as_ref()
                    .and_then(Number::of)
                    .filter(|number| number.is_integral())
                    .and_then(Number::truncated_long)
                    .ok_or_else(|| Error::location(28725, "Second argument to $slice must be a numeric value"))
            };
            let length = i64::try_from(items.len()).unwrap_or(i64::MAX);
            let (start, count) = if operands.len() == 2 {
                let count = whole(1)?;
                if count >= 0 { (0, count) } else { ((length + count).max(0), -count) }
            } else {
                let position = whole(1)?;
                let count = whole(2)?;
                if count <= 0 {
                    return Err(Error::location(28729, format!("Third argument to $slice must be positive: {count}")));
                }
                let start = if position < 0 { (length + position).max(0) } else { position.min(length) };
                (start, count)
            };
            let start = usize::try_from(start).unwrap_or(0);
            let count = usize::try_from(count).unwrap_or(usize::MAX);
            Some(Bson::Array(items.iter().skip(start).take(count).cloned().collect()))
        }
        Op::Range => {
            let operands = values(args, root, vars)?;
            let whole = |at: usize, what: &str| -> Result<i64> {
                let value = operands[at].as_ref();
                let number = value.and_then(Number::of).ok_or_else(|| {
                    Error::location(
                        34443,
                        format!("$range requires a numeric {what}, found value of type: {}", named_type(value)),
                    )
                })?;
                number.is_integral().then(|| number.truncated_long()).flatten().ok_or_else(|| {
                    Error::location(
                        34444,
                        format!("$range requires a {what} that can be represented as a 32-bit integer"),
                    )
                })
            };
            let start = whole(0, "starting value")?;
            let end = whole(1, "ending value")?;
            let step = if operands.len() == 3 { whole(2, "step value")? } else { 1 };
            if step == 0 {
                return Err(Error::location(34449, "$range requires a non-zero step value"));
            }
            let mut out = Vec::new();
            let mut current = start;
            while (step > 0 && current < end) || (step < 0 && current > end) {
                out.push(Bson::Int32(i32::try_from(current).unwrap_or(i32::MAX)));
                if out.len() > 10_000_000 {
                    return Err(Error::location(4920200, "$range would use too much memory"));
                }
                current += step;
            }
            Some(Bson::Array(out))
        }
        Op::ArrayToObject => {
            let value = one(args, root, vars)?;
            match value {
                other if nullish(other.as_ref()) => Some(Bson::Null),
                Some(Bson::Array(items)) => {
                    let mut document = Document::new();
                    for item in items {
                        match item {
                            Bson::Array(pair) if pair.len() == 2 => {
                                let Bson::String(name) = &pair[0] else {
                                    return Err(Error::location(
                                        40395,
                                        "$arrayToObject requires an array of key-value pairs, where the key must be of type string",
                                    ));
                                };
                                document.insert(name.clone(), pair[1].clone());
                            }
                            Bson::Document(pair)
                                if pair.len() == 2 && pair.contains_key("k") && pair.contains_key("v") =>
                            {
                                let Some(Bson::String(name)) = pair.get("k") else {
                                    return Err(Error::location(
                                        40394,
                                        "$arrayToObject requires an object with keys 'k' and 'v', where the value of 'k' must be of type string",
                                    ));
                                };
                                document.insert(name.clone(), pair.get("v").cloned().unwrap_or(Bson::Null));
                            }
                            _ => {
                                return Err(Error::location(
                                    40398,
                                    "Unrecognised input type format for $arrayToObject",
                                ));
                            }
                        }
                    }
                    Some(Bson::Document(document))
                }
                other => {
                    return Err(Error::location(
                        40386,
                        format!("$arrayToObject requires an array input, found: {}", named_type(other.as_ref())),
                    ));
                }
            }
        }
        Op::ObjectToArray => match one(args, root, vars)? {
            other if nullish(other.as_ref()) => Some(Bson::Null),
            Some(Bson::Document(document)) => Some(Bson::Array(
                document
                    .into_iter()
                    .map(|(name, value)| Bson::Document(bson::doc! { "k": name, "v": value }))
                    .collect(),
            )),
            other => {
                return Err(Error::location(
                    40390,
                    format!("$objectToArray requires a document input, found: {}", named_type(other.as_ref())),
                ));
            }
        },
        Op::MergeObjects => {
            let mut merged = Document::new();
            for arg in args {
                match arg.eval(root, vars)? {
                    Some(Bson::Document(document)) => {
                        for (name, value) in document {
                            merged.insert(name, value);
                        }
                    }
                    other if nullish(other.as_ref()) => {}
                    other => {
                        return Err(Error::location(
                            40400,
                            format!(
                                "$mergeObjects requires object inputs, but input {} is of type {}",
                                other.as_ref().map(ToString::to_string).unwrap_or_default(),
                                named_type(other.as_ref())
                            ),
                        ));
                    }
                }
            }
            Some(Bson::Document(merged))
        }
        Op::Sum | Op::Avg | Op::Min | Op::Max | Op::StdDevPop | Op::StdDevSamp => {
            let operands = values(args, root, vars)?;
            // One argument which is a list : its elements ; else the arguments.
            let items: Vec<Option<Bson>> = if operands.len() == 1 {
                match operands.into_iter().next().flatten() {
                    Some(Bson::Array(items)) => items.into_iter().map(Some).collect(),
                    other => vec![other],
                }
            } else {
                operands
            };
            let mut accumulator = crate::pipeline::Accumulator::new(match op {
                Op::Sum => crate::pipeline::AccumulatorKind::Sum,
                Op::Avg => crate::pipeline::AccumulatorKind::Avg,
                Op::Min => crate::pipeline::AccumulatorKind::Min,
                Op::Max => crate::pipeline::AccumulatorKind::Max,
                Op::StdDevPop => crate::pipeline::AccumulatorKind::StdDevPop,
                _ => crate::pipeline::AccumulatorKind::StdDevSamp,
            });
            for item in items {
                accumulator.add(item)?;
            }
            accumulator.result()?
        }
        Op::SetUnion | Op::SetIntersection | Op::SetDifference | Op::SetEquals | Op::SetIsSubset => {
            let operands = values(args, root, vars)?;
            let name = match op {
                Op::SetUnion => "$setUnion",
                Op::SetIntersection => "$setIntersection",
                Op::SetDifference => "$setDifference",
                Op::SetEquals => "$setEquals",
                _ => "$setIsSubset",
            };
            let mut sets = Vec::with_capacity(operands.len());
            for value in operands {
                match value {
                    Some(Bson::Array(items)) => sets.push(unique(items)),
                    other
                        if nullish(other.as_ref())
                            && matches!(op, Op::SetUnion | Op::SetIntersection | Op::SetDifference) =>
                    {
                        return Ok(Some(Bson::Null));
                    }
                    other => {
                        return Err(Error::location(
                            17044,
                            format!(
                                "All operands of {name} must be arrays. One argument is of type: {}",
                                named_type(other.as_ref())
                            ),
                        ));
                    }
                }
            }
            let contains = |set: &[Bson], value: &Bson| set.iter().any(|item| equal(item, value));
            match op {
                Op::SetUnion => Some(Bson::Array(unique(sets.into_iter().flatten().collect()))),
                Op::SetIntersection => {
                    let mut sets = sets.into_iter();
                    let first = sets.next().unwrap_or_default();
                    let rest: Vec<Vec<Bson>> = sets.collect();
                    Some(Bson::Array(
                        first.into_iter().filter(|value| rest.iter().all(|set| contains(set, value))).collect(),
                    ))
                }
                Op::SetDifference => {
                    let (first, second) = (&sets[0], &sets[1]);
                    Some(Bson::Array(first.iter().filter(|value| !contains(second, value)).cloned().collect()))
                }
                Op::SetEquals => {
                    if sets.len() < 2 {
                        return Err(Error::location(17045, "$setEquals needs at least two arguments had: 1"));
                    }
                    let first = &sets[0];
                    Some(Bson::Boolean(
                        sets[1..]
                            .iter()
                            .all(|set| set.len() == first.len() && set.iter().all(|value| contains(first, value))),
                    ))
                }
                _ => {
                    let (first, second) = (&sets[0], &sets[1]);
                    Some(Bson::Boolean(first.iter().all(|value| contains(second, value))))
                }
            }
        }
        Op::AnyElementTrue | Op::AllElementsTrue => {
            let value = one(args, root, vars)?;
            let Some(Bson::Array(items)) = value else {
                let name = if op == Op::AnyElementTrue { "$anyElementTrue" } else { "$allElementsTrue" };
                return Err(Error::location(
                    17041,
                    format!("{name}'s argument must be an array, but is {}", named_type(value.as_ref())),
                ));
            };
            Some(Bson::Boolean(if op == Op::AnyElementTrue {
                items.iter().any(|item| truthy(Some(item)))
            } else {
                items.iter().all(|item| truthy(Some(item)))
            }))
        }
        Op::ToHashedIndexKey => return Err(Error::unsupported("expression", "$toHashedIndexKey")),
    })
}

/// The values of a list, each once (the first of equal ones).
fn unique(items: Vec<Bson>) -> Vec<Bson> {
    let mut out: Vec<Bson> = Vec::with_capacity(items.len());
    for item in items {
        if !out.iter().any(|kept| equal(kept, &item)) {
            out.push(item);
        }
    }
    out
}

/// The element at a place of a list ; a negative place counts from the end.
fn element_at(items: &[Bson], index: i64) -> Option<&Bson> {
    if index >= 0 {
        items.get(usize::try_from(index).ok()?)
    } else {
        let from_end = usize::try_from(index.checked_neg()?).ok()?;
        items.len().checked_sub(from_end).and_then(|at| items.get(at))
    }
}

/// `$add` and `$multiply` of their operands : a date with `$add`, the narrowest type which holds the result. `$add`
/// adds as MongoDB's `AddState` (a [`number::Sum`] : Doubles without the error of each addition).
fn arithmetic_many(op: Op, args: &[Expression], root: &Bson, vars: &Variables) -> Result<Option<Bson>> {
    let name = if op == Op::Add { "$add" } else { "$multiply" };
    let mut sum = number::Sum::new(false);
    let mut product = Number::Int(1);
    let mut date = false;
    // Each argument in turn : the first null gives null, the first value of another type is refused.
    for arg in args {
        let operand = arg.eval(root, vars)?;
        if nullish(operand.as_ref()) {
            return Ok(Some(Bson::Null));
        }
        let Some(operand) = operand else { continue };
        let number = match &operand {
            Bson::DateTime(value) if op == Op::Add => {
                if date {
                    return Err(Error::location(16612, "only one date allowed in an $add expression"));
                }
                date = true;
                Number::Long(value.timestamp_millis())
            }
            other => match Number::of(other) {
                Some(number) => number,
                None => {
                    let kinds = if op == Op::Add { "numeric or date types" } else { "numeric types" };
                    return Err(Error::type_mismatch(format!(
                        "{name} only supports {kinds}, not {}",
                        type_name(other)
                    )));
                }
            },
        };
        if op == Op::Add {
            sum.add(number);
        } else {
            product = number::multiply(product, number, Overflow::Widens).unwrap_or(Number::Double(f64::NAN));
        }
    }
    if op == Op::Multiply {
        return Ok(Some(product.to_bson()));
    }
    if date {
        let millis = sum.long_total().ok_or_else(|| Error::refused(15, "Overflow", "date overflow in $add"))?;
        return Ok(Some(Bson::DateTime(bson::DateTime::from_millis(millis))));
    }
    Ok(Some(sum.total().to_bson()))
}

/// `$subtract` : numbers, a date minus a date (milliseconds), a date minus a number.
fn subtract_values(left: Option<&Bson>, right: Option<&Bson>) -> Result<Option<Bson>> {
    if let (Some(a), Some(b)) = (left.and_then(Number::of), right.and_then(Number::of)) {
        return Ok(Some(number::subtract(a, b, Overflow::Widens).unwrap_or(Number::Double(f64::NAN)).to_bson()));
    }
    if nullish(left) || nullish(right) {
        return Ok(Some(Bson::Null));
    }
    match (left, right) {
        (Some(Bson::DateTime(a)), Some(Bson::DateTime(b))) => {
            Ok(Some(Bson::Int64(a.timestamp_millis().wrapping_sub(b.timestamp_millis()))))
        }
        (Some(Bson::DateTime(a)), Some(other)) => match Number::of(other) {
            Some(number) => {
                let millis = match number {
                    Number::Double(value) => {
                        #[allow(clippy::cast_possible_truncation)]
                        let rounded = value.round() as i64;
                        rounded
                    }
                    other => other.truncated_long().unwrap_or(0),
                };
                Ok(Some(Bson::DateTime(bson::DateTime::from_millis(a.timestamp_millis().wrapping_sub(millis)))))
            }
            None => Err(Error::type_mismatch(format!("can't $subtract {} from date", type_name(other)))),
        },
        (left, right) => {
            Err(Error::type_mismatch(format!("can't $subtract {} from {}", named_type(right), named_type(left))))
        }
    }
}

fn unary_math(op: Op, value: Option<&Bson>) -> Result<Option<Bson>> {
    let name = match op {
        Op::Abs => "$abs",
        Op::Ceil => "$ceil",
        Op::Floor => "$floor",
        Op::Sqrt => "$sqrt",
        Op::Exp => "$exp",
        Op::Ln => "$ln",
        _ => "$log10",
    };
    if nullish(value) {
        return Ok(Some(Bson::Null));
    }
    let Some(number) = value.and_then(Number::of) else {
        return Err(Error::location(28765, format!("{name} only supports numeric types, not {}", named_type(value))));
    };
    Ok(Some(match (op, number) {
        (Op::Abs, Number::Int(value)) => match value.checked_abs() {
            Some(result) => Bson::Int32(result),
            None => Bson::Int64(i64::from(value).abs()),
        },
        (Op::Abs, Number::Long(value)) => match value.checked_abs() {
            Some(result) => Bson::Int64(result),
            None => return Err(Error::location(28680, "can't take $abs of long long min")),
        },
        (Op::Abs, Number::Double(value)) => Bson::Double(value.abs()),
        (Op::Abs, Number::Decimal(value)) => Bson::Decimal128(number::Dec { negative: false, ..value }.to_decimal128()),
        (Op::Ceil | Op::Floor, Number::Int(_) | Number::Long(_)) => number.to_bson(),
        (Op::Ceil, Number::Double(value)) => Bson::Double(value.ceil()),
        (Op::Floor, Number::Double(value)) => Bson::Double(value.floor()),
        (Op::Ceil | Op::Floor, Number::Decimal(value)) => {
            let mode = if op == Op::Ceil { Rounding::Ceiling } else { Rounding::Floor };
            Bson::Decimal128(quantize(value, 0, mode).to_decimal128())
        }
        (Op::Sqrt, number) => {
            let value = number.to_f64();
            if value < 0.0 {
                return Err(Error::location(28714, "$sqrt's argument must be greater than or equal to 0"));
            }
            Bson::Double(value.sqrt())
        }
        (Op::Exp, number) => Bson::Double(number.to_f64().exp()),
        (Op::Ln, number) => {
            let value = number.to_f64();
            if value <= 0.0 && !value.is_nan() {
                return Err(Error::location(
                    28766,
                    format!("$ln's argument must be a positive number, but is {value}"),
                ));
            }
            Bson::Double(value.ln())
        }
        (_, number) => {
            let value = number.to_f64();
            if value <= 0.0 && !value.is_nan() {
                return Err(Error::location(
                    28761,
                    format!("$log10's argument must be a positive number, but is {value}"),
                ));
            }
            Bson::Double(value.log10())
        }
    }))
}

fn binary_math(op: Op, left: Option<&Bson>, right: Option<&Bson>) -> Result<Option<Bson>> {
    if nullish(left) || nullish(right) {
        return Ok(Some(Bson::Null));
    }
    let name = if op == Op::Pow { "$pow" } else { "$log" };
    let (Some(base), Some(other)) = (left.and_then(Number::of), right.and_then(Number::of)) else {
        let code = if op == Op::Pow { 28762 } else { 28756 };
        return Err(Error::location(
            code,
            format!("{name} only supports numeric types, not {} and {}", named_type(left), named_type(right)),
        ));
    };
    if op == Op::Log {
        let (value, base) = (base.to_f64(), other.to_f64());
        if value <= 0.0 && !value.is_nan() {
            return Err(Error::location(28758, format!("$log's argument must be a positive number, but is {value}")));
        }
        if (base <= 0.0 || base == 1.0) && !base.is_nan() {
            return Err(Error::location(
                28759,
                format!("$log's base must be a positive number not equal to 1, but is {base}"),
            ));
        }
        return Ok(Some(Bson::Double(value.ln() / base.ln())));
    }
    // $pow : whole numbers stay whole when the result fits.
    match (base, other) {
        (Number::Int(_) | Number::Long(_), Number::Int(_) | Number::Long(_)) => {
            let (b, e) = (base.truncated_long().unwrap_or(0), other.truncated_long().unwrap_or(0));
            if b == 0 && e < 0 {
                return Err(Error::location(28764, "$pow cannot take a base of 0 and a negative exponent"));
            }
            if e >= 0 {
                if let Some(result) = u32::try_from(e).ok().and_then(|e| b.checked_pow(e)) {
                    let both_int = matches!(base, Number::Int(_)) && matches!(other, Number::Int(_));
                    return Ok(Some(if both_int {
                        number::int_or_long(result).to_bson()
                    } else {
                        Bson::Int64(result)
                    }));
                }
            } else if b == 1 || b == -1 {
                let result = if b == 1 || e % 2 == 0 { 1 } else { -1 };
                return Ok(Some(number::int_or_long(result).to_bson()));
            }
            #[allow(clippy::cast_precision_loss)]
            Ok(Some(Bson::Double((b as f64).powf(e as f64))))
        }
        _ => Ok(Some(Bson::Double(base.to_f64().powf(other.to_f64())))),
    }
}

fn round(op: Op, value: Option<&Bson>, place: Option<&Bson>) -> Result<Option<Bson>> {
    let name = if op == Op::Round { "$round" } else { "$trunc" };
    if nullish(value) {
        return Ok(Some(Bson::Null));
    }
    let Some(number) = value.and_then(Number::of) else {
        return Err(Error::location(51081, format!("{name} only supports numeric types, not {}", named_type(value))));
    };
    let place = match place {
        None => 0,
        Some(place) => match Number::of(place).filter(|number| number.is_integral()).and_then(Number::truncated_long) {
            Some(place) if (-20..=100).contains(&place) => place,
            _ => {
                return Err(Error::location(
                    51083,
                    format!("cannot apply {name} with precision value {place} value must be in [-20, 100]"),
                ));
            }
        },
    };
    let scale = |value: f64| -> f64 {
        let factor = 10_f64.powi(i32::try_from(place).unwrap_or(0));
        let scaled = value * factor;
        let done = if op == Op::Trunc {
            scaled.trunc()
        } else {
            // Half to even, as MongoDB rounds.
            let floor = scaled.floor();
            let difference = scaled - floor;
            if difference > 0.5 || (difference == 0.5 && floor % 2.0 != 0.0) { floor + 1.0 } else { floor }
        };
        done / factor
    };
    Ok(Some(match number {
        Number::Int(_) | Number::Long(_) if place >= 0 => number.to_bson(),
        Number::Int(_) | Number::Long(_) => {
            #[allow(clippy::cast_precision_loss)]
            let result = scale(number.truncated_long().unwrap_or(0) as f64);
            match number::f64_to_i64(result) {
                Some(whole) => match number {
                    Number::Int(_) => number::int_or_long(whole).to_bson(),
                    _ => Bson::Int64(whole),
                },
                None => Bson::Double(result),
            }
        }
        Number::Double(value) => Bson::Double(if value.is_finite() { scale(value) } else { value }),
        Number::Decimal(value) => {
            let mode = if op == Op::Trunc { Rounding::TowardZero } else { Rounding::HalfEven };
            Bson::Decimal128(quantize(value, -place, mode).to_decimal128())
        }
    }))
}

/// A value as a text, as MongoDB's `coerceToString` (`$substr`, `$toLower`…) : null and missing are empty.
fn coerce_to_string(value: Option<&Bson>, name: &str) -> Result<String> {
    Ok(match value {
        None | Some(Bson::Null | Bson::Undefined) => String::new(),
        Some(Bson::String(text) | Bson::Symbol(text) | Bson::JavaScriptCode(text)) => text.clone(),
        Some(Bson::Int32(value)) => value.to_string(),
        Some(Bson::Int64(value)) => value.to_string(),
        Some(Bson::Double(value)) => format_double_g(*value),
        Some(Bson::Decimal128(value)) => value.to_string(),
        Some(Bson::DateTime(value)) => format_date("%Y-%m-%dT%H:%M:%S.%LZ", value.timestamp_millis(), &Zone::Utc)?,
        Some(Bson::Timestamp(stamp)) => {
            // `Timestamp::toStringPretty` : the time of its seconds, then its increment.
            let when = chrono::DateTime::from_timestamp(i64::from(stamp.time), 0).unwrap_or_default();
            format!("{}:{}", when.format("%b %e %H:%M:%S"), stamp.increment)
        }
        Some(other) => {
            let _ = name;
            return Err(Error::location(16007, format!("can't convert from BSON type {} to String", type_name(other))));
        }
    })
}

/// A Double written as C's `%g` writes it (six significant digits) : how MongoDB's `coerceToString` writes one.
#[must_use]
pub fn format_double_g(value: f64) -> String {
    if value.is_nan() {
        return "nan".to_owned();
    }
    if value.is_infinite() {
        return if value > 0.0 { "inf" } else { "-inf" }.to_owned();
    }
    if value == 0.0 {
        return if value.is_sign_negative() { "-0" } else { "0" }.to_owned();
    }
    const PRECISION: i32 = 6;
    let scientific = format!("{:.*e}", usize::try_from(PRECISION - 1).unwrap_or(5), value);
    let (mantissa, exponent) = scientific.split_once('e').unwrap_or((&scientific, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);
    if !(-4..PRECISION).contains(&exponent) {
        let mantissa = strip_zeros(mantissa);
        let sign = if exponent < 0 { '-' } else { '+' };
        return format!("{mantissa}e{sign}{:02}", exponent.abs());
    }
    let decimals = usize::try_from(PRECISION - 1 - exponent).unwrap_or(0);
    strip_zeros(&format!("{value:.decimals$}")).to_owned()
}

/// A Double written as `$toString` writes it : the shortest digits which give the Double back, in fixed notation
/// for a place of the first digit from -4 to 15, else with an exponent of at least two digits (`1e-07`,
/// `1e+16`) ; `Infinity`, `-Infinity`, `NaN`.
#[must_use]
pub fn format_double_shortest(value: f64) -> String {
    if value.is_nan() {
        return "NaN".to_owned();
    }
    if value.is_infinite() {
        return if value > 0.0 { "Infinity" } else { "-Infinity" }.to_owned();
    }
    if value == 0.0 {
        return if value.is_sign_negative() { "-0" } else { "0" }.to_owned();
    }
    // Rust writes the shortest digits which give the value back.
    let scientific = format!("{:e}", value.abs());
    let (mantissa, exponent) = scientific.split_once('e').unwrap_or((&scientific, "0"));
    let exponent: i64 = exponent.parse().unwrap_or(0);
    let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    let sign = if value < 0.0 { "-" } else { "" };
    if (-4..16).contains(&exponent) {
        let count = i64::try_from(digits.len()).unwrap_or(0);
        let text = if exponent >= count - 1 {
            // A whole number : the digits, then zeros.
            format!("{digits}{}", "0".repeat(usize::try_from(exponent - (count - 1)).unwrap_or(0)))
        } else if exponent >= 0 {
            let point = usize::try_from(exponent + 1).unwrap_or(0);
            format!("{}.{}", &digits[..point], &digits[point..])
        } else {
            format!("0.{}{digits}", "0".repeat(usize::try_from(-exponent - 1).unwrap_or(0)))
        };
        return format!("{sign}{text}");
    }
    let mantissa = if digits.len() > 1 { format!("{}.{}", &digits[..1], &digits[1..]) } else { digits };
    let exponent_sign = if exponent < 0 { '-' } else { '+' };
    format!("{sign}{mantissa}e{exponent_sign}{:02}", exponent.abs())
}

fn strip_zeros(text: &str) -> &str {
    if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.') } else { text }
}

// ───────────────────────────────────────────── $regexMatch, $regexFind ─────────────────────────────────────────────

fn evaluate_regex(
    kind: RegexKind,
    input: Option<&Bson>,
    regex: Option<&Bson>,
    options: Option<&Bson>,
) -> Result<Option<Bson>> {
    let name = match kind {
        RegexKind::Match => "$regexMatch",
        RegexKind::Find => "$regexFind",
        RegexKind::FindAll => "$regexFindAll",
    };
    let (pattern, mut flags) = match regex {
        Some(Bson::String(pattern)) => (pattern.clone(), String::new()),
        Some(Bson::RegularExpression(regex)) => (regex.pattern.as_str().to_owned(), regex.options.as_str().to_owned()),
        value if nullish(value) => (String::new(), String::new()),
        _ => return Err(Error::location(51105, format!("{name} needs 'regex' to be of type string or regex"))),
    };
    match options {
        Some(Bson::String(options)) => {
            if !flags.is_empty() && !options.is_empty() {
                return Err(Error::location(
                    51107,
                    format!("{name}: found regex option(s) specified in both 'regex' and 'option' fields"),
                ));
            }
            if flags.is_empty() {
                flags = options.clone();
            }
        }
        value if nullish(value) => {}
        _ => return Err(Error::location(51106, format!("{name} needs 'options' to be of type string"))),
    }
    let no_match = match kind {
        RegexKind::Match => Bson::Boolean(false),
        RegexKind::Find => Bson::Null,
        RegexKind::FindAll => Bson::Array(Vec::new()),
    };
    let text = match input {
        Some(Bson::String(text)) => text.clone(),
        value if nullish(value) => return Ok(Some(no_match)),
        _ => return Err(Error::location(51104, format!("{name} needs 'input' to be of type string"))),
    };
    if nullish(regex) {
        return Ok(Some(no_match));
    }
    let compiled = Regex::new(&pattern, &flags)?;
    let to_match = |start: usize, end: usize, groups: Vec<Option<(usize, usize)>>| -> Bson {
        let index = text[..start].chars().count();
        let captures: Vec<Bson> = groups
            .into_iter()
            .map(|group| group.map_or(Bson::Null, |(from, to)| Bson::String(text[from..to].to_owned())))
            .collect();
        Bson::Document(bson::doc! {
            "match": &text[start..end],
            "idx": i32::try_from(index).unwrap_or(i32::MAX),
            "captures": captures,
        })
    };
    Ok(Some(match kind {
        RegexKind::Match => Bson::Boolean(compiled.is_match(&text)),
        RegexKind::Find => match compiled.find(&text) {
            Some((start, end, groups)) => to_match(start, end, groups),
            None => Bson::Null,
        },
        RegexKind::FindAll => {
            let mut found = Vec::new();
            let mut offset = 0;
            while offset <= text.len() {
                let Some((start, end, groups)) = compiled.find(&text[offset..]) else { break };
                let (start, end) = (start + offset, end + offset);
                let groups =
                    groups.into_iter().map(|group| group.map(|(from, to)| (from + offset, to + offset))).collect();
                found.push(to_match(start, end, groups));
                offset = if end == start {
                    // An empty match : one character further.
                    end + text[end..].chars().next().map_or(1, char::len_utf8)
                } else {
                    end
                };
            }
            Bson::Array(found)
        }
    }))
}

// ───────────────────────────────────────────── $convert ─────────────────────────────────────────────

/// What `$convert` converts to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// `double`.
    Double,
    /// `string`.
    String,
    /// `objectId`.
    ObjectId,
    /// `bool`.
    Bool,
    /// `date`.
    Date,
    /// `int`.
    Int,
    /// `long`.
    Long,
    /// `decimal`.
    Decimal,
}

fn convert_target(value: Option<&Bson>) -> Result<Target> {
    let code = match value {
        Some(Bson::String(name)) => match name.as_str() {
            "double" => 1,
            "string" => 2,
            "objectId" => 7,
            "bool" => 8,
            "date" => 9,
            "int" => 16,
            "long" => 18,
            "decimal" => 19,
            other => {
                return Err(Error::bad_value(format!("Unknown type name: {other}")));
            }
        },
        Some(other) => Number::of(other)
            .filter(|number| number.is_integral())
            .and_then(Number::truncated_long)
            .ok_or_else(|| Error::failed_to_parse("$convert's 'to' argument must be a string or number"))?,
        None => return Err(Error::failed_to_parse("Missing 'to' parameter to $convert")),
    };
    Ok(match code {
        1 => Target::Double,
        2 => Target::String,
        7 => Target::ObjectId,
        8 => Target::Bool,
        9 => Target::Date,
        16 => Target::Int,
        18 => Target::Long,
        19 => Target::Decimal,
        other => return Err(Error::unsupported("conversion", format!("to the type {other}"))),
    })
}

fn conversion_error(value: &Bson, target: Target) -> Error {
    let to = match target {
        Target::Double => "double",
        Target::String => "string",
        Target::ObjectId => "objectId",
        Target::Bool => "bool",
        Target::Date => "date",
        Target::Int => "int",
        Target::Long => "long",
        Target::Decimal => "decimal",
    };
    Error::conversion_failure(format!(
        "Unsupported conversion from {} to {to} in $convert with no onError value",
        type_name(value)
    ))
}

fn overflow_error() -> Error {
    Error::conversion_failure("Conversion would overflow target type in $convert with no onError value")
}

/// `$convert` of a value which is not null.
///
/// # Errors
///
/// A conversion MongoDB refuses (241).
#[allow(clippy::too_many_lines)]
pub fn convert(value: &Bson, target: Target) -> Result<Bson> {
    let number = Number::of(value);
    Ok(match target {
        Target::Double => match (value, number) {
            (_, Some(number)) => Bson::Double(number.to_f64()),
            (Bson::Boolean(flag), _) => Bson::Double(if *flag { 1.0 } else { 0.0 }),
            #[allow(clippy::cast_precision_loss)]
            (Bson::DateTime(date), _) => Bson::Double(date.timestamp_millis() as f64),
            (Bson::String(text), _) => Bson::Double(parse_number_text(text, false)?.to_f64()),
            _ => return Err(conversion_error(value, target)),
        },
        Target::Decimal => match (value, number) {
            (_, Some(Number::Double(value))) => Bson::Decimal128(number::Dec::of_f64_15(value).to_decimal128()),
            (_, Some(number)) => Bson::Decimal128(number.to_dec().to_decimal128()),
            (Bson::Boolean(flag), _) => Bson::Decimal128(number::Dec::of_i64(i64::from(*flag)).to_decimal128()),
            (Bson::DateTime(date), _) => Bson::Decimal128(number::Dec::of_i64(date.timestamp_millis()).to_decimal128()),
            (Bson::String(text), _) => {
                let parsed: bson::Decimal128 = text
                    .parse()
                    .map_err(|_| Error::conversion_failure(format!("Failed to parse number '{text}' in $convert with no onError value: Failed to parse string to decimal")))?;
                Bson::Decimal128(parsed)
            }
            _ => return Err(conversion_error(value, target)),
        },
        Target::Int | Target::Long => {
            let whole = match (value, number) {
                (_, Some(Number::Double(double))) => {
                    if !double.is_finite() {
                        return Err(Error::conversion_failure(format!(
                            "Attempt to convert {} value to integer type in $convert with no onError value",
                            if double.is_nan() { "NaN" } else { "infinity" }
                        )));
                    }
                    number::f64_to_i64(double.trunc()).ok_or_else(overflow_error)?
                }
                (_, Some(number)) => number.truncated_long().ok_or_else(overflow_error)?,
                (Bson::Boolean(flag), _) => i64::from(*flag),
                (Bson::DateTime(date), _) if target == Target::Long => date.timestamp_millis(),
                (Bson::String(text), _) => match parse_number_text(text, true)? {
                    Number::Long(whole) => whole,
                    other => other.truncated_long().ok_or_else(overflow_error)?,
                },
                _ => return Err(conversion_error(value, target)),
            };
            if target == Target::Int {
                Bson::Int32(i32::try_from(whole).map_err(|_| overflow_error())?)
            } else {
                Bson::Int64(whole)
            }
        }
        Target::Bool => match (value, number) {
            (_, Some(number)) => Bson::Boolean(!number.is_zero()),
            (Bson::Boolean(flag), _) => Bson::Boolean(*flag),
            // Every other type is true (a text, even empty, a date, an id, a list…).
            _ => Bson::Boolean(true),
        },
        Target::String => match value {
            Bson::Boolean(flag) => Bson::String(flag.to_string()),
            Bson::ObjectId(id) => Bson::String(id.to_hex()),
            Bson::String(_) => value.clone(),
            Bson::Double(number) => Bson::String(format_double_shortest(*number)),
            Bson::Int32(number) => Bson::String(number.to_string()),
            Bson::Int64(number) => Bson::String(number.to_string()),
            Bson::Decimal128(number) => Bson::String(number.to_string()),
            Bson::DateTime(date) => {
                Bson::String(format_date("%Y-%m-%dT%H:%M:%S.%LZ", date.timestamp_millis(), &Zone::Utc)?)
            }
            // MongoDB 8.0 writes a binary as base64.
            Bson::Binary(binary) => Bson::String(base64(&binary.bytes)),
            _ => return Err(conversion_error(value, target)),
        },
        Target::ObjectId => match value {
            Bson::ObjectId(_) => value.clone(),
            Bson::String(text) => {
                if text.len() != 24 {
                    return Err(Error::conversion_failure(format!(
                        "Failed to parse objectId '{text}' in $convert with no onError value: Invalid string length for parsing to OID, expected 24 but found {}",
                        text.len()
                    )));
                }
                Bson::ObjectId(ObjectId::parse_str(text).map_err(|_| {
                    Error::conversion_failure(format!("Failed to parse objectId '{text}' in $convert with no onError value: Invalid character found in hex string"))
                })?)
            }
            _ => return Err(conversion_error(value, target)),
        },
        Target::Date => match (value, number) {
            (Bson::DateTime(_), _) => value.clone(),
            (_, Some(Number::Int(_))) => return Err(conversion_error(value, target)),
            (_, Some(Number::Double(double))) => {
                if !double.is_finite() {
                    return Err(Error::conversion_failure(
                        "Attempt to convert NaN value to Date in $convert with no onError value",
                    ));
                }
                Bson::DateTime(bson::DateTime::from_millis(
                    number::f64_to_i64(double.trunc()).ok_or_else(overflow_error)?,
                ))
            }
            (_, Some(number)) => {
                Bson::DateTime(bson::DateTime::from_millis(number.truncated_long().ok_or_else(overflow_error)?))
            }
            (Bson::ObjectId(id), _) => Bson::DateTime(bson::DateTime::from_millis(object_id_millis(id))),
            (Bson::Timestamp(stamp), _) => Bson::DateTime(bson::DateTime::from_millis(i64::from(stamp.time) * 1000)),
            (Bson::String(text), _) => Bson::DateTime(bson::DateTime::from_millis(parse_date_text(text)?)),
            _ => return Err(conversion_error(value, target)),
        },
    })
}

/// Bytes as standard base64, with padding.
fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let triple = (u32::from(chunk[0]) << 16)
            | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8)
            | u32::from(*chunk.get(2).unwrap_or(&0));
        for at in 0..4 {
            if at <= chunk.len() {
                out.push(char::from(ALPHABET[usize::try_from((triple >> (18 - 6 * at)) & 0x3f).unwrap_or(0)]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// A number written as a text, as `$convert` reads it : an Int64 when `whole` and it is one, else a Double.
fn parse_number_text(text: &str, whole: bool) -> Result<Number> {
    let failed = |detail: &str| {
        Error::conversion_failure(format!(
            "Failed to parse number '{text}' in $convert with no onError value: {detail}"
        ))
    };
    if text.is_empty() {
        return Err(failed("No digits"));
    }
    if whole {
        if text.contains(['.', 'e', 'E']) {
            return Err(failed("Did not consume whole string."));
        }
        return text.parse::<i64>().map(Number::Long).map_err(|_| {
            if text.trim_start_matches(['-', '+']).bytes().all(|byte| byte.is_ascii_digit()) {
                failed("Overflow")
            } else {
                failed("Did not consume whole string.")
            }
        });
    }
    let lowered = text.to_ascii_lowercase();
    let value = match lowered.as_str() {
        "nan" | "+nan" | "-nan" => f64::NAN,
        "inf" | "+inf" | "infinity" | "+infinity" => f64::INFINITY,
        "-inf" | "-infinity" => f64::NEG_INFINITY,
        _ => text.parse::<f64>().map_err(|_| failed("Did not consume whole string."))?,
    };
    Ok(Number::Double(value))
}

/// A date written as a text (ISO 8601, as `$toDate` reads the usual forms) : milliseconds since 1970.
fn parse_date_text(text: &str) -> Result<i64> {
    let failed = || {
        Error::conversion_failure(format!(
            "Error parsing date string '{text}'; 0: passing a time zone identifier as part of the string is not allowed"
        ))
    };
    if let Ok(parsed) = chrono::DateTime::parse_from_rfc3339(text) {
        return Ok(parsed.timestamp_millis());
    }
    let formats = ["%Y-%m-%dT%H:%M:%S%.f", "%Y-%m-%d %H:%M:%S%.f", "%Y-%m-%dT%H:%M", "%Y-%m-%d %H:%M", "%Y-%m-%d"];
    for format in formats {
        if let Ok(parsed) = chrono::NaiveDateTime::parse_from_str(text.trim_end_matches('Z'), format) {
            return Ok(parsed.and_utc().timestamp_millis());
        }
        if let Ok(parsed) = chrono::NaiveDate::parse_from_str(text, format) {
            return Ok(parsed.and_hms_opt(0, 0, 0).ok_or_else(failed)?.and_utc().timestamp_millis());
        }
    }
    Err(failed())
}

// ───────────────────────────────────────────── dates ─────────────────────────────────────────────

/// A time zone : UTC, an offset, or a zone of the Olson database.
#[derive(Debug, Clone)]
pub enum Zone {
    /// UTC.
    Utc,
    /// A fixed offset, in seconds east of UTC.
    Offset(i32),
    /// A zone of the Olson database (`Europe/Paris`).
    Named(chrono_tz::Tz),
}

/// The time zone a value names ; `None` for null or missing.
///
/// # Errors
///
/// A value which names no zone (40485, 40517).
pub fn zone_of(value: Option<&Bson>) -> Result<Option<Zone>> {
    let text = match value {
        value if nullish(value) => return Ok(None),
        Some(Bson::String(text)) => text,
        Some(other) => {
            return Err(Error::location(
                40517,
                format!("timezone must evaluate to a string, found {}", type_name(other)),
            ));
        }
        None => return Ok(None),
    };
    if matches!(text.as_str(), "UTC" | "GMT" | "Z" | "Etc/UTC") {
        return Ok(Some(Zone::Utc));
    }
    if let Some(offset) = parse_offset(text) {
        return Ok(Some(Zone::Offset(offset)));
    }
    text.parse::<chrono_tz::Tz>()
        .map(|zone| Some(Zone::Named(zone)))
        .map_err(|_| Error::location(40485, format!("unrecognized time zone identifier: \"{text}\"")))
}

/// `+05:30`, `+0530`, `+05`, `-08` : seconds east of UTC.
fn parse_offset(text: &str) -> Option<i32> {
    let (sign, rest) = match text.as_bytes().first()? {
        b'+' => (1, &text[1..]),
        b'-' => (-1, &text[1..]),
        _ => return None,
    };
    let digits: String = rest.chars().filter(|character| *character != ':').collect();
    if !digits.bytes().all(|byte| byte.is_ascii_digit()) || !matches!(digits.len(), 2 | 4) {
        return None;
    }
    let hours: i32 = digits[..2].parse().ok()?;
    let minutes: i32 = if digits.len() == 4 { digits[2..].parse().ok()? } else { 0 };
    Some(sign * (hours * 3600 + minutes * 60))
}

/// The time of an ObjectId, in milliseconds : its first four bytes, read signed as MongoDB reads them.
fn object_id_millis(id: &ObjectId) -> i64 {
    let bytes = id.bytes();
    i64::from(i32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])) * 1000
}

/// The milliseconds of a date, an ObjectId (its time) or a Timestamp.
fn date_millis(value: Option<&Bson>, _name: &str) -> Result<i64> {
    match value {
        Some(Bson::DateTime(date)) => Ok(date.timestamp_millis()),
        Some(Bson::ObjectId(id)) => Ok(object_id_millis(id)),
        Some(Bson::Timestamp(stamp)) => Ok(i64::from(stamp.time) * 1000),
        other => Err(Error::location(16006, format!("can't convert from BSON type {} to Date", named_type(other)))),
    }
}

/// A local date and time of a zone, and its offset in seconds.
struct Local {
    when: chrono::NaiveDateTime,
    offset: i32,
}

fn local(millis: i64, zone: &Zone) -> Result<Local> {
    let utc = chrono::DateTime::from_timestamp_millis(millis).ok_or_else(|| {
        Error::location(
            18537,
            "Could not convert date to string: date component was outside the supported range of 0-9999",
        )
    })?;
    Ok(match zone {
        Zone::Utc => Local { when: utc.naive_utc(), offset: 0 },
        Zone::Offset(seconds) => match chrono::FixedOffset::east_opt(*seconds) {
            Some(fixed) => Local { when: utc.with_timezone(&fixed).naive_local(), offset: *seconds },
            None => Local { when: utc.naive_utc(), offset: 0 },
        },
        Zone::Named(zone) => {
            let there = utc.with_timezone(zone);
            let offset = chrono::Offset::fix(there.offset()).local_minus_utc();
            Local { when: there.naive_local(), offset }
        }
    })
}

/// The week of the year with weeks which start on Sunday (`%U`), from 0.
fn week_of_year(when: &chrono::NaiveDateTime) -> u32 {
    let day_of_year = when.ordinal0();
    let weekday = when.weekday().num_days_from_sunday();
    (day_of_year + 7 - weekday) / 7
}

fn date_part(part: DatePart, millis: i64, zone: &Zone) -> Result<i32> {
    let local = local(millis, zone)?;
    let when = local.when;
    let value = match part {
        DatePart::Year => i64::from(when.year()),
        DatePart::Month => i64::from(when.month()),
        DatePart::DayOfMonth => i64::from(when.day()),
        DatePart::DayOfWeek => i64::from(when.weekday().num_days_from_sunday() + 1),
        DatePart::DayOfYear => i64::from(when.ordinal()),
        DatePart::Hour => i64::from(when.hour()),
        DatePart::Minute => i64::from(when.minute()),
        DatePart::Second => i64::from(when.second()),
        DatePart::Millisecond => i64::from(when.and_utc().timestamp_subsec_millis()),
        DatePart::Week => i64::from(week_of_year(&when)),
        DatePart::IsoWeek => i64::from(when.iso_week().week()),
        DatePart::IsoWeekYear => i64::from(when.iso_week().year()),
        DatePart::IsoDayOfWeek => i64::from(when.weekday().number_from_monday()),
    };
    Ok(i32::try_from(value).unwrap_or(i32::MAX))
}

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// `$dateToString` : a format with MongoDB's specifiers (`%Y`, `%m`, `%d`, `%H`, `%M`, `%S`, `%L`, `%j`, `%w`,
/// `%u`, `%U`, `%V`, `%G`, `%z`, `%Z`, `%b`, `%B`, `%%`).
///
/// # Errors
///
/// An unknown specifier (18536), a `%` at the end (18535), a year outside 0 to 9999 (18537).
pub fn format_date(format: &str, millis: i64, zone: &Zone) -> Result<String> {
    let local = local(millis, zone)?;
    let when = local.when;
    if !(0..=9999).contains(&when.year()) {
        return Err(Error::location(
            18537,
            "Could not convert date to string: date component was outside the supported range of 0-9999",
        ));
    }
    let mut out = String::with_capacity(format.len() + 8);
    let mut chars = format.chars();
    while let Some(character) = chars.next() {
        if character != '%' {
            out.push(character);
            continue;
        }
        let Some(specifier) = chars.next() else {
            return Err(Error::location(18535, "Unmatched '%' at end of format string"));
        };
        match specifier {
            '%' => out.push('%'),
            'Y' => out.push_str(&format!("{:04}", when.year())),
            'G' => out.push_str(&format!("{:04}", when.iso_week().year())),
            'm' => out.push_str(&format!("{:02}", when.month())),
            'd' => out.push_str(&format!("{:02}", when.day())),
            'H' => out.push_str(&format!("{:02}", when.hour())),
            'M' => out.push_str(&format!("{:02}", when.minute())),
            'S' => out.push_str(&format!("{:02}", when.second())),
            'L' => out.push_str(&format!("{:03}", when.and_utc().timestamp_subsec_millis())),
            'j' => out.push_str(&format!("{:03}", when.ordinal())),
            'w' => out.push_str(&(when.weekday().num_days_from_sunday() + 1).to_string()),
            'u' => out.push_str(&when.weekday().number_from_monday().to_string()),
            'U' => out.push_str(&format!("{:02}", week_of_year(&when))),
            'V' => out.push_str(&format!("{:02}", when.iso_week().week())),
            'z' => {
                let sign = if local.offset < 0 { '-' } else { '+' };
                let minutes = local.offset.abs() / 60;
                out.push_str(&format!("{sign}{:02}{:02}", minutes / 60, minutes % 60));
            }
            'Z' => {
                let minutes = local.offset / 60;
                out.push_str(&format!("{}{}", if minutes < 0 { "-" } else { "+" }, minutes.abs()));
            }
            'b' => out.push_str(&MONTHS[usize::try_from(when.month0()).unwrap_or(0)][..3]),
            'B' => out.push_str(MONTHS[usize::try_from(when.month0()).unwrap_or(0)]),
            other => {
                return Err(Error::location(18536, format!("Invalid format character '%{other}' in format string")));
            }
        }
    }
    Ok(out)
}

/// `$dateAdd` : a number of units added to a date, months and years in the local calendar of the zone.
fn add_to_date(millis: i64, unit: &str, amount: i64, zone: &Zone) -> Result<i64> {
    let fixed = |multiplier: i64| -> Result<i64> {
        amount
            .checked_mul(multiplier)
            .and_then(|delta| millis.checked_add(delta))
            .ok_or_else(|| Error::location(5166406, "$dateAdd overflowed"))
    };
    match unit {
        "millisecond" => fixed(1),
        "second" => fixed(1000),
        "minute" => fixed(60_000),
        "hour" => fixed(3_600_000),
        "day" | "week" | "month" | "quarter" | "year" => {
            let local = local(millis, zone)?;
            let shifted = match unit {
                "day" => local.when.checked_add_signed(chrono::Duration::days(amount)),
                "week" => local.when.checked_add_signed(chrono::Duration::weeks(amount)),
                _ => {
                    let months = match unit {
                        "month" => amount,
                        "quarter" => amount.saturating_mul(3),
                        _ => amount.saturating_mul(12),
                    };
                    let months = i32::try_from(months).map_err(|_| Error::location(5166406, "$dateAdd overflowed"))?;
                    let total = local.when.year() * 12 + i32::try_from(local.when.month0()).unwrap_or(0) + months;
                    let (year, month0) = (total.div_euclid(12), u32::try_from(total.rem_euclid(12)).unwrap_or(0));
                    // The day is kept, or the last day of a shorter month.
                    let mut day = local.when.day();
                    loop {
                        if let Some(date) = chrono::NaiveDate::from_ymd_opt(year, month0 + 1, day) {
                            break Some(date.and_time(local.when.time()));
                        }
                        day -= 1;
                        if day == 0 {
                            break None;
                        }
                    }
                }
            }
            .ok_or_else(|| Error::location(5166406, "$dateAdd overflowed"))?;
            // Back to UTC : by the offset of the zone at the new local time.
            Ok(match zone {
                Zone::Utc => shifted.and_utc().timestamp_millis(),
                Zone::Offset(seconds) => shifted.and_utc().timestamp_millis() - i64::from(*seconds) * 1000,
                Zone::Named(tz) => match tz.from_local_datetime(&shifted) {
                    chrono::LocalResult::Single(when) | chrono::LocalResult::Ambiguous(when, _) => {
                        when.timestamp_millis()
                    }
                    chrono::LocalResult::None => shifted.and_utc().timestamp_millis() - i64::from(local.offset) * 1000,
                },
            })
        }
        other => Err(Error::location(5439015, format!("unknown time unit value: {other}"))),
    }
}

/// How a decimal is rounded to a place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Rounding {
    HalfEven,
    TowardZero,
    Floor,
    Ceiling,
}

/// A Decimal128 brought to an exponent (IEEE 754 `quantize`) : more digits are added as zeros, fewer are rounded.
fn quantize(value: number::Dec, exponent: i64, mode: Rounding) -> number::Dec {
    let number::DecKind::Finite { coefficient, exponent: current } = value.kind else { return value };
    let current = i64::from(current);
    let big = number::Big::of(coefficient);
    if current >= exponent {
        let widened = big.times_power_of_ten(usize::try_from(current - exponent).unwrap_or(0));
        return number::Dec::finite(value.negative, &widened, exponent);
    }
    let places = usize::try_from(exponent - current).unwrap_or(usize::MAX);
    let digits = big.digits();
    let (kept, dropped): (Vec<u8>, Vec<u8>) = if places >= digits.len() {
        (Vec::new(), [vec![0; places - digits.len()], digits].concat())
    } else {
        (digits[..digits.len() - places].to_vec(), digits[digits.len() - places..].to_vec())
    };
    let mut result = number::Big::zero();
    for digit in &kept {
        result = result.times_small(10).plus(&number::Big::of(u128::from(*digit)));
    }
    let any_dropped = dropped.iter().any(|digit| *digit != 0);
    let up = match mode {
        Rounding::TowardZero => false,
        Rounding::Floor => value.negative && any_dropped,
        Rounding::Ceiling => !value.negative && any_dropped,
        Rounding::HalfEven => {
            let first = dropped.first().copied().unwrap_or(0);
            let rest = dropped.iter().skip(1).any(|digit| *digit != 0);
            first > 5 || (first == 5 && (rest || result.last_digit() % 2 == 1))
        }
    };
    if up {
        result = result.plus(&number::Big::of(1));
    }
    number::Dec::finite(value.negative, &result, exponent)
}

/// Whether two values which may be missing are equal (for `$group` keys and `$addToSet`).
#[must_use]
pub fn same(left: Option<&Bson>, right: Option<&Bson>) -> bool {
    compare_maybe(left, right) == Ordering::Equal
}

#[cfg(test)]
#[allow(clippy::needless_pass_by_value, clippy::redundant_clone)]
mod tests {
    use bson::{bson, doc};

    use super::*;

    fn eval(expression: Bson, document: Bson) -> Result<Option<Bson>> {
        parse(&expression)?.evaluate(&document, &Variables::at(bson::DateTime::from_millis(0)))
    }

    fn value(expression: Bson, document: Bson) -> Option<Bson> {
        eval(expression, document).expect("a value")
    }

    fn code(expression: Bson, document: Bson) -> Option<i32> {
        eval(expression, document).expect_err("an error").code()
    }

    #[test]
    fn paths_and_variables() {
        let document = bson!({ "a": { "b": 2 }, "list": [{ "x": 1 }, { "y": 2 }, { "x": 3 }] });
        assert_eq!(value(bson!("$a.b"), document.clone()), Some(bson!(2)));
        assert_eq!(value(bson!("$list.x"), document.clone()), Some(bson!([1, 3])));
        assert_eq!(value(bson!("$missing"), document.clone()), None);
        assert_eq!(value(bson!("$$ROOT.a"), document.clone()), Some(bson!({ "b": 2 })));
        assert_eq!(value(bson!("$$REMOVE"), document.clone()), None);
        assert_eq!(
            value(bson!({ "$let": { "vars": { "x": 5 }, "in": { "$add": ["$$x", 1] } } }), document.clone()),
            Some(bson!(6))
        );
        assert_eq!(value(bson!({ "y": "$a.b", "z": "$missing" }), document.clone()), Some(bson!({ "y": 2 })));
        assert_eq!(value(bson!(["$missing", 1]), document), Some(bson!([null, 1])));
        assert_eq!(code(bson!("$$nothere"), bson!({})), Some(17276));
        assert!(parse(&bson!("$")).is_err());
    }

    #[test]
    fn arithmetic() {
        assert_eq!(value(bson!({ "$add": [1, 2] }), bson!({})), Some(bson!(3)));
        assert_eq!(value(bson!({ "$add": [1, 2.5] }), bson!({})), Some(bson!(3.5)));
        assert_eq!(value(bson!({ "$add": [i32::MAX, 1] }), bson!({})), Some(Bson::Int64(2_147_483_648)));
        assert_eq!(value(bson!({ "$add": [1, null] }), bson!({})), Some(Bson::Null));
        assert_eq!(value(bson!({ "$add": [1, "$missing"] }), bson!({})), Some(Bson::Null));
        assert_eq!(code(bson!({ "$add": [1, "$s"] }), bson!({ "s": "x" })), Some(14));
        assert_eq!(
            value(bson!({ "$add": [Bson::DateTime(bson::DateTime::from_millis(1000)), 500] }), bson!({})),
            Some(Bson::DateTime(bson::DateTime::from_millis(1500)))
        );
        assert_eq!(value(bson!({ "$subtract": [5, 7] }), bson!({})), Some(bson!(-2)));
        assert_eq!(
            value(
                bson!({ "$subtract": [Bson::DateTime(bson::DateTime::from_millis(1000)), Bson::DateTime(bson::DateTime::from_millis(400))] }),
                bson!({})
            ),
            Some(Bson::Int64(600))
        );
        assert_eq!(value(bson!({ "$multiply": [2, 3, 4] }), bson!({})), Some(bson!(24)));
        assert_eq!(value(bson!({ "$divide": [1, 4] }), bson!({})), Some(bson!(0.25)));
        assert_eq!(code(bson!({ "$divide": [1, "$z"] }), bson!({ "z": 0 })), Some(2));
        assert_eq!(value(bson!({ "$mod": [10, 3] }), bson!({})), Some(bson!(1)));
        assert_eq!(value(bson!({ "$floor": 2.7 }), bson!({})), Some(bson!(2.0)));
        assert_eq!(value(bson!({ "$floor": 7 }), bson!({})), Some(bson!(7)));
        assert_eq!(value(bson!({ "$abs": -3 }), bson!({})), Some(bson!(3)));
        assert_eq!(value(bson!({ "$round": [2.5] }), bson!({})), Some(bson!(2.0)));
        assert_eq!(value(bson!({ "$round": [3.5] }), bson!({})), Some(bson!(4.0)));
        assert_eq!(value(bson!({ "$round": [1234, -2] }), bson!({})), Some(bson!(1200)));
        assert_eq!(value(bson!({ "$trunc": [-2.7] }), bson!({})), Some(bson!(-2.0)));
        assert_eq!(value(bson!({ "$pow": [2, 10] }), bson!({})), Some(bson!(1024)));
        assert_eq!(value(bson!({ "$sqrt": 16 }), bson!({})), Some(bson!(4.0)));
    }

    #[test]
    fn comparisons_and_logic() {
        assert_eq!(value(bson!({ "$eq": ["$missing", null] }), bson!({})), Some(bson!(false)));
        assert_eq!(value(bson!({ "$lt": ["$missing", null] }), bson!({})), Some(bson!(true)));
        assert_eq!(value(bson!({ "$gt": ["a", 5] }), bson!({})), Some(bson!(true)), "a text is above every number");
        assert_eq!(value(bson!({ "$cmp": [1, 1.0] }), bson!({})), Some(bson!(0)));
        assert_eq!(value(bson!({ "$and": [1, "x", []] }), bson!({})), Some(bson!(true)));
        assert_eq!(value(bson!({ "$or": [0, null, false] }), bson!({})), Some(bson!(false)));
        assert_eq!(value(bson!({ "$not": [0] }), bson!({})), Some(bson!(true)));
        assert_eq!(value(bson!({ "$cond": [true, 1, 2] }), bson!({})), Some(bson!(1)));
        assert_eq!(value(bson!({ "$cond": { "if": "$missing", "then": 1, "else": 2 } }), bson!({})), Some(bson!(2)));
        assert_eq!(value(bson!({ "$ifNull": ["$missing", null, 3] }), bson!({})), Some(bson!(3)));
        assert_eq!(value(bson!({ "$ifNull": ["$a", 3] }), bson!({ "a": 0 })), Some(bson!(0)));
        assert_eq!(value(bson!({ "$in": [2, [1, 2.0]] }), bson!({})), Some(bson!(true)));
        assert_eq!(code(bson!({ "$in": [2, "$missing"] }), bson!({})), Some(40081));
        assert_eq!(
            value(
                bson!({ "$switch": { "branches": [{ "case": false, "then": 1 }, { "case": true, "then": 2 }] } }),
                bson!({})
            ),
            Some(bson!(2))
        );
        assert_eq!(code(bson!({ "$switch": { "branches": [{ "case": false, "then": 1 }] } }), bson!({})), Some(40066));
    }

    #[test]
    fn texts() {
        assert_eq!(value(bson!({ "$concat": ["a", "b"] }), bson!({})), Some(bson!("ab")));
        assert_eq!(value(bson!({ "$concat": ["a", "$missing"] }), bson!({})), Some(Bson::Null));
        assert_eq!(code(bson!({ "$concat": ["a", 1] }), bson!({})), Some(16702));
        assert_eq!(value(bson!({ "$substr": ["hello", 1, 3] }), bson!({})), Some(bson!("ell")));
        assert_eq!(value(bson!({ "$substr": ["hello", 1, -1] }), bson!({})), Some(bson!("ello")));
        assert_eq!(value(bson!({ "$substr": [12345, 0, 2] }), bson!({})), Some(bson!("12")));
        assert_eq!(value(bson!({ "$substrCP": ["héllo", 1, 2] }), bson!({})), Some(bson!("él")));
        assert_eq!(code(bson!({ "$substrBytes": ["é", 1, 1] }), bson!({})), Some(28656));
        assert_eq!(value(bson!({ "$toUpper": "abé" }), bson!({})), Some(bson!("ABé")));
        assert_eq!(value(bson!({ "$toLower": "$missing" }), bson!({})), Some(bson!("")));
        assert_eq!(value(bson!({ "$split": ["a,b", ","] }), bson!({})), Some(bson!(["a", "b"])));
        assert_eq!(value(bson!({ "$strLenCP": "héllo" }), bson!({})), Some(bson!(5)));
        assert_eq!(value(bson!({ "$trim": { "input": "  x  " } }), bson!({})), Some(bson!("x")));
        assert_eq!(value(bson!({ "$indexOfCP": ["héllo", "l"] }), bson!({})), Some(bson!(2)));
        assert_eq!(value(bson!({ "$indexOfBytes": ["héllo", "l"] }), bson!({})), Some(bson!(3)));
        assert_eq!(
            value(bson!({ "$regexMatch": { "input": "Abc", "regex": "^a", "options": "i" } }), bson!({})),
            Some(bson!(true))
        );
        assert_eq!(
            value(bson!({ "$regexFind": { "input": "x12y", "regex": "(\\d)(\\d)" } }), bson!({})),
            Some(bson!({ "match": "12", "idx": 1, "captures": ["1", "2"] }))
        );
        assert_eq!(
            value(bson!({ "$replaceAll": { "input": "aXbX", "find": "X", "replacement": "-" } }), bson!({})),
            Some(bson!("a-b-"))
        );
        assert_eq!(value(bson!({ "$strcasecmp": ["abc", "ABD"] }), bson!({})), Some(bson!(-1)));
    }

    #[test]
    fn lists_and_documents() {
        assert_eq!(value(bson!({ "$size": [[1, 2]] }), bson!({})), Some(bson!(2)));
        assert_eq!(code(bson!({ "$size": "$missing" }), bson!({})), Some(17124));
        assert_eq!(value(bson!({ "$arrayElemAt": [[1, 2, 3], -1] }), bson!({})), Some(bson!(3)));
        assert_eq!(value(bson!({ "$arrayElemAt": [[1, 2, 3], 5] }), bson!({})), None);
        assert_eq!(value(bson!({ "$first": [[1, 2]] }), bson!({})), Some(bson!(1)));
        assert_eq!(value(bson!({ "$concatArrays": [[1], [2, 3]] }), bson!({})), Some(bson!([1, 2, 3])));
        assert_eq!(value(bson!({ "$slice": [[1, 2, 3, 4], -2] }), bson!({})), Some(bson!([3, 4])));
        assert_eq!(value(bson!({ "$slice": [[1, 2, 3, 4], 1, 2] }), bson!({})), Some(bson!([2, 3])));
        assert_eq!(value(bson!({ "$range": [0, 6, 2] }), bson!({})), Some(bson!([0, 2, 4])));
        assert_eq!(
            value(bson!({ "$map": { "input": [1, 2], "as": "n", "in": { "$multiply": ["$$n", 10] } } }), bson!({})),
            Some(bson!([10, 20]))
        );
        assert_eq!(
            value(bson!({ "$filter": { "input": [1, 5, 9], "cond": { "$gt": ["$$this", 3] } } }), bson!({})),
            Some(bson!([5, 9]))
        );
        assert_eq!(
            value(
                bson!({ "$reduce": { "input": [1, 2, 3], "initialValue": 0, "in": { "$add": ["$$value", "$$this"] } } }),
                bson!({})
            ),
            Some(bson!(6))
        );
        assert_eq!(
            value(bson!({ "$mergeObjects": [{ "a": 1 }, null, { "a": 2, "b": 3 }] }), bson!({})),
            Some(bson!({ "a": 2, "b": 3 }))
        );
        assert_eq!(value(bson!({ "$objectToArray": { "a": 1 } }), bson!({})), Some(bson!([{ "k": "a", "v": 1 }])));
        assert_eq!(value(bson!({ "$arrayToObject": [[["a", 1]]] }), bson!({})), Some(bson!({ "a": 1 })));
        assert_eq!(value(bson!({ "$sum": [[1, 2, "x", 3.5]] }), bson!({})), Some(bson!(6.5)));
        assert_eq!(value(bson!({ "$sum": "$missing" }), bson!({})), Some(bson!(0)));
        assert_eq!(value(bson!({ "$max": [1, 5, 3] }), bson!({})), Some(bson!(5)));
        assert_eq!(value(bson!({ "$avg": [[]] }), bson!({})), Some(Bson::Null));
        assert_eq!(value(bson!({ "$setUnion": [[1, 2], [2, 3]] }), bson!({})), Some(bson!([1, 2, 3])));
        assert_eq!(value(bson!({ "$type": "$missing" }), bson!({})), Some(bson!("missing")));
        assert_eq!(value(bson!({ "$type": 1_i64 }), bson!({})), Some(bson!("long")));
        assert_eq!(value(bson!({ "$getField": "a.b" }), bson!({ "a.b": 7 })), Some(bson!(7)));
        assert_eq!(
            value(bson!({ "$sortArray": { "input": [3, 1, 2], "sortBy": -1 } }), bson!({})),
            Some(bson!([3, 2, 1]))
        );
    }

    #[test]
    fn conversions() {
        assert_eq!(value(bson!({ "$toLong": 1.9 }), bson!({})), Some(Bson::Int64(1)));
        assert_eq!(value(bson!({ "$toLong": "42" }), bson!({})), Some(Bson::Int64(42)));
        assert_eq!(value(bson!({ "$toLong": "$missing" }), bson!({})), Some(Bson::Null));
        assert_eq!(code(bson!({ "$toLong": "1.5" }), bson!({})), Some(241));
        assert_eq!(value(bson!({ "$toInt": true }), bson!({})), Some(bson!(1)));
        assert_eq!(code(bson!({ "$toInt": 3_000_000_000_i64 }), bson!({})), Some(241));
        assert_eq!(value(bson!({ "$toString": 2.5 }), bson!({})), Some(bson!("2.5")));
        assert_eq!(value(bson!({ "$toString": 7 }), bson!({})), Some(bson!("7")));
        assert_eq!(
            value(bson!({ "$toString": Bson::DateTime(bson::DateTime::from_millis(86_400_123)) }), bson!({})),
            Some(bson!("1970-01-02T00:00:00.123Z"))
        );
        assert_eq!(value(bson!({ "$toBool": "" }), bson!({})), Some(bson!(true)));
        assert_eq!(value(bson!({ "$toDouble": "1.5" }), bson!({})), Some(bson!(1.5)));
        assert_eq!(
            value(bson!({ "$toDate": "2020-01-02T03:04:05.006Z" }), bson!({})),
            Some(Bson::DateTime(bson::DateTime::from_millis(1_577_934_245_006)))
        );
        assert_eq!(
            value(bson!({ "$convert": { "input": "x", "to": "int", "onError": -1 } }), bson!({})),
            Some(bson!(-1))
        );
        assert_eq!(
            value(bson!({ "$convert": { "input": null, "to": "int", "onNull": 0 } }), bson!({})),
            Some(bson!(0))
        );
        assert_eq!(format_double_g(1_234_567.0), "1.23457e+06");
        assert_eq!(format_double_g(0.1), "0.1");
        assert_eq!(format_double_g(1.0 / 3.0), "0.333333");
        assert_eq!(format_double_g(1e-5), "1e-05");
        assert_eq!(format_double_g(100.0), "100");
    }

    #[test]
    fn dates() {
        // 2021-03-04T05:06:07.089Z, a Thursday.
        let date = Bson::DateTime(bson::DateTime::from_millis(1_614_834_367_089));
        let document = bson!({ "d": date });
        assert_eq!(
            value(bson!({ "$dateToString": { "date": "$d" } }), document.clone()),
            Some(bson!("2021-03-04T05:06:07.089Z"))
        );
        assert_eq!(
            value(
                bson!({ "$dateToString": { "date": "$d", "format": "%Y/%m/%d %H %j %w %u %U %V %G %z %Z %b %B %%", "timezone": "+05:30" } }),
                document.clone()
            ),
            Some(bson!("2021/03/04 10 063 5 4 09 09 2021 +0530 +330 Mar March %"))
        );
        assert_eq!(
            value(
                bson!({ "$dateToString": { "date": "$d", "format": "%H:%M", "timezone": "America/New_York" } }),
                document.clone()
            ),
            Some(bson!("00:06"))
        );
        assert_eq!(
            value(bson!({ "$dateToString": { "date": "$missing", "onNull": "none" } }), document.clone()),
            Some(bson!("none"))
        );
        assert_eq!(code(bson!({ "$dateToString": { "date": "$d", "format": "%Q" } }), document.clone()), Some(18536));
        assert_eq!(value(bson!({ "$hour": "$d" }), document.clone()), Some(bson!(5)));
        assert_eq!(
            value(bson!({ "$hour": { "date": "$d", "timezone": "Asia/Kolkata" } }), document.clone()),
            Some(bson!(10))
        );
        assert_eq!(value(bson!({ "$dayOfWeek": "$d" }), document.clone()), Some(bson!(5)));
        assert_eq!(value(bson!({ "$year": "$d" }), document.clone()), Some(bson!(2021)));
        assert_eq!(value(bson!({ "$millisecond": "$d" }), document.clone()), Some(bson!(89)));
        assert_eq!(code(bson!({ "$hour": "x" }), document.clone()), Some(16006));
        assert_eq!(value(bson!({ "$hour": "$missing" }), document.clone()), Some(Bson::Null));
        assert_eq!(
            value(bson!({ "$dateAdd": { "startDate": "$d", "unit": "month", "amount": 1 } }), document),
            Some(Bson::DateTime(bson::DateTime::from_millis(1_617_512_767_089)))
        );
    }

    #[test]
    fn what_is_not_run_or_known() {
        assert!(matches!(parse(&bson!({ "$function": {} })), Err(Error::Unsupported { .. })));
        assert_eq!(parse(&bson!({ "$nothing": 1 })).map_err(|error| error.code()).err(), Some(Some(168)));
        assert_eq!(parse(&bson!({ "$add": [1], "b": 2 })).map_err(|error| error.code()).err(), Some(Some(15983)));
        assert_eq!(parse(&bson!({ "$subtract": [1] })).map_err(|error| error.code()).err(), Some(Some(16020)));
    }

    #[test]
    fn now_is_the_time_given() {
        assert_eq!(value(bson!("$$NOW"), bson!({})), Some(Bson::DateTime(bson::DateTime::from_millis(0))));
        let _ = doc! {};
    }
}
