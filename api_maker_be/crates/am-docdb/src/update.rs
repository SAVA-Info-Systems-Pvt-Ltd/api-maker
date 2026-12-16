//! Updates : the operators (`$set`, `$unset`, `$inc`, `$mul`, `$min`, `$max`, `$rename`, `$push`, `$addToSet`,
//! `$pull`, `$pullAll`, `$pop`, `$setOnInsert`, `$currentDate`, `$bit`), replacements, updates made of a pipeline,
//! and the document an upsert inserts.
//!
//! As MongoDB (5.0 and later) :
//!
//! - every operator of an update makes one tree of paths ; a path given twice, or inside another, is refused
//!   (`ConflictingUpdateOperators`) ;
//! - the fields of a level are applied in the order of their names (numbers in their order) : a field which is not
//!   there yet is added at the end of its document, in that order ;
//! - a field which is there keeps its place ;
//! - `_id` never changes ; a replacement keeps it first.

use std::cmp::Ordering;

use bson::oid::ObjectId;
use bson::{Bson, Document};

use crate::expr::Variables;
use crate::filter::Filter;
use crate::number::{self, Number, Overflow};
use crate::order::{binary_equal, compare, equal, type_name};
use crate::path::is_all_digits;
use crate::{Error, Result};

/// What an update does : operators, a whole new document, or the stages of a pipeline.
#[derive(Debug, Clone)]
pub struct Update {
    kind: Kind,
}

#[derive(Debug, Clone)]
enum Kind {
    Operators(Tree),
    Replacement(Document),
    Pipeline(crate::pipeline::Pipeline),
}

/// The modifications of one level of a document, in the order they are applied.
#[derive(Debug, Clone, Default)]
struct Tree {
    children: Vec<(String, Child)>,
}

#[derive(Debug, Clone)]
enum Child {
    Level(Tree),
    Leaf(Modifier),
}

#[derive(Debug, Clone)]
enum Modifier {
    Set(Bson),
    SetOnInsert(Bson),
    Unset,
    Inc(Number),
    Mul(Number),
    Min(Bson),
    Max(Bson),
    /// The destination of a `$rename` : the value of `from`.
    RenameTo(String),
    /// The source of a `$rename` : taken away by the destination, nothing to do here.
    RenameFrom,
    Push {
        each: Vec<Bson>,
        position: Option<i64>,
        sort: Option<PushSort>,
        slice: Option<i64>,
    },
    AddToSet(Vec<Bson>),
    Pull(Box<Pull>),
    PullAll(Vec<Bson>),
    Pop(bool),
    CurrentDate(bool),
    Bit(Vec<(BitOp, Number)>),
}

#[derive(Debug, Clone)]
enum PushSort {
    Value(bool),
    Fields(crate::sort::Sort),
}

#[derive(Debug, Clone)]
enum Pull {
    /// A filter on the documents of the list.
    Object(Filter),
    /// Operators (or a pattern) on each element.
    Wrapped(Filter),
    /// Equal to a value.
    Equal(Bson),
}

#[derive(Debug, Clone, Copy)]
enum BitOp {
    And,
    Or,
    Xor,
}

/// What an update or an upsert needs from its caller.
#[derive(Debug, Clone)]
pub struct Context {
    /// The time `$currentDate` and `$$NOW` take.
    pub now: bson::DateTime,
    /// The place the positional operator (`list.$.field`) stands for in the document updated : the first element of
    /// the list the query matched ([`crate::filter::Filter::positional_index`]). `None` : the query matched none.
    pub positional: Option<usize>,
}

impl Default for Context {
    fn default() -> Self {
        Self { now: bson::DateTime::now(), positional: None }
    }
}

/// MongoDB's words when the positional operator has no element to stand for (code 2, `BadValue`).
const NO_POSITIONAL_MATCH: &str = "The positional operator did not find the match needed from the query.";

/// The comparison of the names of one level : numbers in their order, other names in the order of their bytes.
fn order_of_names(left: &str, right: &str) -> Ordering {
    match (
        left.parse::<u64>().ok().filter(|_| is_all_digits(left)),
        right.parse::<u64>().ok().filter(|_| is_all_digits(right)),
    ) {
        (Some(left), Some(right)) => left.cmp(&right),
        _ => left.as_bytes().cmp(right.as_bytes()),
    }
}

impl Tree {
    /// Puts a modifier at a path ; a path inside or above another is a conflict.
    fn insert(&mut self, full: &str, parts: &[&str], modifier: Modifier) -> Result<()> {
        let (first, rest) = parts
            .split_first()
            .ok_or_else(|| Error::refused(56, "EmptyFieldName", "An empty update path is not valid."))?;
        let position = self.children.binary_search_by(|(name, _)| order_of_names(name, first));
        match (position, rest.is_empty()) {
            (Ok(at), true) => {
                let _ = at;
                Err(Error::conflicting_update(format!(
                    "Updating the path '{full}' would create a conflict at '{full}'"
                )))
            }
            (Ok(at), false) => match &mut self.children[at].1 {
                Child::Level(level) => level.insert(full, rest, modifier),
                Child::Leaf(_) => {
                    let conflict =
                        full.split('.').take(full.split('.').count() - rest.len()).collect::<Vec<_>>().join(".");
                    Err(Error::conflicting_update(format!(
                        "Updating the path '{full}' would create a conflict at '{conflict}'"
                    )))
                }
            },
            (Err(at), true) => {
                self.children.insert(at, ((*first).to_owned(), Child::Leaf(modifier)));
                Ok(())
            }
            (Err(at), false) => {
                let mut level = Tree::default();
                level.insert(full, rest, modifier)?;
                self.children.insert(at, ((*first).to_owned(), Child::Level(level)));
                Ok(())
            }
        }
    }
}

/// What an update is made of : a document (operators or a replacement), or a pipeline.
#[derive(Debug, Clone, PartialEq)]
pub enum Modifications {
    /// A document of operators, or a whole new document.
    Document(Document),
    /// The stages of a pipeline.
    Pipeline(Vec<Document>),
}

impl From<Document> for Modifications {
    fn from(document: Document) -> Self {
        Self::Document(document)
    }
}

impl From<Vec<Document>> for Modifications {
    fn from(stages: Vec<Document>) -> Self {
        Self::Pipeline(stages)
    }
}

impl Update {
    /// Parses an update of operators (`update_one`, `update_many`, `find_one_and_update`).
    ///
    /// # Errors
    ///
    /// What MongoDB refuses : an unknown operator, conflicting paths, wrong arguments.
    pub fn parse(modifications: &Modifications) -> Result<Self> {
        match modifications {
            Modifications::Document(document) => {
                if !document.keys().next().is_some_and(|first| first.starts_with('$')) {
                    if document.is_empty() {
                        return Err(Error::failed_to_parse("Update document requires atomic operators"));
                    }
                    return Err(Error::failed_to_parse("Update document requires atomic operators"));
                }
                Ok(Self { kind: Kind::Operators(parse_operators(document)?) })
            }
            Modifications::Pipeline(stages) => Ok(Self { kind: Kind::Pipeline(parse_update_pipeline(stages)?) }),
        }
    }

    /// A replacement (`replace_one`, `find_one_and_replace`).
    ///
    /// # Errors
    ///
    /// A replacement with operators in it.
    pub fn replacement(document: &Document) -> Result<Self> {
        if let Some(first) = document.keys().find(|key| key.starts_with('$')) {
            return Err(Error::failed_to_parse(format!(
                "The dollar ($) prefixed field '{first}' in '{first}' is not allowed in the context of an update's replacement document. Consider using an aggregation pipeline with $replaceWith."
            )));
        }
        Ok(Self { kind: Kind::Replacement(document.clone()) })
    }

