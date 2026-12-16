//! Query filters (`MatchExpressionParser`, `MatchExpression::matches`).
//!
//! A filter is parsed once ([`Filter::parse`]) and asked of documents ([`Filter::matches`]). The rules are
//! MongoDB's :
//!
//! - several operators on one field are separate conditions : `{ a: { $gt: 5, $lt: 10 } }` matches `{ a: [1, 20] }`
//!   (20 is above 5, 1 is below 10) ; `$elemMatch` asks them of one element ;
//! - a condition is met when one value the path reaches meets it ([`crate::path`]) ; `$ne`, `$nin`, `$not` and
//!   `$exists: false` are the negation of the whole condition ;
//! - comparisons only meet values of the same class of types (`{ a: { $gt: 5 } }` never matches a text) ; `null`
//!   matches a missing field ;
//! - an operator MongoDB does not know is refused in MongoDB's words ; one this crate does not run is refused as
//!   [`Error::Unsupported`].

use std::cmp::Ordering;

use bson::{Bson, Document};

use crate::expr::{self, Expression, Variables};
use crate::order::{canonical, compare, truthy};
use crate::path::{self, Leaf};
use crate::regex::Regex;
use crate::{Error, Result};

/// A parsed filter.
#[derive(Debug, Clone)]
pub struct Filter {
    pub(crate) root: Node,
}

/// A condition on a document.
#[derive(Debug, Clone)]
pub(crate) enum Node {
    /// Every condition.
    And(Vec<Node>),
    /// One of the conditions.
    Or(Vec<Node>),
    /// None of the conditions.
    Nor(Vec<Node>),
    /// Not the condition.
    Not(Box<Node>),
    /// A condition one value of a path meets.
    Path {
        /// The path, as it was written.
        path: String,
        /// Its parts.
        parts: Vec<String>,
        /// What a value meets.
        predicate: Predicate,
    },
    /// `$expr`.
    Expr(Box<Expression>),
    /// `$alwaysTrue`, `$alwaysFalse`, an empty `$all`.
    Constant(bool),
}

/// A condition on one value (MongoDB's `matchesSingleElement`). `None` is a missing value.
#[derive(Debug, Clone)]
pub(crate) enum Predicate {
    /// Equal (`$eq`, a value written as it is).
    Eq(Bson),
    /// A comparison.
    Compare(Comparison, Bson),
    /// `$in` : equal to a value, or a text matched by a pattern.
    In { values: Vec<Bson>, patterns: Vec<Regex> },
    /// `$exists: true`.
    Exists,
    /// `$type`.
    Type(Vec<TypeOf>),
    /// `$regex`.
    Regex(Regex),
    /// `$mod`.
    Mod { divisor: i64, remainder: i64 },
    /// `$size`.
    Size(usize),
    /// `$elemMatch` of conditions on an element itself (`{ $elemMatch: { $gt: 1 } }`).
    ElemMatchValue(Vec<Predicate>),
    /// `$elemMatch` of a filter on the documents of a list (`{ $elemMatch: { b: 1 } }`).
    ElemMatchObject(Box<Node>),
    /// `$bitsAllSet` and its kin.
    Bits(BitTest, Vec<u32>),
    /// Every condition, on the same element (inside `$elemMatch` and `$not`).
    And(Vec<Predicate>),
    /// Not the condition, on the same element.
    Not(Box<Predicate>),
}

/// A comparison operator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Comparison {
    Lt,
    Lte,
    Gt,
    Gte,
}

/// What `$type` asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TypeOf {
    /// One type, by its number.
    Number(i32),
    /// `"number"` : any number.
    AnyNumber,
}

/// The bit tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BitTest {
    AllSet,
    AnySet,
    AllClear,
    AnyClear,
}

impl Filter {
    /// Parses a filter.
    ///
    /// # Errors
    ///
    /// What MongoDB refuses in the filter, in its words ; what this crate does not run.
    pub fn parse(filter: &Document) -> Result<Self> {
        let nodes = parse_document(filter, 0)?;
        Ok(Self { root: and(nodes) })
    }

    /// A filter every document matches.
    #[must_use]
    pub fn everything() -> Self {
        Self { root: Node::And(Vec::new()) }
    }

    /// Whether the document matches.
    ///
    /// # Errors
    ///
    /// An expression of `$expr` which fails (a division by zero…).
    pub fn matches(&self, document: &Document) -> Result<bool> {
        self.root.matches(document, &Variables::default())
    }

    /// [`Filter::matches`], with the variables of a pipeline (`$$NOW`, the `let` of a `$lookup`).
    ///
    /// # Errors
    ///
    /// An expression of `$expr` which fails.
    pub fn matches_with(&self, document: &Document, variables: &Variables) -> Result<bool> {
        self.root.matches(document, variables)
    }

    /// Whether the filter is the empty one, which every document matches.
    #[must_use]
    pub fn is_everything(&self) -> bool {
        matches!(&self.root, Node::And(nodes) if nodes.is_empty())
    }

    /// The place in the list at `list_path` of the first element the filter matches by itself : the element MongoDB's
    /// positional operator (`list.$.field` in an update) stands for. Each element is tried as the only one of its
    /// list ; `None` when no element matches so, when the path is no list, or when the filter needs no element of
    /// the list (`{_id: 1}`, `{"list.x": {$ne: 1}}` : MongoDB finds no match for the operator either).
    ///
    /// # Errors
    ///
    /// An expression of `$expr` which fails.
    pub fn positional_index(&self, document: &Document, list_path: &str) -> Result<Option<usize>> {
        let Some(Bson::Array(items)) = value_at(document, list_path) else { return Ok(None) };
        let mut empty = document.clone();
        if !replace_at(&mut empty, list_path, Bson::Array(Vec::new())) || self.matches(&empty)? {
            return Ok(None);
        }
        for (index, item) in items.iter().enumerate() {
            let mut probe = document.clone();
            if !replace_at(&mut probe, list_path, Bson::Array(vec![item.clone()])) {
                return Ok(None);
            }
            if self.matches(&probe)? {
                return Ok(Some(index));
            }
        }
        Ok(None)
    }
}

/// The value at a dotted path through documents (not through lists).
fn value_at<'a>(document: &'a Document, path: &str) -> Option<&'a Bson> {
    let mut parts = path.split('.');
    let mut current = document.get(parts.next()?)?;
    for part in parts {
        current = match current {
            Bson::Document(inner) => inner.get(part)?,
            _ => return None,
        };
    }
    Some(current)
}