    /// The document after the update. `inserting` : the document is the one an upsert makes (`$setOnInsert`
    /// applies).
    ///
    /// # Errors
    ///
    /// What MongoDB refuses while it applies the update : a type which does not fit the operator, a path which can
    /// not be made, `_id` changed, a document above 16 MB.
    pub fn apply(&self, document: &Document, context: &Context, inserting: bool) -> Result<Document> {
        let updated = match &self.kind {
            Kind::Operators(tree) => {
                let mut updated = document.clone();
                let original = document.clone();
                apply_level(&mut updated, tree, "", &original, context, inserting)?;
                updated
            }
            Kind::Replacement(replacement) => {
                let mut updated = Document::new();
                match (document.get("_id"), replacement.get("_id")) {
                    (Some(old), Some(new)) if !binary_equal(old, new) => {
                        return Err(Error::immutable_field(format!(
                            "After applying the update, the (immutable) field '_id' was found to have been altered to _id: {new}"
                        )));
                    }
                    (Some(id), _) | (None, Some(id)) => {
                        updated.insert("_id", id.clone());
                    }
                    (None, None) => {}
                }
                for (name, value) in replacement {
                    if name != "_id" {
                        updated.insert(name.clone(), value.clone());
                    }
                }
                updated
            }
            Kind::Pipeline(pipeline) => {
                let variables = Variables::at(context.now);
                let mut out = pipeline.run_one(document.clone(), &variables)?;
                if let (Some(old), Some(new)) = (document.get("_id"), out.get("_id"))
                    && !binary_equal(old, new)
                {
                    return Err(Error::immutable_field(format!(
                        "After applying the update, the (immutable) field '_id' was found to have been altered to _id: {new}"
                    )));
                }
                if out.get("_id").is_none()
                    && let Some(id) = document.get("_id")
                {
                    let mut with_id = Document::new();
                    with_id.insert("_id", id.clone());
                    with_id.extend(out);
                    out = with_id;
                }
                out
            }
        };
        if let (Some(old), Some(new)) = (document.get("_id"), updated.get("_id"))
            && !binary_equal(old, new)
        {
            return Err(Error::immutable_field(
                "Performing an update on the path '_id' would modify the immutable field '_id'",
            ));
        }
        if !inserting && document.get("_id").is_some() && updated.get("_id").is_none() {
            return Err(Error::immutable_field(
                "Performing an update on the path '_id' would modify the immutable field '_id'",
            ));
        }
        check_size(&updated, "Resulting document after update is larger than 16777216", 17419)?;
        Ok(updated)
    }

    /// Whether the update is a replacement.
    #[must_use]
    pub fn is_replacement(&self) -> bool {
        matches!(self.kind, Kind::Replacement(_))
    }

    /// The list the positional operator stands in, when a path of the update has one (`mfa.codes.$.used` :
    /// `mfa.codes`) : the caller finds which element of it the query matched, for [`Context::positional`].
    #[must_use]
    pub fn positional_path(&self) -> Option<String> {
        fn find(tree: &Tree, prefix: &str) -> Option<String> {
            for (name, child) in &tree.children {
                if name == "$" {
                    return Some(prefix.to_owned());
                }
                if let Child::Level(level) = child {
                    let path = if prefix.is_empty() { name.clone() } else { format!("{prefix}.{name}") };
                    if let Some(found) = find(level, &path) {
                        return Some(found);
                    }
                }
            }
            None
        }
        match &self.kind {
            Kind::Operators(tree) => find(tree, ""),
            Kind::Replacement(_) | Kind::Pipeline(_) => None,
        }
    }
}

/// A document is at most 16 MB.
///
/// # Errors
///
/// A document above 16 MB, with MongoDB's text and code.
pub fn check_size(document: &Document, message: &str, code: i32) -> Result<()> {
    let size = document.to_vec().map(|bytes| bytes.len()).unwrap_or(0);
    if size > crate::MAX_DOCUMENT_SIZE {
        return Err(Error::refused(code, if code == 10334 { "BSONObjectTooLarge" } else { "Location17419" }, message));
    }
    Ok(())
}

/// The document an upsert inserts : the equalities of its filter, `_id` (from the filter, the update, or new), then
/// the update with `$setOnInsert`.
pub struct Upsert;

impl Upsert {
    /// The document an upsert inserts.
    ///
    /// # Errors
    ///
    /// Equalities which overlap, an update MongoDB refuses.
    pub fn document(
        filter: &Document,
        update: &Update,
        context: &Context,
        new_id: impl FnOnce() -> Bson,
    ) -> Result<Document> {
        // The filter is parsed as the query of the upsert is : what it refuses refuses the upsert.
        Filter::parse(filter)?;
        let equalities = crate::filter::equalities(filter)?;
        let mut seed = Document::new();
        match &update.kind {
            Kind::Replacement(replacement) => {
                // A replacement takes only `_id` from the filter.
                if !replacement.contains_key("_id")
                    && let Some((_, id)) = equalities.iter().find(|(path, _)| path == "_id")
                {
                    seed.insert("_id", id.clone());
                }
                let inserted = update.apply(&seed, context, true)?;
                return Ok(with_id_first(inserted, new_id));
            }
            Kind::Operators(_) | Kind::Pipeline(_) => {
                for (path, value) in &equalities {
                    if path == "_id" {
                        seed.insert("_id", value.clone());
                    } else {
                        set_path(&mut seed, path, value.clone())?;
                    }
                }
            }
        }
        // The update may set `_id` itself : it is put first, or made, after the update.
        let inserted = update.apply(&seed, context, true)?;
        Ok(with_id_first(inserted, new_id))
    }
}

/// The document with `_id` first, made when it has none.
fn with_id_first(document: Document, new_id: impl FnOnce() -> Bson) -> Document {
    let id = document.get("_id").cloned().unwrap_or_else(new_id);
    let mut out = Document::new();
    out.insert("_id", id);
    for (name, value) in document {
        if name != "_id" {
            out.insert(name, value);
        }
    }
    out
}

/// A new `_id`, as the drivers make it.
#[must_use]
pub fn new_object_id() -> Bson {
    Bson::ObjectId(ObjectId::new())
}

/// Sets a value at a dotted path of a document, making the documents on the way (the equalities of an upsert).
fn set_path(document: &mut Document, path: &str, value: Bson) -> Result<()> {
    let parts: Vec<&str> = path.split('.').collect();
    let mut tree = Tree::default();
    tree.insert(path, &parts, Modifier::Set(value))?;
    let original = document.clone();
    apply_level(document, &tree, "", &original, &Context::default(), true)
}

// ───────────────────────────────────────────── parsing ─────────────────────────────────────────────