/// Puts a value at a dotted path through documents which is there already ; false when it is not.
fn replace_at(document: &mut Document, path: &str, value: Bson) -> bool {
    match path.split_once('.') {
        None => match document.get_mut(path) {
            Some(slot) => {
                *slot = value;
                true
            }
            None => false,
        },
        Some((first, rest)) => match document.get_mut(first) {
            Some(Bson::Document(inner)) => replace_at(inner, rest, value),
            _ => false,
        },
    }
}

/// One condition, or all of them.
fn and(mut nodes: Vec<Node>) -> Node {
    if nodes.len() == 1 { nodes.remove(0) } else { Node::And(nodes) }
}

/// How deep filters may nest, as MongoDB allows (100 levels).
const MOST_DEPTH: usize = 100;

fn parse_document(filter: &Document, depth: usize) -> Result<Vec<Node>> {
    if depth > MOST_DEPTH {
        return Err(Error::bad_value(format!("exceeded maximum query tree depth of {MOST_DEPTH}")));
    }
    let mut nodes = Vec::with_capacity(filter.len());
    for (name, value) in filter {
        if let Some(operator) = name.strip_prefix('$') {
            match operator {
                "and" | "or" | "nor" => {
                    let Bson::Array(entries) = value else {
                        return Err(Error::bad_value(format!("${operator} must be an array")));
                    };
                    if entries.is_empty() {
                        return Err(Error::bad_value("$and/$or/$nor must be a nonempty array"));
                    }
                    let mut children = Vec::with_capacity(entries.len());
                    for entry in entries {
                        let Bson::Document(entry) = entry else {
                            return Err(Error::bad_value("$or/$and/$nor entries need to be full objects"));
                        };
                        children.push(and(parse_document(entry, depth + 1)?));
                    }
                    nodes.push(match operator {
                        "and" => Node::And(children),
                        "or" => Node::Or(children),
                        _ => Node::Nor(children),
                    });
                }
                "expr" => nodes.push(Node::Expr(Box::new(expr::parse(value)?))),
                "comment" => {}
                "alwaysTrue" | "alwaysFalse" => {
                    if !matches!(crate::number::Number::of(value), Some(number) if crate::number::compare(number, crate::number::Number::Int(1)) == Ordering::Equal)
                    {
                        return Err(Error::failed_to_parse(format!("${operator} must be an integer value of 1")));
                    }
                    nodes.push(Node::Constant(operator == "alwaysTrue"));
                }
                "where" | "text" | "jsonSchema" | "sampleRate" | "atomic" | "isolated" | "_internalSchemaRootDocEq" => {
                    return Err(Error::unsupported("query operator", name.clone()));
                }
                _ => {
                    return Err(Error::bad_value(format!(
                        "unknown top level operator: {name}. If you have a field name that starts with a '$' symbol, consider using $getField or $setField."
                    )));
                }
            }
            continue;
        }
        nodes.extend(parse_field(name, value, depth)?);
    }
    Ok(nodes)
}

/// Whether a value is a document of operators (its first name starts with `$`, and it is no DBRef).
fn is_operator_document(value: &Bson) -> Option<&Document> {
    let Bson::Document(document) = value else { return None };
    let (first, _) = document.iter().next()?;
    (first.starts_with('$') && !matches!(first.as_str(), "$ref" | "$id" | "$db")).then_some(document)
}

/// The conditions of one field.
fn parse_field(path: &str, value: &Bson, depth: usize) -> Result<Vec<Node>> {
    if let Some(operators) = is_operator_document(value) {
        return parse_operators(path, operators, depth);
    }
    let predicate = match value {
        Bson::RegularExpression(regex) => Predicate::Regex(Regex::new(regex.pattern.as_str(), regex.options.as_str())?),
        other => {
            refuse_undefined(other)?;
            Predicate::Eq(other.clone())
        }
    };
    Ok(vec![path_node(path, predicate)])
}

fn path_node(path: &str, predicate: Predicate) -> Node {
    Node::Path { path: path.to_owned(), parts: path.split('.').map(str::to_owned).collect(), predicate }
}

fn refuse_undefined(value: &Bson) -> Result<()> {
    if matches!(value, Bson::Undefined) {
        return Err(Error::bad_value("cannot compare to undefined"));
    }
    Ok(())
}

/// The conditions of the operators of one field : each is a condition of its own.
fn parse_operators(path: &str, operators: &Document, depth: usize) -> Result<Vec<Node>> {
    let mut nodes = Vec::with_capacity(operators.len());
    for (operator, argument) in operators {
        match operator.as_str() {
            "$ne" => {
                if matches!(argument, Bson::RegularExpression(_)) {
                    return Err(Error::bad_value("Can't have regex as arg to $ne."));
                }
                nodes
                    .push(Node::Not(Box::new(path_node(path, parse_predicate(operator, argument, operators, depth)?))));
            }
            "$nin" => {
                let predicate = parse_in(argument, "$nin")?;
                nodes.push(Node::Not(Box::new(path_node(path, predicate))));
            }
            "$exists" => {
                let node = path_node(path, Predicate::Exists);
                nodes.push(if truthy(Some(argument)) { node } else { Node::Not(Box::new(node)) });
            }
            "$not" => {
                let inner = match argument {
                    Bson::RegularExpression(regex) => {
                        vec![path_node(
                            path,
                            Predicate::Regex(Regex::new(regex.pattern.as_str(), regex.options.as_str())?),
                        )]
                    }
                    Bson::Document(inner) => {
                        if inner.is_empty() {
                            return Err(Error::bad_value("$not cannot be empty"));
                        }
                        if is_operator_document(argument).is_none() {
                            return Err(Error::bad_value("$not needs a regex or a document"));
                        }
                        parse_operators(path, inner, depth + 1)?
                    }
                    _ => return Err(Error::bad_value("$not needs a regex or a document")),
                };
                nodes.push(Node::Not(Box::new(and(inner))));
            }
            "$all" => {
                let Bson::Array(items) = argument else {
                    return Err(Error::bad_value("$all needs an array"));
                };
                if items.is_empty() {
                    nodes.push(Node::Constant(false));
                    continue;
                }
                let elem_matches = items.iter().filter(|item| {
                    matches!(item, Bson::Document(document) if document.keys().next().is_some_and(|key| key == "$elemMatch"))
                });
                let count = elem_matches.count();
                if count > 0 && count != items.len() {
                    return Err(Error::bad_value("$all/$elemMatch has to be consistent"));
                }
                let mut all = Vec::with_capacity(items.len());
                for item in items {
                    if count > 0 {
                        let Bson::Document(document) = item else { continue };
                        let inner = document.get("$elemMatch").unwrap_or(&Bson::Null);
                        all.push(path_node(path, parse_predicate("$elemMatch", inner, document, depth)?));
                        continue;
                    }
                    all.push(path_node(
                        path,
                        match item {
                            Bson::RegularExpression(regex) => {
                                Predicate::Regex(Regex::new(regex.pattern.as_str(), regex.options.as_str())?)
                            }
                            Bson::Document(document)
                                if document.keys().next().is_some_and(|key| key.starts_with('$')) =>
                            {
                                return Err(Error::bad_value("no $ expressions in $all"));
                            }
                            other => {
                                refuse_undefined(other)?;
                                Predicate::Eq(other.clone())
                            }
                        },
                    ));
                }
                nodes.push(Node::And(all));
            }
            "$options" => {
                if !operators.contains_key("$regex") {
                    return Err(Error::bad_value("$options needs a $regex"));
                }
            }
            _ => nodes.push(path_node(path, parse_predicate(operator, argument, operators, depth)?)),
        }
    }
    Ok(nodes)
}

/// The condition of one operator, on one value.
fn parse_predicate(operator: &str, argument: &Bson, siblings: &Document, depth: usize) -> Result<Predicate> {
    Ok(match operator {
        "$eq" | "$ne" => {
            refuse_undefined(argument)?;
            Predicate::Eq(argument.clone())
        }
        "$lt" | "$lte" | "$gt" | "$gte" => {
            if matches!(argument, Bson::RegularExpression(_)) {
                return Err(Error::bad_value(format!("Can't have RegEx as arg to predicate over field '{operator}'.")));
            }
            refuse_undefined(argument)?;
            let comparison = match operator {
                "$lt" => Comparison::Lt,
                "$lte" => Comparison::Lte,
                "$gt" => Comparison::Gt,
                _ => Comparison::Gte,
            };
            Predicate::Compare(comparison, argument.clone())
        }
        "$in" => parse_in(argument, "$in")?,
        "$exists" => {
            if truthy(Some(argument)) {
                Predicate::Exists
            } else {
                Predicate::Not(Box::new(Predicate::Exists))
            }
        }
        "$type" => Predicate::Type(parse_types(argument)?),
        "$regex" => {
            let options = siblings.get("$options");
            let (pattern, mut flags) = match argument {
                Bson::String(pattern) => (pattern.clone(), String::new()),
                Bson::RegularExpression(regex) => {
                    (regex.pattern.as_str().to_owned(), regex.options.as_str().to_owned())
                }
                _ => return Err(Error::bad_value("$regex has to be a string")),
            };
            if let Some(options) = options {
                let Bson::String(options) = options else {
                    return Err(Error::bad_value("$options has to be a string"));
                };
                if !flags.is_empty() && !options.is_empty() {
                    return Err(Error::bad_value("options set in both $regex and $options"));
                }
                if flags.is_empty() {
                    flags = options.clone();
                }
            }
            Predicate::Regex(Regex::new(&pattern, &flags)?)
        }
        "$mod" => parse_mod(argument)?,
        "$size" => {
            let size = match argument {
                Bson::Int32(size) => i64::from(*size),
                Bson::Int64(size) => *size,
                Bson::Double(size) => {
                    if size.fract() != 0.0 || !size.is_finite() {
                        return Err(Error::bad_value("$size must be a whole number"));
                    }
                    crate::number::f64_to_i64(*size).unwrap_or(-1)
                }
                Bson::Decimal128(_) => {
                    let number =
                        crate::number::Number::of(argument).ok_or_else(|| Error::bad_value("$size needs a number"))?;
                    if !number.is_integral() {
                        return Err(Error::bad_value("$size must be a whole number"));
                    }
                    number.truncated_long().unwrap_or(-1)
                }
                _ => return Err(Error::bad_value("$size needs a number")),
            };
            if size < 0 {
                return Err(Error::bad_value("$size may not be negative"));
            }
            Predicate::Size(usize::try_from(size).unwrap_or(usize::MAX))
        }
        "$elemMatch" => {
            let Bson::Document(inner) = argument else {
                return Err(Error::bad_value("$elemMatch needs an Object"));
            };
            let value_form = inner.keys().next().is_some_and(|first| {
                first.starts_with('$')
                    && !matches!(
                        first.as_str(),
                        "$and"
                            | "$or"
                            | "$nor"
                            | "$expr"
                            | "$where"
                            | "$text"
                            | "$comment"
                            | "$jsonSchema"
                            | "$alwaysTrue"
                            | "$alwaysFalse"
                    )
            });
            if value_form {
                let mut predicates = Vec::with_capacity(inner.len());
                for (operator, argument) in inner {
                    predicates.push(single_predicate(operator, argument, inner, depth + 1)?);
                }
                Predicate::ElemMatchValue(predicates)
            } else {
                if inner.contains_key("$where") {
                    return Err(Error::bad_value("$elemMatch cannot contain $where expression"));
                }
                Predicate::ElemMatchObject(Box::new(and(parse_document(inner, depth + 1)?)))
            }
        }
        "$bitsAllSet" | "$bitsAnySet" | "$bitsAllClear" | "$bitsAnyClear" => {
            let test = match operator {
                "$bitsAllSet" => BitTest::AllSet,
                "$bitsAnySet" => BitTest::AnySet,
                "$bitsAllClear" => BitTest::AllClear,
                _ => BitTest::AnyClear,
            };
            Predicate::Bits(test, parse_bit_positions(operator, argument)?)
        }
        "$geoWithin" | "$geoIntersects" | "$near" | "$nearSphere" | "$within" | "$geoNear" | "$text" | "$where" => {
            return Err(Error::unsupported("query operator", operator));
        }
        _ if operator.starts_with("$_internal") => return Err(Error::unsupported("query operator", operator)),
        _ => return Err(Error::bad_value(format!("unknown operator: {operator}"))),
    })
}