fn parse_operators(document: &Document) -> Result<Tree> {
    let mut tree = Tree::default();
    for (operator, argument) in document {
        let Bson::Document(fields) = argument else {
            return Err(Error::failed_to_parse(format!(
                "Modifiers operate on fields but we found type {} instead. For example: {{$mod: {{<field>: ...}}}} not {{{operator}: {argument}}}",
                type_name(argument)
            )));
        };
        let known = matches!(
            operator.as_str(),
            "$set"
                | "$setOnInsert"
                | "$unset"
                | "$inc"
                | "$mul"
                | "$min"
                | "$max"
                | "$rename"
                | "$push"
                | "$addToSet"
                | "$pull"
                | "$pullAll"
                | "$pop"
                | "$currentDate"
                | "$bit"
                | "$pushAll"
        );
        if !known {
            return Err(Error::failed_to_parse(format!(
                "Unknown modifier: {operator}. Expected a valid update modifier or pipeline-style update specified as an array"
            )));
        }
        for (path, value) in fields {
            check_path(path)?;
            // The positional operator stands for the element the query matched ; the ones of all the elements and of
            // `arrayFilters` (`$[]`, `$[name]`) are MongoDB's.
            if path.split('.').any(|part| part.starts_with("$[")) {
                return Err(Error::unsupported("update", format!("the positional operator in '{path}'")));
            }
            let positionals = path.split('.').filter(|part| *part == "$").count();
            if positionals > 1 {
                return Err(Error::bad_value(format!(
                    "Too many positional (i.e. '$') elements found in path '{path}'"
                )));
            }
            if positionals == 1 && path.split('.').next() == Some("$") {
                return Err(Error::bad_value(format!(
                    "Cannot have positional (i.e. '$') element in the first position in path '{path}'"
                )));
            }
            if positionals == 1 && operator == "$rename" {
                return Err(Error::bad_value(format!("The source field for $rename may not be dynamic: {path}")));
            }
            let parts: Vec<&str> = path.split('.').collect();
            match operator.as_str() {
                "$rename" => {
                    let Bson::String(to) = value else {
                        return Err(Error::bad_value(format!(
                            "The 'to' field for $rename must be a string: {path}: {value}"
                        )));
                    };
                    check_path(to)?;
                    if to.split('.').any(|part| part == "$" || part.starts_with("$[")) {
                        return Err(Error::bad_value(format!(
                            "The destination field for $rename may not be dynamic: {to}"
                        )));
                    }
                    // As MongoDB : the source takes its place in the tree first (a conflict there is said first),
                    // then the two paths are checked, then the destination takes its place.
                    tree.insert(path, &parts, Modifier::RenameFrom)?;
                    if to == path {
                        return Err(Error::bad_value(format!(
                            "The source and target field for $rename must differ: {path}: \"{to}\""
                        )));
                    }
                    if to.starts_with(&format!("{path}.")) || path.starts_with(&format!("{to}.")) {
                        return Err(Error::bad_value(format!(
                            "The source and target field for $rename must not be on the same path: {path}: \"{to}\""
                        )));
                    }
                    if path == "_id" || to == "_id" {
                        return Err(Error::immutable_field(
                            "Performing an update on the path '_id' would modify the immutable field '_id'",
                        ));
                    }
                    let to_parts: Vec<&str> = to.split('.').collect();
                    tree.insert(to, &to_parts, Modifier::RenameTo(path.clone()))?;
                }
                _ => {
                    let modifier = parse_modifier(operator, path, value)?;
                    tree.insert(path, &parts, modifier)?;
                }
            }
        }
    }
    Ok(tree)
}

fn check_path(path: &str) -> Result<()> {
    if path.is_empty() {
        return Err(Error::refused(56, "EmptyFieldName", "An empty update path is not valid."));
    }
    if path.split('.').any(str::is_empty) {
        return Err(Error::refused(
            56,
            "EmptyFieldName",
            format!("The update path '{path}' contains an empty field name, which is not allowed."),
        ));
    }
    Ok(())
}

#[allow(clippy::too_many_lines)]
fn parse_modifier(operator: &str, path: &str, value: &Bson) -> Result<Modifier> {
    Ok(match operator {
        "$set" => Modifier::Set(value.clone()),
        "$setOnInsert" => Modifier::SetOnInsert(value.clone()),
        "$unset" => Modifier::Unset,
        "$inc" | "$mul" => {
            let number = Number::of(value).ok_or_else(|| {
                let verb = if operator == "$inc" { "increment" } else { "multiply" };
                Error::type_mismatch(format!("Cannot {verb} with non-numeric argument: {{{path}: {value}}}"))
            })?;
            if operator == "$inc" { Modifier::Inc(number) } else { Modifier::Mul(number) }
        }
        "$min" => Modifier::Min(value.clone()),
        "$max" => Modifier::Max(value.clone()),
        "$push" | "$pushAll" => {
            if operator == "$pushAll" {
                return Err(Error::failed_to_parse(
                    "Unknown modifier: $pushAll. Expected a valid update modifier or pipeline-style update specified as an array",
                ));
            }
            match value {
                Bson::Document(clauses) if clauses.contains_key("$each") => {
                    let Some(Bson::Array(each)) = clauses.get("$each") else {
                        return Err(Error::bad_value(format!(
                            "The argument to $each in $push must be an array but it was of type: {}",
                            type_name(clauses.get("$each").unwrap_or(&Bson::Null))
                        )));
                    };
                    let mut position = None;
                    let mut sort = None;
                    let mut slice = None;
                    for (clause, argument) in clauses {
                        match clause.as_str() {
                            "$each" => {}
                            "$slice" => {
                                let number =
                                    Number::of(argument).filter(|number| number.is_integral()).ok_or_else(|| {
                                        Error::bad_value(format!(
                                            "The value for $slice must be an integer value but was given type: {}",
                                            type_name(argument)
                                        ))
                                    })?;
                                slice = number.truncated_long();
                            }
                            "$position" => {
                                let number =
                                    Number::of(argument).filter(|number| number.is_integral()).ok_or_else(|| {
                                        Error::bad_value(format!(
                                            "The value for $position must be an integer value, not of type: {}",
                                            type_name(argument)
                                        ))
                                    })?;
                                position = number.truncated_long();
                            }
                            "$sort" => {
                                sort = Some(match argument {
                                    Bson::Document(spec) => {
                                        if spec.is_empty() {
                                            return Err(Error::bad_value(
                                                "The $sort pattern is empty when it should be a set of fields.",
                                            ));
                                        }
                                        PushSort::Fields(crate::sort::Sort::parse(spec).map_err(|_| {
                                            Error::bad_value("The $sort element value must be either 1 or -1")
                                        })?)
                                    }
                                    other => match Number::of(other).map(Number::to_f64) {
                                        Some(1.0) => PushSort::Value(false),
                                        Some(-1.0) => PushSort::Value(true),
                                        _ => {
                                            return Err(Error::bad_value(
                                                "The $sort is invalid: use 1/-1 to sort the whole element, or {field:1/-1} to sort embedded fields",
                                            ));
                                        }
                                    },
                                });
                            }
                            other => return Err(Error::bad_value(format!("Unrecognized clause in $push: {other}"))),
                        }
                    }
                    Modifier::Push { each: each.clone(), position, sort, slice }
                }
                other => Modifier::Push { each: vec![other.clone()], position: None, sort: None, slice: None },
            }
        }
        "$addToSet" => match value {
            Bson::Document(clauses) if clauses.keys().next().is_some_and(|key| key == "$each") => {
                let Some(Bson::Array(each)) = clauses.get("$each") else {
                    return Err(Error::type_mismatch(format!(
                        "The argument to $each in $addToSet must be an array but it was of type {}",
                        type_name(clauses.get("$each").unwrap_or(&Bson::Null))
                    )));
                };
                if clauses.len() > 1 {
                    let other = clauses.keys().nth(1).cloned().unwrap_or_default();
                    return Err(Error::bad_value(format!("Found unexpected fields after $each in $addToSet: {other}")));
                }
                Modifier::AddToSet(each.clone())
            }
            other => Modifier::AddToSet(vec![other.clone()]),
        },
        "$pull" => Modifier::Pull(Box::new(match value {
            Bson::Document(condition)
                if !condition.keys().next().is_some_and(|first| {
                    first.starts_with('$') && !matches!(first.as_str(), "$and" | "$or" | "$nor" | "$expr")
                }) =>
            {
                Pull::Object(Filter::parse(condition)?)
            }
            Bson::Document(_) | Bson::RegularExpression(_) => {
                let mut wrapped = Document::new();
                wrapped.insert("", value.clone());
                Pull::Wrapped(Filter::parse(&wrapped)?)
            }
            other => Pull::Equal(other.clone()),
        })),
        "$pullAll" => {
            let Bson::Array(values) = value else {
                return Err(Error::bad_value(format!(
                    "$pullAll requires an array argument but was given a {}",
                    type_name(value)
                )));
            };
            Modifier::PullAll(values.clone())
        }
        "$pop" => match Number::of(value).map(Number::to_f64) {
            Some(1.0) => Modifier::Pop(true),
            Some(-1.0) => Modifier::Pop(false),
            _ => return Err(Error::failed_to_parse(format!("$pop expects 1 or -1, found: {value}"))),
        },
        "$currentDate" => match value {
            Bson::Boolean(_) => Modifier::CurrentDate(false),
            Bson::Document(spec) => match spec.get("$type") {
                Some(Bson::String(kind)) if kind == "date" && spec.len() == 1 => Modifier::CurrentDate(false),
                Some(Bson::String(kind)) if kind == "timestamp" && spec.len() == 1 => Modifier::CurrentDate(true),
                _ => {
                    return Err(Error::bad_value(
                        "The '$type' string field is required to be 'date' or 'timestamp': {$currentDate: {field : {$type: 'date'}}}",
                    ));
                }
            },
            _ => {
                return Err(Error::bad_value(format!(
                    "{value} is not valid type for $currentDate. Please use a boolean ('true') or a $type expression ({{$type: 'timestamp/date'}})."
                )));
            }
        },
        "$bit" => {
            let Bson::Document(operations) = value else {
                return Err(Error::bad_value(format!(
                    "The $bit modifier is not compatible with a {}. You must pass in an embedded document: {{$bit: {{field: {{and/or/xor: #}}}}",
                    type_name(value)
                )));
            };
            let mut parsed = Vec::with_capacity(operations.len());
            for (name, argument) in operations {
                let op = match name.as_str() {
                    "and" => BitOp::And,
                    "or" => BitOp::Or,
                    "xor" => BitOp::Xor,
                    other => {
                        return Err(Error::bad_value(format!(
                            "The $bit modifier only supports 'and', 'or', and 'xor', not '{other}' which is an unknown operator: {{{other}: {argument}}}"
                        )));
                    }
                };
                let Some(number @ (Number::Int(_) | Number::Long(_))) = Number::of(argument) else {
                    return Err(Error::bad_value(format!(
                        "The $bit modifier field must be an Integer(32/64 bit); a '{}' is not supported here: {{{name}: {argument}}}",
                        type_name(argument)
                    )));
                };
                parsed.push((op, number));
            }
            Modifier::Bit(parsed)
        }
        _ => return Err(Error::failed_to_parse(format!("Unknown modifier: {operator}"))),
    })
}