/// A condition of `$elemMatch` on an element itself : the operators of a field, `$not` and the negations taken
/// on the same element.
fn single_predicate(operator: &str, argument: &Bson, siblings: &Document, depth: usize) -> Result<Predicate> {
    Ok(match operator {
        "$ne" => {
            if matches!(argument, Bson::RegularExpression(_)) {
                return Err(Error::bad_value("Can't have regex as arg to $ne."));
            }
            Predicate::Not(Box::new(parse_predicate("$eq", argument, siblings, depth)?))
        }
        "$nin" => Predicate::Not(Box::new(parse_in(argument, "$nin")?)),
        "$not" => match argument {
            Bson::RegularExpression(regex) => {
                Predicate::Not(Box::new(Predicate::Regex(Regex::new(regex.pattern.as_str(), regex.options.as_str())?)))
            }
            Bson::Document(inner) if !inner.is_empty() && is_operator_document(argument).is_some() => {
                let mut predicates = Vec::with_capacity(inner.len());
                for (operator, argument) in inner {
                    if operator == "$options" {
                        continue;
                    }
                    predicates.push(single_predicate(operator, argument, inner, depth + 1)?);
                }
                Predicate::Not(Box::new(Predicate::And(predicates)))
            }
            Bson::Document(inner) if inner.is_empty() => return Err(Error::bad_value("$not cannot be empty")),
            _ => return Err(Error::bad_value("$not needs a regex or a document")),
        },
        "$all" => {
            let Bson::Array(items) = argument else { return Err(Error::bad_value("$all needs an array")) };
            if items.is_empty() {
                return Ok(Predicate::Not(Box::new(Predicate::And(Vec::new()))));
            }
            let mut all = Vec::with_capacity(items.len());
            for item in items {
                all.push(match item {
                    Bson::RegularExpression(regex) => {
                        Predicate::Regex(Regex::new(regex.pattern.as_str(), regex.options.as_str())?)
                    }
                    other => Predicate::Eq(other.clone()),
                });
            }
            Predicate::And(all)
        }
        "$options" => {
            if !siblings.contains_key("$regex") {
                return Err(Error::bad_value("$options needs a $regex"));
            }
            Predicate::And(Vec::new())
        }
        _ => parse_predicate(operator, argument, siblings, depth)?,
    })
}

fn parse_in(argument: &Bson, operator: &str) -> Result<Predicate> {
    let Bson::Array(items) = argument else {
        return Err(Error::bad_value(format!("{operator} needs an array")));
    };
    let mut values = Vec::with_capacity(items.len());
    let mut patterns = Vec::new();
    for item in items {
        match item {
            Bson::RegularExpression(regex) => {
                patterns.push(Regex::new(regex.pattern.as_str(), regex.options.as_str())?);
            }
            Bson::Document(document)
                if document
                    .keys()
                    .next()
                    .is_some_and(|key| key.starts_with('$') && !matches!(key.as_str(), "$ref" | "$id" | "$db")) =>
            {
                return Err(Error::bad_value("cannot nest $ under $in"));
            }
            other => {
                refuse_undefined(other)?;
                values.push(other.clone());
            }
        }
    }
    Ok(Predicate::In { values, patterns })
}

fn parse_mod(argument: &Bson) -> Result<Predicate> {
    let Bson::Array(items) = argument else {
        return Err(Error::bad_value("malformed mod, needs to be an array"));
    };
    if items.len() < 2 {
        return Err(Error::bad_value("malformed mod, not enough elements"));
    }
    if items.len() > 2 {
        return Err(Error::bad_value("malformed mod, too many elements"));
    }
    let read = |value: &Bson, what: &str| -> Result<i64> {
        let number = crate::number::Number::of(value)
            .ok_or_else(|| Error::bad_value(format!("malformed mod, {what} not a number")))?;
        if number.is_nan() || !number.to_f64().is_finite() {
            return Err(Error::bad_value(format!(
                "malformed mod, {what} value is invalid :: caused by :: {}",
                number.to_f64()
            )));
        }
        // Cut toward zero ; what does not fit an Int64 is refused.
        number.truncated_long().ok_or_else(|| Error::bad_value(format!("malformed mod, {what} value is invalid")))
    };
    let divisor = read(&items[0], "divisor")?;
    let remainder = read(&items[1], "remainder")?;
    if divisor == 0 {
        return Err(Error::bad_value("divisor cannot be 0"));
    }
    Ok(Predicate::Mod { divisor, remainder })
}

/// The types `$type` asks for : a number, a name, or a list of them.
pub(crate) fn parse_types(argument: &Bson) -> Result<Vec<TypeOf>> {
    let mut types = Vec::new();
    let items: Vec<&Bson> = match argument {
        Bson::Array(items) => items.iter().collect(),
        other => vec![other],
    };
    for item in items {
        types.push(match item {
            Bson::String(name) => match name.as_str() {
                "number" => TypeOf::AnyNumber,
                other => TypeOf::Number(
                    type_number_of_name(other)
                        .ok_or_else(|| Error::bad_value(format!("Unknown type name alias: {other}")))?,
                ),
            },
            other => {
                let number = crate::number::Number::of(other)
                    .ok_or_else(|| Error::type_mismatch("type must be represented as a number or a string"))?;
                if !number.is_integral() {
                    return Err(Error::bad_value(format!("Invalid numerical type code: {}", number.to_f64())));
                }
                let code = number.truncated_long().unwrap_or(0);
                if !matches!(code, -1 | 1..=19 | 127) {
                    return Err(Error::bad_value(format!("Invalid numerical type code: {code}")));
                }
                TypeOf::Number(i32::try_from(code).unwrap_or(0))
            }
        });
    }
    if types.is_empty() && matches!(argument, Bson::Array(_)) {
        return Err(Error::failed_to_parse("$type must match at least one type"));
    }
    Ok(types)
}

/// The number of a type from its alias.
#[must_use]
pub fn type_number_of_name(name: &str) -> Option<i32> {
    Some(match name {
        "double" => 1,
        "string" => 2,
        "object" => 3,
        "array" => 4,
        "binData" => 5,
        "undefined" => 6,
        "objectId" => 7,
        "bool" => 8,
        "date" => 9,
        "null" => 10,
        "regex" => 11,
        "dbPointer" => 12,
        "javascript" => 13,
        "symbol" => 14,
        "javascriptWithScope" => 15,
        "int" => 16,
        "timestamp" => 17,
        "long" => 18,
        "decimal" => 19,
        "minKey" => -1,
        "maxKey" => 127,
        _ => return None,
    })
}

fn parse_bit_positions(operator: &str, argument: &Bson) -> Result<Vec<u32>> {
    match argument {
        Bson::Array(items) => items
            .iter()
            .map(|item| {
                let number = crate::number::Number::of(item)
                    .ok_or_else(|| Error::bad_value(format!("bit positions must be an integer but got: {item}")))?;
                let position = number.truncated_long().filter(|_| number.is_integral());
                match position {
                    Some(position) if position >= 0 => Ok(u32::try_from(position).unwrap_or(u32::MAX)),
                    _ => Err(Error::bad_value(format!("bit positions must be >= 0 but got: {item}"))),
                }
            })
            .collect(),
        Bson::Binary(binary) => {
            let mut positions = Vec::new();
            for (byte_at, byte) in binary.bytes.iter().enumerate() {
                for bit in 0..8 {
                    if byte & (1 << bit) != 0 {
                        positions.push(u32::try_from(byte_at * 8 + bit).unwrap_or(u32::MAX));
                    }
                }
            }
            Ok(positions)
        }
        other => {
            let number = crate::number::Number::of(other).ok_or_else(|| {
                Error::bad_value(format!("{operator} takes an Array, a number, or a BinData but received: {other}"))
            })?;
            let mask = number
                .truncated_long()
                .filter(|mask| number.is_integral() && *mask >= 0)
                .ok_or_else(|| Error::bad_value(format!("{operator} must be a non-negative integer bitmask")))?;
            Ok((0..63).filter(|bit| mask & (1_i64 << bit) != 0).collect())
        }
    }
}

// ───────────────────────────────────────────── matching ─────────────────────────────────────────────

impl Node {
    pub(crate) fn matches(&self, document: &Document, variables: &Variables) -> Result<bool> {
        Ok(match self {
            Self::And(nodes) => {
                for node in nodes {
                    if !node.matches(document, variables)? {
                        return Ok(false);
                    }
                }
                true
            }
            Self::Or(nodes) => {
                for node in nodes {
                    if node.matches(document, variables)? {
                        return Ok(true);
                    }
                }
                false
            }
            Self::Nor(nodes) => {
                for node in nodes {
                    if node.matches(document, variables)? {
                        return Ok(false);
                    }
                }
                true
            }
            Self::Not(node) => !node.matches(document, variables)?,
            Self::Path { parts, predicate, .. } => {
                let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
                let mut reached = Vec::new();
                path::walk(document, &parts, predicate.leaf(), &mut reached);
                for value in reached {
                    if predicate.single(value)? {
                        return Ok(true);
                    }
                }
                false
            }
            Self::Expr(expression) => {
                let root = Bson::Document(document.clone());
                truthy(expression.evaluate(&root, variables)?.as_ref())
            }
            Self::Constant(value) => *value,
        })
    }
}

impl Predicate {
    /// How the path of this condition gives a list at its end.
    fn leaf(&self) -> Leaf {
        match self {
            Self::Size(_) | Self::ElemMatchValue(_) | Self::ElemMatchObject(_) => Leaf::Whole,
            _ => Leaf::Expand,
        }
    }

    /// Whether one value meets the condition (`None` : a missing value).
    pub(crate) fn single(&self, value: Option<&Bson>) -> Result<bool> {
        Ok(match self {
            Self::Eq(wanted) => compare_single(value, wanted, Comparison::Lte, true),
            Self::Compare(comparison, wanted) => compare_single(value, wanted, *comparison, false),
            Self::In { values, patterns } => {
                values.iter().any(|wanted| compare_single(value, wanted, Comparison::Lte, true))
                    || patterns.iter().any(|pattern| regex_single(pattern, value))
            }
            Self::Exists => value.is_some(),
            Self::Type(types) => value.is_some_and(|value| {
                types.iter().any(|wanted| match wanted {
                    TypeOf::AnyNumber => crate::number::Number::of(value).is_some(),
                    TypeOf::Number(number) => crate::order::type_number(value) == *number,
                })
            }),
            Self::Regex(pattern) => regex_single(pattern, value),
            Self::Mod { divisor, remainder } => {
                let Some(number) = value.and_then(crate::number::Number::of) else { return Ok(false) };
                if number.is_nan() || !number.to_f64().is_finite() {
                    return Ok(false);
                }
                let Some(whole) = number.truncated_long() else { return Ok(false) };
                let modulo = if *divisor == -1 { 0 } else { whole % divisor };
                modulo == *remainder
            }
            Self::Size(size) => matches!(value, Some(Bson::Array(items)) if items.len() == *size),
            Self::ElemMatchValue(predicates) => {
                let Some(Bson::Array(items)) = value else { return Ok(false) };
                for item in items {
                    let mut all = true;
                    for predicate in predicates {
                        if !predicate.single(Some(item))? {
                            all = false;
                            break;
                        }
                    }
                    if all {
                        return Ok(true);
                    }
                }
                false
            }
            Self::ElemMatchObject(filter) => {
                let Some(Bson::Array(items)) = value else { return Ok(false) };
                for item in items {
                    let matched = match item {
                        Bson::Document(inner) => filter.matches(inner, &Variables::default())?,
                        Bson::Array(nested) => filter.matches(&list_as_document(nested), &Variables::default())?,
                        _ => false,
                    };
                    if matched {
                        return Ok(true);
                    }
                }
                false
            }
            Self::Bits(test, positions) => bits_single(*test, positions, value),
            Self::And(predicates) => {
                for predicate in predicates {
                    if !predicate.single(value)? {
                        return Ok(false);
                    }
                }
                true
            }
            Self::Not(predicate) => !predicate.single(value)?,
        })
    }
}

/// A list seen as a document whose names are the places ("0", "1"…).
#[must_use]
pub(crate) fn list_as_document(items: &[Bson]) -> Document {
    items.iter().enumerate().map(|(at, item)| (at.to_string(), item.clone())).collect()
}