fn parse_update_pipeline(stages: &[Document]) -> Result<crate::pipeline::Pipeline> {
    for stage in stages {
        let name = stage.keys().next().map(String::as_str).unwrap_or_default();
        if !matches!(name, "$addFields" | "$set" | "$project" | "$unset" | "$replaceRoot" | "$replaceWith") {
            return Err(Error::location(
                ErrorCodeInvalidUpdateStage::CODE,
                format!("{name} is not allowed to be used within an update"),
            ));
        }
    }
    crate::expr::as_written(|| crate::pipeline::Pipeline::parse(stages))
}

/// MongoDB's code for a stage an update does not take.
struct ErrorCodeInvalidUpdateStage;

impl ErrorCodeInvalidUpdateStage {
    const CODE: i32 = 72;
}

// ───────────────────────────────────────────── applying ─────────────────────────────────────────────

/// Applies the modifications of one level to a document. `prefix` : the path of the document (for messages) ;
/// `original` : the whole document before the update (for `$rename`).
fn apply_level(
    document: &mut Document,
    tree: &Tree,
    prefix: &str,
    original: &Document,
    context: &Context,
    inserting: bool,
) -> Result<()> {
    for (name, child) in &tree.children {
        // The positional operator stands for an element of a list : never a field of a document.
        if name == "$" {
            return Err(Error::bad_value(NO_POSITIONAL_MATCH));
        }
        let path = if prefix.is_empty() { name.clone() } else { format!("{prefix}.{name}") };
        match child {
            Child::Level(level) => {
                positional_found(level, context)?;
                let existing = document.get_mut(name.as_str());
                match existing {
                    Some(Bson::Document(inner)) => apply_level(inner, level, &path, original, context, inserting)?,
                    Some(Bson::Array(items)) => apply_list(items, level, &path, original, context, inserting)?,
                    Some(other) => {
                        if let Some(error) = blocked(level, name, other, &path, original, inserting, false) {
                            return Err(error);
                        }
                    }
                    None => {
                        if level_creates(level, inserting, original) {
                            let mut inner = Document::new();
                            apply_level(&mut inner, level, &path, original, context, inserting)?;
                            if !inner.is_empty() || level_creates_empty(level) {
                                document.insert(name.clone(), Bson::Document(inner));
                            }
                        }
                    }
                }
            }
            Child::Leaf(modifier) => {
                let current = document.get(name.as_str()).cloned();
                match apply_modifier(modifier, current.as_ref(), &path, original, context, inserting)? {
                    Outcome::Keep => {}
                    Outcome::Remove => {
                        document.remove(name.as_str());
                    }
                    Outcome::Set(value) => {
                        if let Some(slot) = document.get_mut(name.as_str()) {
                            *slot = value;
                        } else {
                            document.insert(name.clone(), value);
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

/// A level with the positional operator needs the element the query matched : MongoDB says so before it looks at the
/// value the level is applied to (an upsert which inserts, a field which is no list).
fn positional_found(level: &Tree, context: &Context) -> Result<()> {
    if context.positional.is_none() && level.children.iter().any(|(name, _)| name == "$") {
        return Err(Error::bad_value(NO_POSITIONAL_MATCH));
    }
    Ok(())
}

/// Applies the modifications of one level to a list : the names are places.
fn apply_list(
    items: &mut Vec<Bson>,
    tree: &Tree,
    prefix: &str,
    original: &Document,
    context: &Context,
    inserting: bool,
) -> Result<()> {
    for (name, child) in &tree.children {
        // The positional operator : the element the query matched.
        let (name, path) = if name == "$" {
            let index = context.positional.ok_or_else(|| Error::bad_value(NO_POSITIONAL_MATCH))?;
            (index.to_string(), format!("{prefix}.{index}"))
        } else {
            (name.clone(), format!("{prefix}.{name}"))
        };
        let name = &name;
        let index = if is_all_digits(name) { name.parse::<usize>().ok() } else { None };
        let Some(index) = index else {
            // A name which is no place, in a list.
            let shown = Bson::Array(items.clone());
            let parent = prefix.rsplit('.').next().unwrap_or(prefix);
            let mut alone = Tree::default();
            alone.children.push((name.clone(), child.clone()));
            if let Some(error) = blocked(&alone, parent, &shown, prefix, original, inserting, true) {
                return Err(error);
            }
            continue;
        };
        match child {
            Child::Level(level) => {
                positional_found(level, context)?;
                if index < items.len() {
                    match &mut items[index] {
                        Bson::Document(inner) => apply_level(inner, level, &path, original, context, inserting)?,
                        Bson::Array(nested) => apply_list(nested, level, &path, original, context, inserting)?,
                        other => {
                            let other = other.clone();
                            if let Some(error) = blocked(level, name, &other, &path, original, inserting, false) {
                                return Err(error);
                            }
                        }
                    }
                } else if level_creates(level, inserting, original) {
                    let mut inner = Document::new();
                    apply_level(&mut inner, level, &path, original, context, inserting)?;
                    pad(items, index);
                    items[index] = Bson::Document(inner);
                }
            }
            Child::Leaf(modifier) => {
                let current = items.get(index).cloned();
                match apply_modifier(modifier, current.as_ref(), &path, original, context, inserting)? {
                    Outcome::Keep => {}
                    // `$unset` of an element leaves null in its place.
                    Outcome::Remove => {
                        if index < items.len() {
                            items[index] = Bson::Null;
                        }
                    }
                    Outcome::Set(value) => {
                        pad(items, index);
                        items[index] = value;
                    }
                }
            }
        }
    }
    Ok(())
}

/// Makes a list long enough for a place, with nulls.
fn pad(items: &mut Vec<Bson>, index: usize) {
    while items.len() <= index {
        items.push(Bson::Null);
    }
}

/// Whether a level of modifications makes fields where there are none.
fn level_creates(tree: &Tree, inserting: bool, original: &Document) -> bool {
    tree.children.iter().any(|(_, child)| match child {
        Child::Leaf(modifier) => modifier_creates(modifier, inserting, original),
        Child::Level(level) => level_creates(level, inserting, original),
    })
}

/// What a modification of a level does where its document is a value which can not be entered (`value`, the
/// field `name`) or a list entered by a name which is no place (`in_list`) : the error of the first modification
/// which needs to enter it, in the order of the names (MongoDB applies them in that order) ; `None` when every one
/// of them leaves it alone (`$unset`, `$setOnInsert` of an update, a `$rename` whose source is missing).
fn blocked(
    tree: &Tree,
    name: &str,
    value: &Bson,
    path: &str,
    original: &Document,
    inserting: bool,
    in_list: bool,
) -> Option<Error> {
    let element = crate::order::shell_element(name, value);
    for (child_name, child) in &tree.children {
        let child_path = format!("{path}.{child_name}");
        // The first leaf of the child which does something, and its path.
        let mut leaf: Option<(&Modifier, String)> = None;
        match child {
            Child::Leaf(modifier) => leaf = Some((modifier, child_path)),
            Child::Level(level) => {
                let mut stack: Vec<(&Tree, String)> = vec![(level, child_path)];
                'search: while let Some((tree, prefix)) = stack.pop() {
                    for (inner, node) in &tree.children {
                        let inner_path = format!("{prefix}.{inner}");
                        match node {
                            Child::Leaf(modifier) => {
                                if !modifier_is_lenient(modifier, inserting, original) {
                                    leaf = Some((modifier, inner_path));
                                    break 'search;
                                }
                            }
                            Child::Level(deeper) => stack.push((deeper, inner_path)),
                        }
                    }
                }
            }
        }
        let Some((modifier, leaf_path)) = leaf else { continue };
        if modifier_is_lenient(modifier, inserting, original) {
            continue;
        }
        if let Modifier::RenameTo(from) = modifier {
            match rename_source(original, from) {
                Err(error) => return Some(error),
                Ok(None) => continue,
                Ok(Some(_)) => {
                    if in_list {
                        return Some(Error::bad_value(format!(
                            "The destination field cannot be an array element, '{leaf_path}' in doc with _id: {} has an array field called '{name}'",
                            original.get("_id").map(crate::order::shell).unwrap_or_default()
                        )));
                    }
                }
            }
        }
        return Some(if modifier_creates(modifier, inserting, original) {
            Error::path_not_viable(format!("Cannot create field '{child_name}' in element {element}"))
        } else {
            Error::path_not_viable(format!(
                "Cannot use the part ({child_name}) of ({leaf_path}) to traverse the element ({element})"
            ))
        });
    }
    None
}

/// Whether a modifier leaves alone a path it can not enter.
fn modifier_is_lenient(modifier: &Modifier, inserting: bool, original: &Document) -> bool {
    match modifier {
        Modifier::Unset | Modifier::RenameFrom => true,
        Modifier::SetOnInsert(_) => !inserting,
        Modifier::RenameTo(from) => matches!(rename_source(original, from), Ok(None)),
        _ => false,
    }
}

/// The value a `$rename` takes, walked as MongoDB walks its source : `None` when it is missing.
///
/// # Errors
///
/// A source through a value which is no document (28), or through a list and there (2).
fn rename_source<'a>(original: &'a Document, from: &str) -> Result<Option<&'a Bson>> {
    let parts: Vec<&str> = from.split('.').collect();
    let id = original.get("_id").map(crate::order::shell).unwrap_or_default();
    let mut current: &Bson = original.get(parts[0]).map_or(&Bson::Null, |value| value);
    if original.get(parts[0]).is_none() {
        return Ok(None);
    }
    let mut through_list: Option<&str> = None;
    for (at, part) in parts.iter().enumerate().skip(1) {
        let previous = parts[at - 1];
        current = match current {
            Bson::Document(inner) => match inner.get(*part) {
                Some(value) => value,
                None => return Ok(None),
            },
            Bson::Array(items) if is_all_digits(part) => {
                through_list.get_or_insert(previous);
                match part.parse::<usize>().ok().and_then(|index| items.get(index)) {
                    Some(value) => value,
                    None => return Ok(None),
                }
            }
            other => {
                return Err(Error::path_not_viable(format!(
                    "cannot use the part ({previous} of {from}) to traverse the element ({})",
                    crate::order::shell_element(previous, other)
                )));
            }
        };
    }
    if let Some(list) = through_list {
        return Err(Error::bad_value(format!(
            "The source field cannot be an array element, '{from}' in doc with _id: {id} has an array field called '{list}'"
        )));
    }
    Ok(Some(current))
}

/// Whether a level which makes nothing still makes its empty document (none does).
fn level_creates_empty(_tree: &Tree) -> bool {
    false
}

fn modifier_creates(modifier: &Modifier, inserting: bool, original: &Document) -> bool {
    match modifier {
        Modifier::Unset | Modifier::RenameFrom | Modifier::Pull(_) | Modifier::PullAll(_) | Modifier::Pop(_) => false,
        Modifier::SetOnInsert(_) => inserting,
        // A `$rename` makes its destination only when its source is there (an error of its source is said where
        // it is applied).
        Modifier::RenameTo(from) => !matches!(rename_source(original, from), Ok(None)),
        _ => true,
    }
}

/// What a modifier does to its field.
enum Outcome {
    Keep,
    Remove,
    Set(Bson),
}

#[allow(clippy::too_many_lines)]
fn apply_modifier(
    modifier: &Modifier,
    current: Option<&Bson>,
    path: &str,
    original: &Document,
    context: &Context,
    inserting: bool,
) -> Result<Outcome> {
    let id_of = || original.get("_id").map_or_else(String::new, |id| format!("{{_id: {id}}}"));
    let field = path.rsplit('.').next().unwrap_or(path);
    Ok(match modifier {
        Modifier::Set(value) => Outcome::Set(value.clone()),
        Modifier::SetOnInsert(value) => {
            if inserting {
                Outcome::Set(value.clone())
            } else {
                Outcome::Keep
            }
        }
        Modifier::Unset => {
            if current.is_some() {
                Outcome::Remove
            } else {
                Outcome::Keep
            }
        }
        Modifier::RenameFrom => {
            // The destination takes the value (or says why it can not) ; the source goes when it was taken.
            if current.is_some() && matches!(rename_source(original, path), Ok(Some(_))) {
                Outcome::Remove
            } else {
                Outcome::Keep
            }
        }
        Modifier::RenameTo(from) => match rename_source(original, from)? {
            None => Outcome::Keep,
            Some(value) => {
                if path_goes_through_list(original, path) {
                    return Err(Error::bad_value(format!(
                        "The destination field cannot be an array element, '{path}' in doc with _id: {} has an array field called '{}'",
                        original.get("_id").map(crate::order::shell).unwrap_or_default(),
                        list_on_path(original, path)
                    )));
                }
                Outcome::Set(value.clone())
            }
        },
        Modifier::Inc(by) | Modifier::Mul(by) => {
            let increment = matches!(modifier, Modifier::Inc(_));
            match current {
                None => Outcome::Set(if increment { by.to_bson() } else { zero_like(*by) }),
                Some(value) => {
                    let Some(number) = Number::of(value) else {
                        let operator = if increment { "$inc" } else { "$mul" };
                        return Err(Error::type_mismatch(format!(
                            "Cannot apply {operator} to a value of non-numeric type. {} has the field '{field}' of non-numeric type {}",
                            id_of(),
                            type_name(value)
                        )));
                    };
                    let result = if increment {
                        number::add(number, *by, Overflow::Fails)
                    } else {
                        number::multiply(number, *by, Overflow::Fails)
                    };
                    match result {
                        Some(result) => Outcome::Set(result.to_bson()),
                        None => {
                            let operator = if increment { "$inc" } else { "$mul" };
                            return Err(Error::bad_value(format!(
                                "Failed to apply {operator} operations to current value ((NumberLong){}) for document {}",
                                value,
                                id_of()
                            )));
                        }
                    }
                }
            }
        }
        Modifier::Min(value) | Modifier::Max(value) => match current {
            None => Outcome::Set(value.clone()),
            Some(existing) => {
                let order = compare(value, existing);
                let replace = if matches!(modifier, Modifier::Min(_)) {
                    order == Ordering::Less
                } else {
                    order == Ordering::Greater
                };
                if replace { Outcome::Set(value.clone()) } else { Outcome::Keep }
            }
        },
        Modifier::Push { each, position, sort, slice } => {
            let mut items = match current {
                None => Vec::new(),
                Some(Bson::Array(items)) => items.clone(),
                Some(other) => {
                    return Err(Error::bad_value(format!(
                        "The field '{field}' must be an array but is of type {} in document {}",
                        type_name(other),
                        id_of()
                    )));
                }
            };
            let at = match position {
                None => items.len(),
                Some(position) if *position >= 0 => usize::try_from(*position).unwrap_or(usize::MAX).min(items.len()),
                Some(position) => {
                    let back = usize::try_from(position.unsigned_abs()).unwrap_or(usize::MAX);
                    items.len().saturating_sub(back)
                }
            };
            for (offset, value) in each.iter().enumerate() {
                items.insert(at + offset, value.clone());
            }
            if let Some(sort) = sort {
                match sort {
                    PushSort::Value(descending) => items.sort_by(|left, right| {
                        let order = compare(left, right);
                        if *descending { order.reverse() } else { order }
                    }),
                    PushSort::Fields(spec) => items.sort_by(|left, right| {
                        // A value which is no document is sorted as `{ "": value }`, as MongoDB wraps it.
                        let wrap = |value: &Bson| match value {
                            Bson::Document(document) => document.clone(),
                            other => bson::doc! { "": other.clone() },
                        };
                        spec.compare_plain(&wrap(left), &wrap(right))
                    }),
                }
            }
            if let Some(slice) = slice {
                let length = i64::try_from(items.len()).unwrap_or(i64::MAX);
                if *slice >= 0 {
                    items.truncate(usize::try_from(*slice).unwrap_or(usize::MAX));
                } else if -*slice < length {
                    let drop = usize::try_from(length + slice).unwrap_or(0);
                    items.drain(..drop);
                }
            }
            Outcome::Set(Bson::Array(items))
        }
        Modifier::AddToSet(values) => {
            let mut items = match current {
                None => Vec::new(),
                Some(Bson::Array(items)) => items.clone(),
                Some(other) => {
                    return Err(Error::bad_value(format!(
                        "Cannot apply $addToSet to non-array field. Field named '{field}' has non-array type {}",
                        type_name(other)
                    )));
                }
            };
            let had = current.is_some();
            let before = items.len();
            for value in values {
                if !items.iter().any(|item| equal(item, value)) {
                    items.push(value.clone());
                }
            }
            if had && items.len() == before { Outcome::Keep } else { Outcome::Set(Bson::Array(items)) }
        }
        Modifier::Pull(condition) => match current {
            None => Outcome::Keep,
            Some(Bson::Array(items)) => {
                let mut kept = Vec::with_capacity(items.len());
                for item in items {
                    let pulled = match condition.as_ref() {
                        Pull::Equal(value) => equal(item, value),
                        Pull::Object(filter) => match item {
                            Bson::Document(inner) => filter.matches(inner)?,
                            _ => false,
                        },
                        Pull::Wrapped(filter) => {
                            let mut wrapped = Document::new();
                            wrapped.insert("", item.clone());
                            filter.matches(&wrapped)?
                        }
                    };
                    if !pulled {
                        kept.push(item.clone());
                    }
                }
                if kept.len() == items.len() { Outcome::Keep } else { Outcome::Set(Bson::Array(kept)) }
            }
            Some(_) => return Err(Error::bad_value("Cannot apply $pull to a non-array value")),
        },
        Modifier::PullAll(values) => match current {
            None => Outcome::Keep,
            Some(Bson::Array(items)) => {
                let kept: Vec<Bson> =
                    items.iter().filter(|item| !values.iter().any(|value| equal(item, value))).cloned().collect();
                if kept.len() == items.len() { Outcome::Keep } else { Outcome::Set(Bson::Array(kept)) }
            }
            Some(_) => {
                return Err(Error::bad_value("$pullAll requires an array argument but was given a non-array value"));
            }
        },
        Modifier::Pop(last) => match current {
            None => Outcome::Keep,
            Some(Bson::Array(items)) => {
                if items.is_empty() {
                    Outcome::Keep
                } else {
                    let mut items = items.clone();
                    if *last {
                        items.pop();
                    } else {
                        items.remove(0);
                    }
                    Outcome::Set(Bson::Array(items))
                }
            }
            Some(other) => {
                return Err(Error::type_mismatch(format!(
                    "Path '{path}' contains an element of non-array type '{}'",
                    type_name(other)
                )));
            }
        },
        Modifier::CurrentDate(timestamp) => Outcome::Set(if *timestamp {
            let seconds = u32::try_from(context.now.timestamp_millis() / 1000).unwrap_or(0);
            Bson::Timestamp(bson::Timestamp { time: seconds, increment: 1 })
        } else {
            Bson::DateTime(context.now)
        }),
        Modifier::Bit(operations) => {
            let mut value = match current {
                None => Number::Int(0),
                Some(existing) => match Number::of(existing) {
                    Some(number @ (Number::Int(_) | Number::Long(_))) => number,
                    _ => {
                        return Err(Error::bad_value(format!(
                            "Cannot apply $bit to a value of non-integral type.{} has the field {field} of non-integer type {}",
                            id_of(),
                            current.map(type_name).unwrap_or("missing")
                        )));
                    }
                },
            };
            for (op, operand) in operations {
                value = match (value, *operand) {
                    (Number::Int(left), Number::Int(right)) => Number::Int(match op {
                        BitOp::And => left & right,
                        BitOp::Or => left | right,
                        BitOp::Xor => left ^ right,
                    }),
                    (left, right) => {
                        let (left, right) = (left.truncated_long().unwrap_or(0), right.truncated_long().unwrap_or(0));
                        Number::Long(match op {
                            BitOp::And => left & right,
                            BitOp::Or => left | right,
                            BitOp::Xor => left ^ right,
                        })
                    }
                };
            }
            Outcome::Set(value.to_bson())
        }
    })
}

/// Whether a dotted path goes through a list of a document.
fn path_goes_through_list(document: &Document, path: &str) -> bool {
    !list_on_path(document, path).is_empty()
}

/// The name of the first list a dotted path goes through (empty when none).
fn list_on_path(document: &Document, path: &str) -> String {
    let parts: Vec<&str> = path.split('.').collect();
    let mut current = document;
    for (at, part) in parts.iter().enumerate() {
        match current.get(*part) {
            Some(Bson::Document(inner)) => current = inner,
            Some(Bson::Array(_)) if at + 1 < parts.len() => return (*part).to_owned(),
            _ => break,
        }
    }
    String::new()
}

/// The zero of the type of a number : what `$mul` makes of a missing field.
fn zero_like(number: Number) -> Bson {
    match number {
        Number::Int(_) => Bson::Int32(0),
        Number::Long(_) => Bson::Int64(0),
        Number::Double(_) => Bson::Double(0.0),
        Number::Decimal(_) => Bson::Decimal128(number::Dec::of_i64(0).to_decimal128()),
    }
}

/// Whether two documents are the same, byte for byte : an update which changes nothing modifies nothing.
#[must_use]
pub fn unchanged(before: &Document, after: &Document) -> bool {
    before.len() == after.len() && before.to_vec().ok() == after.to_vec().ok()
}

#[cfg(test)]
#[allow(clippy::needless_pass_by_value, clippy::redundant_clone)]
mod tests {
    use bson::{bson, doc};

    use super::*;

    fn update(document: Document, modifications: Document) -> Document {
        Update::parse(&modifications.into())
            .expect("an update")
            .apply(&document, &Context { now: bson::DateTime::from_millis(5), positional: None }, false)
            .expect("applied")
    }

    fn refused(document: Document, modifications: Document) -> Error {
        match Update::parse(&modifications.into()) {
            Ok(update) => update.apply(&document, &Context::default(), false).expect_err("refused"),
            Err(error) => error,
        }
    }

    #[test]
    fn new_fields_come_in_the_order_of_their_names() {
        let updated =
            update(doc! { "_id": 1, "z": 0 }, doc! { "$set": { "b": 1, "a": 1, "z": 2 }, "$inc": { "c": 1 } });
        assert_eq!(updated, doc! { "_id": 1, "z": 2, "a": 1, "b": 1, "c": 1 });
        let updated = update(doc! { "_id": 1 }, doc! { "$set": { "x.10": 1, "x.9": 1, "x.b": 1 } });
        assert_eq!(updated, doc! { "_id": 1, "x": { "9": 1, "10": 1, "b": 1 } });
    }

    #[test]
    fn set_unset_and_places_in_lists() {
        assert_eq!(
            update(doc! { "_id": 1, "a": { "b": 1 } }, doc! { "$set": { "a.c": 2 } }),
            doc! { "_id": 1, "a": { "b": 1, "c": 2 } }
        );
        assert_eq!(
            update(doc! { "_id": 1, "l": [1] }, doc! { "$set": { "l.2": 3 } }),
            doc! { "_id": 1, "l": [1, null, 3] }
        );
        assert_eq!(
            update(doc! { "_id": 1, "l": [1, 2] }, doc! { "$unset": { "l.0": "" } }),
            doc! { "_id": 1, "l": [null, 2] }
        );
        assert_eq!(
            update(doc! { "_id": 1, "a": 1, "b": 2 }, doc! { "$unset": { "a": 1, "x": 1 } }),
            doc! { "_id": 1, "b": 2 }
        );
        assert_eq!(
            update(doc! { "_id": 1, "l": [{ "a": 1 }] }, doc! { "$set": { "l.0.b": 2 } }),
            doc! { "_id": 1, "l": [{ "a": 1, "b": 2 }] }
        );
        assert_eq!(refused(doc! { "_id": 1, "a": 5 }, doc! { "$set": { "a.b": 1 } }).code(), Some(28));
        assert_eq!(refused(doc! { "_id": 1, "l": [] }, doc! { "$set": { "l.x": 1 } }).code(), Some(28));
        assert_eq!(refused(doc! { "_id": 1 }, doc! { "$set": { "_id": 2 } }).code(), Some(66));
        assert_eq!(update(doc! { "_id": 1 }, doc! { "$set": { "_id": 1 } }), doc! { "_id": 1 });
    }

    #[test]
    fn conflicts_and_unknown_operators() {
        assert_eq!(refused(doc! {}, doc! { "$set": { "a": 1 }, "$inc": { "a": 1 } }).code(), Some(40));
        assert_eq!(refused(doc! {}, doc! { "$set": { "a": 1, "a.b": 1 } }).code(), Some(40));
        assert_eq!(refused(doc! {}, doc! { "$foo": { "a": 1 } }).code(), Some(9));
        assert_eq!(refused(doc! {}, doc! { "$set": 1 }).code(), Some(9));
        assert_eq!(refused(doc! {}, doc! { "$set": { "a..b": 1 } }).code(), Some(56));
        assert_eq!(update(doc! { "_id": 1 }, doc! { "$set": {} }), doc! { "_id": 1 });
    }

    #[test]
    fn arithmetic_minimum_and_maximum() {
        assert_eq!(
            update(doc! { "_id": 1, "n": 1 }, doc! { "$inc": { "n": 2, "m": 5 } }),
            doc! { "_id": 1, "n": 3, "m": 5 }
        );
        assert_eq!(
            update(doc! { "_id": 1, "n": i32::MAX }, doc! { "$inc": { "n": 1 } }),
            doc! { "_id": 1, "n": 2_147_483_648_i64 }
        );
        assert_eq!(
            update(doc! { "_id": 1, "n": 2 }, doc! { "$mul": { "n": 2.5, "z": 3_i64 } }),
            doc! { "_id": 1, "n": 5.0, "z": 0_i64 }
        );
        assert_eq!(refused(doc! { "_id": 1, "n": "x" }, doc! { "$inc": { "n": 1 } }).code(), Some(14));
        assert_eq!(refused(doc! { "_id": 1 }, doc! { "$inc": { "n": "x" } }).code(), Some(14));
        assert_eq!(refused(doc! { "_id": 1, "n": i64::MAX }, doc! { "$inc": { "n": 1 } }).code(), Some(2));
        assert_eq!(
            update(doc! { "_id": 1, "n": 5 }, doc! { "$min": { "n": 3 }, "$max": { "m": 1 } }),
            doc! { "_id": 1, "n": 3, "m": 1 }
        );
        assert_eq!(update(doc! { "_id": 1, "n": 5 }, doc! { "$max": { "n": 3 } }), doc! { "_id": 1, "n": 5 });
    }

    #[test]
    fn lists() {
        assert_eq!(update(doc! { "_id": 1 }, doc! { "$push": { "l": 1 } }), doc! { "_id": 1, "l": [1] });
        assert_eq!(
            update(
                doc! { "_id": 1, "l": [5, 1] },
                doc! { "$push": { "l": { "$each": [3, 4], "$sort": 1, "$slice": -3 } } }
            ),
            doc! { "_id": 1, "l": [3, 4, 5] }
        );
        assert_eq!(
            update(doc! { "_id": 1, "l": [1, 2] }, doc! { "$push": { "l": { "$each": [9], "$position": 1 } } }),
            doc! { "_id": 1, "l": [1, 9, 2] }
        );
        assert_eq!(
            update(
                doc! { "_id": 1, "l": [{ "s": 2 }, { "s": 1 }] },
                doc! { "$push": { "l": { "$each": [], "$sort": { "s": 1 } } } }
            ),
            doc! { "_id": 1, "l": [{ "s": 1 }, { "s": 2 }] }
        );
        assert_eq!(refused(doc! { "_id": 1, "l": 1 }, doc! { "$push": { "l": 1 } }).code(), Some(2));
        assert_eq!(
            update(doc! { "_id": 1, "l": [1, 2] }, doc! { "$addToSet": { "l": { "$each": [2, 3, 3] } } }),
            doc! { "_id": 1, "l": [1, 2, 3] }
        );
        assert_eq!(
            update(doc! { "_id": 1, "l": [1, 2, 3, 2] }, doc! { "$pull": { "l": 2 } }),
            doc! { "_id": 1, "l": [1, 3] }
        );
        assert_eq!(
            update(doc! { "_id": 1, "l": [1, 5, 9] }, doc! { "$pull": { "l": { "$gte": 5 } } }),
            doc! { "_id": 1, "l": [1] }
        );
        assert_eq!(
            update(doc! { "_id": 1, "l": [{ "a": 1, "b": 1 }, { "a": 2 }, 3] }, doc! { "$pull": { "l": { "a": 1 } } }),
            doc! { "_id": 1, "l": [{ "a": 2 }, 3] }
        );
        assert_eq!(
            update(doc! { "_id": 1, "l": [1, 2, 3] }, doc! { "$pullAll": { "l": [1, 3] } }),
            doc! { "_id": 1, "l": [2] }
        );
        assert_eq!(
            update(doc! { "_id": 1, "l": [1, 2, 3] }, doc! { "$pop": { "l": -1 } }),
            doc! { "_id": 1, "l": [2, 3] }
        );
        assert_eq!(
            update(doc! { "_id": 1, "l": [1, 2, 3] }, doc! { "$pop": { "l": 1 } }),
            doc! { "_id": 1, "l": [1, 2] }
        );
    }

    #[test]
    fn rename_current_date_and_bits() {
        assert_eq!(
            update(doc! { "_id": 1, "a": 1, "b": 2 }, doc! { "$rename": { "a": "z" } }),
            doc! { "_id": 1, "b": 2, "z": 1 }
        );
        assert_eq!(
            update(doc! { "_id": 1, "a": 1, "b": 2 }, doc! { "$rename": { "a": "b" } }),
            doc! { "_id": 1, "b": 1 }
        );
        assert_eq!(update(doc! { "_id": 1, "b": 2 }, doc! { "$rename": { "a": "z" } }), doc! { "_id": 1, "b": 2 });
        assert_eq!(
            update(doc! { "_id": 1, "o": { "x": 1 } }, doc! { "$rename": { "o.x": "o.y" } }),
            doc! { "_id": 1, "o": { "y": 1 } }
        );
        assert_eq!(
            update(doc! { "_id": 1 }, doc! { "$currentDate": { "d": true } }),
            doc! { "_id": 1, "d": Bson::DateTime(bson::DateTime::from_millis(5)) }
        );
        assert_eq!(
            update(doc! { "_id": 1, "n": 13 }, doc! { "$bit": { "n": { "and": 10 } } }),
            doc! { "_id": 1, "n": 8 }
        );
    }

    #[test]
    fn replacements_keep_the_id_first() {
        let replaced = Update::replacement(&doc! { "b": 1, "_id": 7 })
            .expect("a replacement")
            .apply(&doc! { "_id": 7, "a": 1 }, &Context::default(), false)
            .expect("replaced");
        assert_eq!(replaced, doc! { "_id": 7, "b": 1 });
        let error = Update::replacement(&doc! { "_id": 8 }).expect("a replacement").apply(
            &doc! { "_id": 7 },
            &Context::default(),
            false,
        );
        assert_eq!(error.map_err(|error| error.code()).err(), Some(Some(66)));
        assert!(Update::replacement(&doc! { "$set": { "a": 1 } }).is_err());
    }

    #[test]
    fn upserts_take_the_equalities_of_their_filter() {
        let update =
            Update::parse(&doc! { "$set": { "c": 1 }, "$setOnInsert": { "created": true } }.into()).expect("an update");
        let inserted =
            Upsert::document(&doc! { "b": 2, "a.x": 1, "n": { "$gt": 1 } }, &update, &Context::default(), || bson!(99))
                .expect("a document");
        assert_eq!(inserted, doc! { "_id": 99, "a": { "x": 1 }, "b": 2, "c": 1, "created": true });
        let with_id =
            Upsert::document(&doc! { "_id": 5 }, &update, &Context::default(), || bson!(99)).expect("a document");
        assert_eq!(with_id.get("_id"), Some(&bson!(5)));
        let replacement = Update::replacement(&doc! { "x": 1 }).expect("a replacement");
        assert_eq!(
            Upsert::document(&doc! { "_id": 3, "y": 2 }, &replacement, &Context::default(), || bson!(99))
                .expect("a document"),
            doc! { "_id": 3, "x": 1 }
        );
        // `$setOnInsert` does nothing on an update.
        assert_eq!(
            update.apply(&doc! { "_id": 1 }, &Context::default(), false).expect("updated"),
            doc! { "_id": 1, "c": 1 }
        );
    }

    #[test]
    fn updates_made_of_a_pipeline() {
        let update = Update::parse(&Modifications::Pipeline(vec![
            doc! { "$set": { "total": { "$add": ["$a", "$b"] } } },
            doc! { "$unset": "a" },
        ]))
        .expect("an update");
        assert_eq!(
            update.apply(&doc! { "_id": 1, "a": 1, "b": 2 }, &Context::default(), false).expect("updated"),
            doc! { "_id": 1, "b": 2, "total": 3 }
        );
        assert!(Update::parse(&Modifications::Pipeline(vec![doc! { "$group": { "_id": 1 } }])).is_err());
    }

    #[test]
    fn the_positional_operator_stands_for_the_element_the_query_matched() {
        let at = |document: Document, modifications: Document, place: Option<usize>| {
            Update::parse(&modifications.into()).expect("an update").apply(
                &document,
                &Context { now: bson::DateTime::from_millis(5), positional: place },
                false,
            )
        };
        let codes =
            doc! { "_id": 1, "mfa": { "codes": [{ "hash": "a", "used": false }, { "hash": "b", "used": false }] } };
        let spend = doc! { "$set": { "mfa.codes.$.used": true, "mfa.codes.$.usedAt": 7 }, "$inc": { "spent": 1 } };
        assert_eq!(
            Update::parse(&spend.clone().into()).expect("an update").positional_path().as_deref(),
            Some("mfa.codes")
        );
        assert_eq!(
            at(codes.clone(), spend.clone(), Some(1)).expect("updated"),
            doc! { "_id": 1, "mfa": { "codes": [
                { "hash": "a", "used": false },
                { "hash": "b", "used": true, "usedAt": 7 },
            ] }, "spent": 1 }
        );
        // A list of values, and the other operators on the element.
        assert_eq!(
            at(doc! { "l": [3, 5, 7] }, doc! { "$set": { "l.$": 6 } }, Some(1)).expect("updated"),
            doc! { "l": [3, 6, 7] }
        );
        assert_eq!(
            at(doc! { "l": [3, 5, 7] }, doc! { "$inc": { "l.$": 10 } }, Some(2)).expect("updated"),
            doc! { "l": [3, 5, 17] }
        );
        assert_eq!(
            at(doc! { "l": [3, 5] }, doc! { "$unset": { "l.$": "" } }, Some(0)).expect("updated"),
            doc! { "l": [null, 5] }
        );
        assert_eq!(
            at(doc! { "l": [{ "t": [1] }, { "t": [] }] }, doc! { "$push": { "l.$.t": 2 } }, Some(0)).expect("updated"),
            doc! { "l": [{ "t": [1, 2] }, { "t": [] }] }
        );
        // An update without the operator stands for no element.
        assert_eq!(Update::parse(&doc! { "$set": { "l.0": 1 } }.into()).expect("an update").positional_path(), None);
        assert_eq!(Update::replacement(&doc! { "l": 1 }).expect("a replacement").positional_path(), None);

        // No element : MongoDB's words, code 2 ; no list there either.
        let none = at(codes.clone(), spend.clone(), None).expect_err("no element");
        assert_eq!((none.code(), none.to_string().contains(NO_POSITIONAL_MATCH)), (Some(2), true), "{none}");
        for document in [doc! { "_id": 1 }, doc! { "_id": 1, "mfa": { "codes": { "hash": "a" } } }] {
            let error = at(document.clone(), spend.clone(), Some(0)).expect_err("no list");
            assert_eq!((error.code(), error.to_string().contains(NO_POSITIONAL_MATCH)), (Some(2), true), "{document}");
        }
        // An upsert which inserts has no element to stand for.
        let update = Update::parse(&spend.into()).expect("an update");
        let error =
            Upsert::document(&doc! { "_id": 2 }, &update, &Context::default(), || bson!(9)).expect_err("inserted");
        assert_eq!(error.code(), Some(2));

        // The paths MongoDB refuses, and the forms of `arrayFilters` left to MongoDB.
        for (modifications, words) in [
            (doc! { "$set": { "a.$.b.$": 1 } }, "Too many positional (i.e. '$') elements found in path 'a.$.b.$'"),
            (
                doc! { "$set": { "$.a": 1 } },
                "Cannot have positional (i.e. '$') element in the first position in path '$.a'",
            ),
            (doc! { "$rename": { "a.$.b": "c" } }, "The source field for $rename may not be dynamic: a.$.b"),
            (doc! { "$rename": { "c": "a.$.b" } }, "The destination field for $rename may not be dynamic: a.$.b"),
        ] {
            let error = refused(doc! { "_id": 1 }, modifications.clone());
            assert_eq!((error.code(), error.to_string().contains(words)), (Some(2), true), "{modifications} : {error}");
        }
        for path in ["a.$[].b", "a.$[x].b"] {
            assert!(
                matches!(Update::parse(&doc! { "$set": { path: 1 } }.into()), Err(Error::Unsupported { .. })),
                "{path}"
            );
        }
    }

    #[test]
    fn a_document_which_does_not_change_is_seen() {
        assert!(unchanged(&doc! { "a": 1 }, &doc! { "a": 1 }));
        assert!(!unchanged(&doc! { "a": 1 }, &doc! { "a": 1.0 }));
    }
}