/// MongoDB's `ComparisonMatchExpressionBase::compare` of one value with the value of a condition. `equality` : the
/// condition is an equality (`Lte` is then unused).
fn compare_single(value: Option<&Bson>, wanted: &Bson, comparison: Comparison, equality: bool) -> bool {
    let value_class = value.map_or(crate::order::MISSING, canonical);
    let wanted_class = canonical(wanted);
    if value_class != wanted_class {
        // A missing value and null are the same here (but `undefined` is no null since MongoDB 8.0).
        if value.is_none() && matches!(wanted, Bson::Null) {
            return equality || matches!(comparison, Comparison::Lte | Comparison::Gte);
        }
        return match wanted {
            Bson::MaxKey if !equality => matches!(comparison, Comparison::Lt | Comparison::Lte),
            Bson::MinKey if !equality => matches!(comparison, Comparison::Gt | Comparison::Gte),
            _ => false,
        };
    }
    let Some(value) = value else { return false };
    // NaN equals NaN and compares to nothing else.
    let value_nan = crate::number::Number::of(value).is_some_and(crate::number::Number::is_nan);
    let wanted_nan = crate::number::Number::of(wanted).is_some_and(crate::number::Number::is_nan);
    if value_nan || wanted_nan {
        let both = value_nan && wanted_nan;
        return if equality { both } else { matches!(comparison, Comparison::Lte | Comparison::Gte) && both };
    }
    let order = compare(value, wanted);
    if equality {
        return order == Ordering::Equal;
    }
    match comparison {
        Comparison::Lt => order == Ordering::Less,
        Comparison::Lte => order != Ordering::Greater,
        Comparison::Gt => order == Ordering::Greater,
        Comparison::Gte => order != Ordering::Less,
    }
}

fn regex_single(pattern: &Regex, value: Option<&Bson>) -> bool {
    match value {
        Some(Bson::String(text) | Bson::Symbol(text)) => pattern.is_match(text),
        Some(Bson::RegularExpression(regex)) => {
            regex.pattern.as_str() == pattern.pattern && regex.options.as_str() == pattern.options
        }
        _ => false,
    }
}

fn bits_single(test: BitTest, positions: &[u32], value: Option<&Bson>) -> bool {
    let is_set: Box<dyn Fn(u32) -> bool> = match value {
        Some(Bson::Binary(binary)) => {
            let bytes = binary.bytes.clone();
            Box::new(move |bit: u32| {
                let byte = usize::try_from(bit / 8).unwrap_or(usize::MAX);
                bytes.get(byte).is_some_and(|byte| byte & (1 << (bit % 8)) != 0)
            })
        }
        Some(other) => {
            let Some(number) = crate::number::Number::of(other) else { return false };
            if !number.is_integral() {
                return false;
            }
            let Some(whole) = number.truncated_long() else { return false };
            // A Double must fit an Int64 exactly.
            if let crate::number::Number::Double(double) = number
                && !(-9.223_372_036_854_776e18..9.223_372_036_854_776e18).contains(&double)
            {
                return false;
            }
            Box::new(move |bit: u32| if bit >= 64 { whole < 0 } else { whole & (1_i64 << bit) != 0 })
        }
        None => return false,
    };
    match test {
        BitTest::AllSet => positions.iter().all(|bit| is_set(*bit)),
        BitTest::AnySet => positions.iter().any(|bit| is_set(*bit)),
        BitTest::AllClear => positions.iter().all(|bit| !is_set(*bit)),
        BitTest::AnyClear => positions.iter().any(|bit| !is_set(*bit)),
    }
}

// ───────────────────────────────────────────── equalities of an upsert ─────────────────────────────────────────────

/// The fields an upsert takes from its filter (`extractFullEqualityMatches`) : every equality of the top level and
/// of `$and`, in the order of their paths.
///
/// # Errors
///
/// A path which is matched twice, or one of them the prefix of another (`a` and `a.b`) (54, NotSingleValueField).
pub fn equalities(filter: &Document) -> Result<Vec<(String, Bson)>> {
    let mut found: Vec<(String, Bson)> = Vec::new();
    collect_equalities(filter, &mut found)?;
    found.sort_by(|left, right| left.0.cmp(&right.0));
    for pair in found.windows(2) {
        let (first, second) = (&pair[0].0, &pair[1].0);
        if first == second || second.starts_with(&format!("{first}.")) {
            return Err(Error::refused(
                54,
                "NotSingleValueField",
                format!("cannot infer query fields to set, path '{first}' is matched twice"),
            ));
        }
    }
    Ok(found)
}

fn collect_equalities(filter: &Document, found: &mut Vec<(String, Bson)>) -> Result<()> {
    for (name, value) in filter {
        if name == "$and" {
            if let Bson::Array(entries) = value {
                for entry in entries {
                    if let Bson::Document(entry) = entry {
                        collect_equalities(entry, found)?;
                    }
                }
            }
            continue;
        }
        if name.starts_with('$') {
            continue;
        }
        match value {
            Bson::RegularExpression(_) => {}
            Bson::Document(operators) if is_operator_document(value).is_some() => {
                if let Some(wanted) = operators.get("$eq") {
                    found.push((name.clone(), wanted.clone()));
                }
            }
            other => found.push((name.clone(), other.clone())),
        }
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::needless_pass_by_value, clippy::redundant_clone)]
mod tests {
    use bson::{Regex as BsonRegex, bson, doc};

    use super::*;

    fn regex(pattern: &str, options: &str) -> Bson {
        Bson::RegularExpression(BsonRegex {
            pattern: pattern.try_into().expect("a pattern"),
            options: options.try_into().expect("options"),
        })
    }

    fn matches(filter: Document, document: Document) -> bool {
        Filter::parse(&filter).expect("a filter").matches(&document).expect("an answer")
    }

    fn refused(filter: Document) -> String {
        Filter::parse(&filter).expect_err("refused").to_string()
    }

    #[test]
    fn equality_meets_a_value_an_element_or_the_whole_list() {
        assert!(matches(doc! { "a": 1 }, doc! { "a": 1.0 }));
        assert!(matches(doc! { "a": 1 }, doc! { "a": [3, 1] }));
        assert!(matches(doc! { "a": [3, 1] }, doc! { "a": [3, 1] }));
        assert!(matches(doc! { "a": [1] }, doc! { "a": [[1], 2] }));
        assert!(!matches(doc! { "a": [1, 3] }, doc! { "a": [3, 1] }));
        assert!(matches(doc! { "a.b": 2 }, doc! { "a": [{ "b": 1 }, { "b": 2 }] }));
        assert!(
            !matches(doc! { "a": { "b": 1, "c": 2 } }, doc! { "a": { "c": 2, "b": 1 } }),
            "the order of the names counts"
        );
        assert!(matches(doc! { "a": { "$eq": { "b": 1 } } }, doc! { "a": { "b": 1 } }));
    }

    #[test]
    fn null_matches_missing_fields() {
        assert!(matches(doc! { "a": null }, doc! { "b": 1 }));
        assert!(matches(doc! { "a": null }, doc! { "a": null }));
        assert!(!matches(doc! { "a": null }, doc! { "a": 0 }));
        assert!(matches(doc! { "a.b": null }, doc! { "a": [{ "c": 1 }] }));
        assert!(!matches(doc! { "a.b": null }, doc! { "a": [1, 2] }), "a list of values gives nothing for a.b");
        assert!(matches(doc! { "a": { "$gte": null } }, doc! {}));
        assert!(!matches(doc! { "a": { "$gt": null } }, doc! {}));
        assert!(!matches(doc! { "a": null }, doc! { "a": Bson::Undefined }), "undefined is no null since MongoDB 8.0");
        assert!(matches(doc! { "a": { "$ne": null } }, doc! { "a": [1, 2] }));
        assert!(matches(doc! { "a": { "$in": [null, 5] } }, doc! {}));
    }

    #[test]
    fn comparisons_stay_within_the_class_of_their_type() {
        assert!(matches(doc! { "a": { "$gt": 5 } }, doc! { "a": 6_i64 }));
        assert!(!matches(doc! { "a": { "$gt": 5 } }, doc! { "a": "6" }));
        assert!(matches(doc! { "a": { "$lt": "b" } }, doc! { "a": "a" }));
        assert!(matches(doc! { "a": { "$gt": 5, "$lt": 10 } }, doc! { "a": [1, 20] }), "each operator on its own");
        assert!(!matches(doc! { "a": { "$elemMatch": { "$gt": 5, "$lt": 10 } } }, doc! { "a": [1, 20] }));
        assert!(matches(doc! { "a": { "$elemMatch": { "$gt": 5, "$lt": 10 } } }, doc! { "a": [1, 7] }));
        assert!(matches(doc! { "a": { "$lt": Bson::MaxKey } }, doc! { "a": "x" }));
        assert!(!matches(doc! { "a": { "$gt": 1 } }, doc! {}), "a missing field meets no comparison");
        assert!(matches(doc! { "a": f64::NAN }, doc! { "a": f64::NAN }));
        assert!(!matches(doc! { "a": { "$gt": f64::NAN } }, doc! { "a": 1 }));
        assert!(matches(doc! { "a": { "$gte": f64::NAN } }, doc! { "a": f64::NAN }));
    }

    #[test]
    fn negations_are_of_the_whole_condition() {
        assert!(!matches(doc! { "a": { "$ne": 1 } }, doc! { "a": [1, 2] }));
        assert!(matches(doc! { "a": { "$ne": 1 } }, doc! {}));
        assert!(!matches(doc! { "a": { "$nin": [2, 3] } }, doc! { "a": [1, 2] }));
        assert!(matches(doc! { "a": { "$not": { "$gt": 5 } } }, doc! { "a": 1 }));
        assert!(!matches(doc! { "a": { "$not": { "$gt": 5 } } }, doc! { "a": [1, 7] }));
        assert!(matches(doc! { "a": { "$not": { "$gt": 5 } } }, doc! {}));
        assert!(matches(doc! { "a": { "$exists": false } }, doc! { "b": 1 }));
        assert!(matches(doc! { "a.b": { "$exists": false } }, doc! { "a": [1] }));
        assert!(!matches(doc! { "a": { "$exists": false } }, doc! { "a": null }));
        assert!(matches(doc! { "a": { "$not": regex("^x", "") } }, doc! { "a": "y" }));
    }

    #[test]
    fn logical_operators() {
        assert!(matches(doc! { "$or": [{ "a": 1 }, { "b": 2 }] }, doc! { "b": 2 }));
        assert!(!matches(doc! { "$nor": [{ "a": 1 }, { "b": 2 }] }, doc! { "b": 2 }));
        assert!(matches(doc! { "$and": [{ "a": 1 }, { "a": { "$type": "int" } }] }, doc! { "a": 1 }));
        assert!(matches(doc! { "$alwaysTrue": 1 }, doc! {}));
        assert!(!matches(doc! { "$alwaysFalse": 1 }, doc! {}));
        assert_eq!(refused(doc! { "$or": [] }), "$and/$or/$nor must be a nonempty array");
        assert_eq!(refused(doc! { "$or": [1] }), "$or/$and/$nor entries need to be full objects");
        assert!(refused(doc! { "$foo": 1 }).starts_with("unknown top level operator: $foo."));
        assert_eq!(refused(doc! { "a": { "$foo": 1 } }), "unknown operator: $foo");
        assert_eq!(refused(doc! { "a": { "$gt": 1, "b": 1 } }), "unknown operator: b");
    }

    #[test]
    fn regular_expressions() {
        assert!(matches(doc! { "a": regex("^ab", "i") }, doc! { "a": "ABC" }));
        assert!(matches(doc! { "a": { "$regex": "^ab", "$options": "i" } }, doc! { "a": ["x", "ABC"] }));
        assert!(matches(doc! { "a": { "$regex": regex("b", "") } }, doc! { "a": "abc" }));
        assert!(!matches(doc! { "a": regex("1", "") }, doc! { "a": 1 }), "a pattern only meets texts");
        assert!(matches(doc! { "a": { "$eq": regex("x", "i") } }, doc! { "a": regex("x", "i") }));
        assert!(matches(doc! { "a": { "$in": [regex("^b", ""), 5] } }, doc! { "a": "bc" }));
        assert_eq!(
            refused(doc! { "a": { "$regex": regex("x", "i"), "$options": "m" } }),
            "options set in both $regex and $options"
        );
        assert_eq!(refused(doc! { "a": { "$options": "i" } }), "$options needs a $regex");
        assert_eq!(refused(doc! { "a": { "$ne": regex("x", "") } }), "Can't have regex as arg to $ne.");
    }

    #[test]
    fn types_sizes_mods_and_all() {
        assert!(matches(doc! { "a": { "$type": "number" } }, doc! { "a": 1.5 }));
        assert!(matches(doc! { "a": { "$type": "array" } }, doc! { "a": [] }));
        assert!(matches(doc! { "a": { "$type": ["string", 16] } }, doc! { "a": 3 }));
        assert!(matches(doc! { "a": { "$type": "string" } }, doc! { "a": [1, "x"] }));
        assert!(!matches(doc! { "a": { "$type": "null" } }, doc! {}));
        assert!(matches(doc! { "a": { "$size": 2 } }, doc! { "a": [[1], 2] }));
        assert!(!matches(doc! { "a": { "$size": 2 } }, doc! { "a": [[1, 2]] }), "the list itself, not its elements");
        assert!(matches(doc! { "a": { "$mod": [4, 1] } }, doc! { "a": 9.7 }));
        assert!(matches(doc! { "a": { "$mod": [4, -1] } }, doc! { "a": -5 }));
        assert!(matches(doc! { "a": { "$all": [1, 2] } }, doc! { "a": [2, 3, 1] }));
        assert!(!matches(doc! { "a": { "$all": [] } }, doc! { "a": [] }));
        assert!(matches(doc! { "a": { "$all": [{ "$elemMatch": { "b": 1 } }] } }, doc! { "a": [{ "b": 1 }] }));
        assert_eq!(refused(doc! { "a": { "$size": -1 } }), "$size may not be negative");
        assert_eq!(refused(doc! { "a": { "$mod": [0, 1] } }), "divisor cannot be 0");
        assert_eq!(refused(doc! { "a": { "$type": "nothing" } }), "Unknown type name alias: nothing");
    }

    #[test]
    fn elem_match_of_documents() {
        let document = doc! { "a": [{ "b": 1, "c": 1 }, { "b": 2, "c": 2 }] };
        assert!(matches(doc! { "a": { "$elemMatch": { "b": 1, "c": 1 } } }, document.clone()));
        assert!(!matches(doc! { "a": { "$elemMatch": { "b": 1, "c": 2 } } }, document.clone()));
        assert!(matches(doc! { "a.b": 1, "a.c": 2 }, document));
        assert!(!matches(doc! { "a": { "$elemMatch": { "b": 1 } } }, doc! { "a": { "b": 1 } }), "no list, no element");
    }

    #[test]
    fn bits() {
        assert!(matches(doc! { "a": { "$bitsAllSet": [0, 2] } }, doc! { "a": 5 }));
        assert!(!matches(doc! { "a": { "$bitsAllSet": 6 } }, doc! { "a": 5 }));
        assert!(matches(doc! { "a": { "$bitsAnySet": 6 } }, doc! { "a": 5 }));
        assert!(matches(doc! { "a": { "$bitsAllClear": [1] } }, doc! { "a": 5 }));
        assert!(!matches(doc! { "a": { "$bitsAnyClear": [0] } }, doc! { "a": 5 }));
        assert!(!matches(doc! { "a": { "$bitsAllSet": [0] } }, doc! { "a": 1.5 }));
    }

    #[test]
    fn expressions_of_expr() {
        assert!(matches(doc! { "$expr": { "$gt": ["$a", "$b"] } }, doc! { "a": 2, "b": 1 }));
        assert!(!matches(doc! { "$expr": { "$gt": ["$a", "$b"] } }, doc! { "a": 1, "b": 1 }));
        let error = Filter::parse(&doc! { "$expr": { "$divide": [1, "$a"] } })
            .expect("a filter")
            .matches(&doc! { "a": 0 })
            .expect_err("a division by zero");
        assert_eq!(error.code(), Some(2));
    }

    #[test]
    fn what_is_not_run_is_refused_as_such() {
        for filter in
            [doc! { "$where": "true" }, doc! { "a": { "$near": [0, 0] } }, doc! { "$text": { "$search": "x" } }]
        {
            assert!(matches!(Filter::parse(&filter), Err(Error::Unsupported { .. })), "{filter}");
        }
        assert_eq!(refused(doc! { "a": Bson::Undefined }), "cannot compare to undefined");
    }

    #[test]
    fn the_element_the_positional_operator_stands_for() {
        let place = |filter: Document, document: &Document, list: &str| {
            Filter::parse(&filter).expect("a filter").positional_index(document, list).expect("an answer")
        };
        let codes = doc! { "_id": 1, "mfa": { "codes": [
            { "hash": "a", "used": true },
            { "hash": "b", "used": true },
            { "hash": "b", "used": false },
            { "hash": "b" },
        ] } };
        // `$elemMatch` : the first element which meets all of it (as the sign-in with a recovery code asks).
        let unused = doc! { "_id": 1, "mfa.codes": { "$elemMatch": { "hash": "b", "used": { "$ne": true } } } };
        assert_eq!(place(unused, &codes, "mfa.codes"), Some(2));
        // A dotted path : the first element which has the value.
        assert_eq!(place(doc! { "mfa.codes.hash": "b" }, &codes, "mfa.codes"), Some(1));
        assert_eq!(place(doc! { "l": { "$gt": 4 } }, &doc! { "l": [3, 5, 7] }, "l"), Some(1));
        assert_eq!(place(doc! { "l": 7 }, &doc! { "l": [3, 5, 7] }, "l"), Some(2));
        // One of the conditions of `$or`.
        let either = doc! { "$or": [{ "l.x": 9 }, { "l.x": 2 }] };
        assert_eq!(place(either, &doc! { "l": [{ "x": 1 }, { "x": 2 }] }, "l"), Some(1));
        // No element meets the filter by itself.
        assert_eq!(place(doc! { "mfa.codes.hash": "z" }, &codes, "mfa.codes"), None);
        let apart = doc! { "l.x": 1, "l.y": 2 };
        assert_eq!(place(apart, &doc! { "l": [{ "x": 1, "y": 0 }, { "x": 0, "y": 2 }] }, "l"), None);
        // The filter needs no element of the list : MongoDB finds no match for the operator either.
        assert_eq!(place(doc! { "_id": 1 }, &codes, "mfa.codes"), None);
        assert_eq!(place(doc! { "mfa.codes.hash": { "$ne": "z" } }, &codes, "mfa.codes"), None);
        // No list at the path.
        assert_eq!(place(doc! { "l": 1 }, &doc! { "l": 1 }, "l"), None);
        assert_eq!(place(doc! { "l.x": 1 }, &doc! { "m": [] }, "l"), None);
        assert_eq!(place(doc! { "a.l": 1 }, &doc! { "a": [{ "l": [1] }] }, "a.l"), None);
    }

    #[test]
    fn the_equalities_of_an_upsert() {
        let found = equalities(
            &doc! { "b": 2, "a": { "$eq": 1 }, "c": { "$gt": 1 }, "$and": [{ "d.e": 3 }], "$or": [{ "f": 1 }] },
        )
        .expect("equalities");
        assert_eq!(found, vec![("a".into(), bson!(1)), ("b".into(), bson!(2)), ("d.e".into(), bson!(3))]);
        assert_eq!(
            equalities(&doc! { "a": 1, "a.b": 2 }).expect_err("twice").to_string(),
            "cannot infer query fields to set, path 'a' is matched twice"
        );
    }
}
