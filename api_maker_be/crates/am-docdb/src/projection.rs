//! Projections : what a find gives back of each document (`{ a: 1, "b.c": 1 }`, `{ secret: 0 }`,
//! `{ list: { $slice: 5 } }`), and the stages `$project`, `$addFields` (`$set`) and `$unset` of a pipeline.
//!
//! The rules are MongoDB's (4.4 and later, where a find takes the projections of the aggregation framework) :
//!
//! - an inclusion keeps the listed fields in the order of the document, then adds the computed ones in the order
//!   they are written ; `_id` is kept unless it is excluded ;
//! - an exclusion removes the listed fields ;
//! - through a list, a path is applied to each document of the list ; an inclusion leaves out the elements which
//!   are no documents ;
//! - inclusions and exclusions can not be mixed (but `_id`) ; two paths can not overlap.

use bson::{Bson, Document};

use crate::expr::{self, Expression, Variables};
use crate::filter::Filter;
use crate::{Error, Result};

/// A parsed projection.
#[derive(Debug, Clone)]
pub struct Projection {
    mode: Mode,
    tree: Tree,
    /// `_id` is left out (`_id: 0`).
    id_excluded: bool,
}

/// Whether the projection lists what is kept or what is removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Inclusion,
    Exclusion,
}

/// The fields of one level, in the order they are written.
#[derive(Debug, Clone, Default)]
struct Tree {
    fields: Vec<(String, Node)>,
}

#[derive(Debug, Clone)]
enum Node {
    Include,
    Exclude,
    Sub(Tree),
    Computed(Box<Expression>),
    /// `$slice` of a find : skip that many (from the end when negative), keep that many.
    Slice {
        skip: Option<i64>,
        limit: i64,
    },
    /// `$elemMatch` of a find : the first element which matches.
    ElemMatch(Box<Filter>),
}

impl Tree {
    fn get(&self, name: &str) -> Option<&Node> {
        self.fields.iter().find(|(field, _)| field == name).map(|(_, node)| node)
    }

    /// The node of a dotted path, made where it is not yet ; an overlap is refused (31250).
    fn insert(&mut self, path: &str, node: Node) -> Result<()> {
        let (first, rest) = match path.split_once('.') {
            Some((first, rest)) => (first, Some(rest)),
            None => (path, None),
        };
        let position = self.fields.iter().position(|(field, _)| field == first);
        match rest {
            None => {
                if position.is_some() {
                    return Err(Error::location(31250, format!("Path collision at {path}")));
                }
                self.fields.push((first.to_owned(), node));
            }
            Some(rest) => match position {
                Some(at) => match &mut self.fields[at].1 {
                    Node::Sub(tree) => tree.insert(rest, node)?,
                    _ => {
                        return Err(Error::location(
                            31250,
                            format!("Path collision at {path} remaining portion {rest}"),
                        ));
                    }
                },
                None => {
                    let mut tree = Tree::default();
                    tree.insert(rest, node)?;
                    self.fields.push((first.to_owned(), Node::Sub(tree)));
                }
            },
        }
        Ok(())
    }
}

/// Where a projection is used : a find takes `$slice` and `$elemMatch`, `$project` does not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The projection of a find.
    Find,
    /// The stage `$project`.
    Project,
}

impl Projection {
    /// Parses a projection.
    ///
    /// # Errors
    ///
    /// An inclusion and an exclusion together (31253, 31254), overlapping paths (31250), an empty `$project`
    /// (51272), what this crate does not run (`$`, `$meta`).
    pub fn parse(spec: &Document, kind: Kind) -> Result<Self> {
        let mut tree = Tree::default();
        let mut mode: Option<Mode> = None;
        let mut id_excluded = false;
        parse_level(spec, "", kind, &mut tree, &mut mode, &mut id_excluded)?;
        if kind == Kind::Project && spec.is_empty() {
            return Err(Error::location(
                51272,
                "Invalid $project :: caused by :: projection specification must have at least one field",
            ));
        }
        // `{ _id: 1 }` alone includes `_id` alone ; `{ _id: 0 }` alone excludes ; a projection of `$slice` alone excludes
        // nothing.
        let id_included = matches!(
            spec.get("_id"),
            Some(value @ (Bson::Boolean(_) | Bson::Int32(_) | Bson::Int64(_) | Bson::Double(_) | Bson::Decimal128(_)))
                if crate::order::truthy(Some(value))
        );
        let mode = mode.unwrap_or(if id_included { Mode::Inclusion } else { Mode::Exclusion });
        Ok(Self { mode, tree, id_excluded })
    }

    /// Whether a condition on `path` matches the same documents before this projection as after it : the path is
    /// kept as it is (an inclusion), or not touched (an exclusion). A `$match` on such a path is moved before the
    /// projection, as MongoDB moves it.
    #[must_use]
    pub fn keeps(&self, path: &str) -> bool {
        let parts: Vec<&str> = path.split('.').collect();
        if parts.first() == Some(&"_id") && !self.tree.fields.iter().any(|(name, _)| name == "_id") {
            return !self.id_excluded;
        }
        match self.mode {
            Mode::Inclusion => {
                let mut tree = &self.tree;
                for (at, part) in parts.iter().enumerate() {
                    match tree.get(part) {
                        Some(Node::Include) => return true,
                        Some(Node::Sub(sub)) if at + 1 < parts.len() => tree = sub,
                        _ => return false,
                    }
                }
                false
            }
            Mode::Exclusion => {
                let mut tree = &self.tree;
                for (at, part) in parts.iter().enumerate() {
                    match tree.get(part) {
                        None => return true,
                        Some(Node::Sub(sub)) if at + 1 < parts.len() => tree = sub,
                        _ => return false,
                    }
                }
                false
            }
        }
    }

    /// The projection of one document. `variables` : `$$NOW` and those of a pipeline.
    ///
    /// # Errors
    ///
    /// A computed field whose expression fails.
    pub fn apply(&self, document: &Document, variables: &Variables) -> Result<Document> {
        let root = Bson::Document(document.clone());
        match self.mode {
            Mode::Inclusion => {
                let mut out = include(document, &self.tree, &root, variables)?;
                if !self.id_excluded
                    && !out.contains_key("_id")
                    && let Some(id) = document.get("_id")
                {
                    // `_id` first, as it is in the document.
                    let mut with_id = Document::new();
                    with_id.insert("_id", id.clone());
                    with_id.extend(out);
                    out = with_id;
                }
                if self.id_excluded {
                    out.remove("_id");
                }
                Ok(out)
            }
            Mode::Exclusion => {
                let mut out = exclude(document, &self.tree, &root, variables)?;
                if self.id_excluded {
                    out.remove("_id");
                }
                Ok(out)
            }
        }
    }
}

fn parse_level(
    spec: &Document,
    prefix: &str,
    kind: Kind,
    tree: &mut Tree,
    mode: &mut Option<Mode>,
    id_excluded: &mut bool,
) -> Result<()> {
    for (name, value) in spec {
        let path = if prefix.is_empty() { name.clone() } else { format!("{prefix}.{name}") };
        if name.is_empty() || name.split('.').any(str::is_empty) {
            return Err(Error::location(40352, "FieldPath cannot be constructed with empty string"));
        }
        if name.ends_with(".$") || name == "$" || name.contains(".$.") {
            return Err(Error::unsupported("projection", format!("the positional operator ({path})")));
        }
        if name.starts_with('$') {
            return Err(Error::location(
                16410,
                "FieldPath field names may not start with '$'. Consider using $getField or $setField.",
            ));
        }
        let node = match value {
            Bson::Boolean(_) | Bson::Int32(_) | Bson::Int64(_) | Bson::Double(_) | Bson::Decimal128(_) => {
                let included = crate::order::truthy(Some(value));
                if path == "_id" {
                    if !included {
                        *id_excluded = true;
                    }
                    continue;
                }
                if included {
                    set_mode(mode, Mode::Inclusion, &path)?;
                    Node::Include
                } else {
                    set_mode(mode, Mode::Exclusion, &path)?;
                    Node::Exclude
                }
            }
            Bson::Document(inner) if inner.keys().next().is_some_and(|first| first.starts_with('$')) => {
                let (operator, argument) =
                    inner.iter().next().map_or(("", &Bson::Null), |(key, value)| (key.as_str(), value));
                match operator {
                    "$slice" if kind == Kind::Find && inner.len() == 1 => parse_slice(argument)?,
                    "$elemMatch" if kind == Kind::Find && inner.len() == 1 => {
                        let Bson::Document(filter) = argument else {
                            return Err(Error::bad_value("elemMatch: Invalid argument, object required."));
                        };
                        if path.contains('.') {
                            return Err(Error::location(31275, "Cannot use $elemMatch projection on a nested field."));
                        }
                        set_mode(mode, Mode::Inclusion, &path)?;
                        Node::ElemMatch(Box::new(Filter::parse(filter)?))
                    }
                    "$meta" => return Err(Error::unsupported("projection", format!("$meta ({path})"))),
                    _ => {
                        if *mode == Some(Mode::Exclusion) {
                            return Err(Error::location(
                                31252,
                                "Cannot use expression other than $meta in exclusion projection",
                            ));
                        }
                        set_mode(mode, Mode::Inclusion, &path)?;
                        Node::Computed(Box::new(expr::parse(value)?))
                    }
                }
            }
            Bson::Document(inner) => {
                if inner.is_empty() {
                    return Err(Error::location(
                        51270,
                        format!("An empty sub-projection is not a valid value. Found empty object at path {path}"),
                    ));
                }
                parse_level(inner, &path, kind, tree, mode, id_excluded)?;
                continue;
            }
            other => {
                // A literal or a path : a computed field.
                if *mode == Some(Mode::Exclusion) {
                    return Err(Error::location(
                        31252,
                        "Cannot use expression other than $meta in exclusion projection",
                    ));
                }
                set_mode(mode, Mode::Inclusion, &path)?;
                Node::Computed(Box::new(expr::parse(other)?))
            }
        };
        tree.insert(&path, node)?;
    }
    Ok(())
}

/// The mode of a projection, once a field says it ; a field of the other mode is refused.
fn set_mode(mode: &mut Option<Mode>, wanted: Mode, path: &str) -> Result<()> {
    match *mode {
        Some(existing) if existing != wanted => Err(match wanted {
            Mode::Exclusion => {
                Error::location(31254, format!("Cannot do exclusion on field {path} in inclusion projection"))
            }
            Mode::Inclusion => {
                Error::location(31253, format!("Cannot do inclusion on field {path} in exclusion projection"))
            }
        }),
        _ => {
            *mode = Some(wanted);
            Ok(())
        }
    }
}

fn parse_slice(argument: &Bson) -> Result<Node> {
    let whole = |value: &Bson| -> Option<i64> {
        crate::number::Number::of(value).and_then(crate::number::Number::truncated_long)
    };
    match argument {
        Bson::Array(items) => {
            if items.len() != 2 {
                return Err(Error::location(28724, "First argument to $slice must be an array"));
            }
            let skip = whole(&items[0]).ok_or_else(|| Error::location(28724, "$slice only supports numbers"))?;
            let limit = whole(&items[1]).ok_or_else(|| Error::location(28724, "$slice only supports numbers"))?;
            if limit <= 0 {
                return Err(Error::location(31120, "$slice limit must be positive"));
            }
            Ok(Node::Slice { skip: Some(skip), limit })
        }
        other => {
            let limit = whole(other)
                .ok_or_else(|| Error::location(28724, "$slice only supports numbers and [skip, limit] arrays"))?;
            Ok(Node::Slice { skip: None, limit })
        }
    }
}

/// The fields of a document an inclusion keeps, then its computed fields.
fn include(document: &Document, tree: &Tree, root: &Bson, variables: &Variables) -> Result<Document> {
    let mut out = Document::new();
    for (name, value) in document {
        match tree.get(name) {
            Some(Node::Include) => {
                out.insert(name.clone(), value.clone());
            }
            Some(Node::Sub(sub)) => {
                if let Some(projected) = include_value(value, sub, root, variables)? {
                    out.insert(name.clone(), projected);
                }
            }
            Some(Node::Slice { skip, limit }) => {
                out.insert(name.clone(), slice(value, *skip, *limit));
            }
            Some(Node::ElemMatch(filter)) => {
                if let Bson::Array(items) = value {
                    for item in items {
                        let matched = match item {
                            Bson::Document(inner) => filter.matches_with(inner, variables)?,
                            Bson::Array(nested) => {
                                filter.matches_with(&crate::filter::list_as_document(nested), variables)?
                            }
                            _ => false,
                        };
                        if matched {
                            out.insert(name.clone(), Bson::Array(vec![item.clone()]));
                            break;
                        }
                    }
                }
            }
            _ => {}
        }
    }
    add_computed(&mut out, tree, root, variables)?;
    Ok(out)
}

/// What an inclusion keeps of a value under a level of the projection : a document is projected, a list
/// element by element (what is no document is left out), anything else is left out.
fn include_value(value: &Bson, tree: &Tree, root: &Bson, variables: &Variables) -> Result<Option<Bson>> {
    Ok(match value {
        Bson::Document(inner) => Some(Bson::Document(include(inner, tree, root, variables)?)),
        Bson::Array(items) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                if let Some(projected) = include_value(item, tree, root, variables)? {
                    out.push(projected);
                }
            }
            Some(Bson::Array(out))
        }
        _ => {
            // A scalar under a level with computed fields gets them (as MongoDB : the scalar is replaced).
            if tree.fields.iter().any(|(_, node)| matches!(node, Node::Computed(_))) {
                let mut out = Document::new();
                add_computed(&mut out, tree, root, variables)?;
                Some(Bson::Document(out))
            } else {
                None
            }
        }
    })
}

/// Adds the computed fields of a level (and of its sub levels which are not in the document yet).
fn add_computed(out: &mut Document, tree: &Tree, root: &Bson, variables: &Variables) -> Result<()> {
    for (name, node) in &tree.fields {
        match node {
            Node::Computed(expression) => match expression.evaluate(root, variables)? {
                Some(value) => {
                    out.insert(name.clone(), value);
                }
                None => {
                    out.remove(name);
                }
            },
            Node::Sub(sub) if !out.contains_key(name) && has_computed(sub) => {
                let mut inner = Document::new();
                add_computed(&mut inner, sub, root, variables)?;
                out.insert(name.clone(), Bson::Document(inner));
            }
            _ => {}
        }
    }
    Ok(())
}

fn has_computed(tree: &Tree) -> bool {
    tree.fields.iter().any(|(_, node)| match node {
        Node::Computed(_) => true,
        Node::Sub(sub) => has_computed(sub),
        _ => false,
    })
}

/// A document without the fields an exclusion lists ; `$slice` applied.
fn exclude(document: &Document, tree: &Tree, root: &Bson, variables: &Variables) -> Result<Document> {
    let mut out = Document::new();
    for (name, value) in document {
        match tree.get(name) {
            Some(Node::Exclude) => {}
            Some(Node::Sub(sub)) => {
                out.insert(name.clone(), exclude_value(value, sub, root, variables)?);
            }
            Some(Node::Slice { skip, limit }) => {
                out.insert(name.clone(), slice(value, *skip, *limit));
            }
            _ => {
                out.insert(name.clone(), value.clone());
            }
        }
    }
    Ok(out)
}

fn exclude_value(value: &Bson, tree: &Tree, root: &Bson, variables: &Variables) -> Result<Bson> {
    Ok(match value {
        Bson::Document(inner) => Bson::Document(exclude(inner, tree, root, variables)?),
        Bson::Array(items) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                out.push(exclude_value(item, tree, root, variables)?);
            }
            Bson::Array(out)
        }
        other => other.clone(),
    })
}

/// `$slice` of a find.
fn slice(value: &Bson, skip: Option<i64>, limit: i64) -> Bson {
    let Bson::Array(items) = value else { return value.clone() };
    let length = i64::try_from(items.len()).unwrap_or(i64::MAX);
    let (start, count) = match skip {
        None => {
            if limit >= 0 {
                (0, limit)
            } else {
                ((length + limit).max(0), -limit)
            }
        }
        Some(skip) => {
            let start = if skip < 0 { (length + skip).max(0) } else { skip.min(length) };
            (start, limit)
        }
    };
    let start = usize::try_from(start).unwrap_or(0);
    let count = usize::try_from(count).unwrap_or(usize::MAX);
    Bson::Array(items.iter().skip(start).take(count).cloned().collect())
}

// ───────────────────────────────────────────── $addFields, $unset ─────────────────────────────────────────────

/// The stage `$addFields` (`$set`) : each field computed and set, in the order written ; a dotted path is set in
/// each document of a list it goes through.
#[derive(Debug, Clone)]
pub struct AddFields {
    tree: Tree,
}

impl AddFields {
    /// Parses `$addFields`.
    ///
    /// # Errors
    ///
    /// An expression MongoDB refuses ; overlapping paths.
    pub fn parse(spec: &Document) -> Result<Self> {
        let mut tree = Tree::default();
        parse_computed(spec, "", &mut tree)?;
        Ok(Self { tree })
    }

    /// Whether a condition on `path` matches the same documents before these fields are set as after : no field
    /// set is the path, inside it, or around it.
    #[must_use]
    pub fn keeps(&self, path: &str) -> bool {
        let mut tree = &self.tree;
        for part in path.split('.') {
            match tree.get(part) {
                None => return true,
                Some(Node::Sub(sub)) => tree = sub,
                Some(_) => return false,
            }
        }
        // The path is a document some of whose fields are set.
        false
    }

    /// The document with its fields set.
    ///
    /// # Errors
    ///
    /// An expression which fails.
    pub fn apply(&self, document: &Document, variables: &Variables) -> Result<Document> {
        let root = Bson::Document(document.clone());
        let mut out = document.clone();
        set_computed(&mut out, &self.tree, &root, variables)?;
        Ok(out)
    }
}

fn parse_computed(spec: &Document, prefix: &str, tree: &mut Tree) -> Result<()> {
    for (name, value) in spec {
        let path = if prefix.is_empty() { name.clone() } else { format!("{prefix}.{name}") };
        if name.starts_with('$') {
            return Err(Error::location(
                16410,
                "FieldPath field names may not start with '$'. Consider using $getField or $setField.",
            ));
        }
        if name.is_empty() || name.split('.').any(str::is_empty) {
            return Err(Error::location(40352, "FieldPath cannot be constructed with empty string"));
        }
        match value {
            Bson::Document(inner)
                if !inner.is_empty() && !inner.keys().next().is_some_and(|first| first.starts_with('$')) =>
            {
                parse_computed(inner, &path, tree)?;
            }
            other => tree.insert(&path, Node::Computed(Box::new(expr::parse(other)?)))?,
        }
    }
    Ok(())
}

fn set_computed(out: &mut Document, tree: &Tree, root: &Bson, variables: &Variables) -> Result<()> {
    for (name, node) in &tree.fields {
        match node {
            Node::Computed(expression) => match expression.evaluate(root, variables)? {
                Some(value) => {
                    out.insert(name.clone(), value);
                }
                None => {
                    out.remove(name);
                }
            },
            Node::Sub(sub) => {
                let current = out.get(name).cloned();
                let updated = match current {
                    Some(Bson::Document(mut inner)) => {
                        set_computed(&mut inner, sub, root, variables)?;
                        Bson::Document(inner)
                    }
                    Some(Bson::Array(items)) => Bson::Array(set_in_list(items, sub, root, variables)?),
                    _ => {
                        let mut inner = Document::new();
                        set_computed(&mut inner, sub, root, variables)?;
                        Bson::Document(inner)
                    }
                };
                out.insert(name.clone(), updated);
            }
            _ => {}
        }
    }
    Ok(())
}

fn set_in_list(items: Vec<Bson>, tree: &Tree, root: &Bson, variables: &Variables) -> Result<Vec<Bson>> {
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        out.push(match item {
            Bson::Document(mut inner) => {
                set_computed(&mut inner, tree, root, variables)?;
                Bson::Document(inner)
            }
            Bson::Array(nested) => Bson::Array(set_in_list(nested, tree, root, variables)?),
            _ => {
                let mut inner = Document::new();
                set_computed(&mut inner, tree, root, variables)?;
                Bson::Document(inner)
            }
        });
    }
    Ok(out)
}

/// The stage `$unset` : an exclusion of its paths.
///
/// # Errors
///
/// A path which is no text, an empty list.
pub fn unset_projection(spec: &Bson) -> Result<Projection> {
    let paths: Vec<String> = match spec {
        Bson::String(path) => vec![path.clone()],
        Bson::Array(items) if !items.is_empty() => items
            .iter()
            .map(|item| match item {
                Bson::String(path) => Ok(path.clone()),
                _ => Err(Error::location(
                    31120,
                    "$unset specification must be a string or an array containing only string values",
                )),
            })
            .collect::<Result<_>>()?,
        _ => {
            return Err(Error::location(
                31119,
                "$unset specification must be a string or an array with at least one field",
            ));
        }
    };
    let mut spec = Document::new();
    for path in paths {
        spec.insert(path, 0);
    }
    Projection::parse(&spec, Kind::Project)
}

#[cfg(test)]
#[allow(clippy::needless_pass_by_value, clippy::redundant_clone)]
mod tests {
    use bson::doc;

    use super::*;

    fn project(spec: Document, document: Document) -> Document {
        Projection::parse(&spec, Kind::Find)
            .expect("a projection")
            .apply(&document, &Variables::default())
            .expect("projected")
    }

    #[test]
    fn an_inclusion_keeps_the_order_of_the_document_and_the_id() {
        let document = doc! { "_id": 1, "a": 1, "b": 2, "c": 3 };
        assert_eq!(project(doc! { "c": 1, "a": 1 }, document.clone()), doc! { "_id": 1, "a": 1, "c": 3 });
        assert_eq!(project(doc! { "c": 1, "_id": 0 }, document.clone()), doc! { "c": 3 });
        assert_eq!(project(doc! { "b": 0 }, document.clone()), doc! { "_id": 1, "a": 1, "c": 3 });
        assert_eq!(project(doc! { "_id": 0 }, document.clone()), doc! { "a": 1, "b": 2, "c": 3 });
        // `_id` alone : only `_id` ; with an exclusion, an exclusion.
        assert_eq!(project(doc! { "_id": 1 }, document.clone()), doc! { "_id": 1 });
        assert_eq!(project(doc! { "_id": true }, document.clone()), doc! { "_id": 1 });
        assert_eq!(project(doc! { "_id": 1, "b": 0 }, document.clone()), doc! { "_id": 1, "a": 1, "c": 3 });
        assert_eq!(project(doc! {}, document), doc! { "_id": 1, "a": 1, "b": 2, "c": 3 });
    }

    #[test]
    fn dotted_paths_through_documents_and_lists() {
        let document = doc! { "_id": 1, "a": { "b": 1, "c": 2 }, "l": [{ "x": 1, "y": 2 }, 5, { "y": 3 }] };
        assert_eq!(project(doc! { "a.b": 1, "_id": 0 }, document.clone()), doc! { "a": { "b": 1 } });
        assert_eq!(project(doc! { "l.x": 1, "_id": 0 }, document.clone()), doc! { "l": [{ "x": 1 }, {}] });
        assert_eq!(project(doc! { "l.y": 0, "a": 0 }, document.clone()), doc! { "_id": 1, "l": [{ "x": 1 }, 5, {}] });
        assert_eq!(project(doc! { "a": { "c": 1 }, "_id": 0 }, document), doc! { "a": { "c": 2 } });
    }

    #[test]
    fn computed_fields_come_after_the_kept_ones() {
        let document = doc! { "_id": 1, "a": 1, "b": 2 };
        assert_eq!(project(doc! { "x": "$b", "a": 1 }, document.clone()), doc! { "_id": 1, "a": 1, "x": 2 });
        assert_eq!(project(doc! { "x": { "$literal": 1 }, "_id": 0 }, document.clone()), doc! { "x": 1 });
        assert_eq!(project(doc! { "x": "$missing", "_id": 0 }, document), doc! {});
    }

    #[test]
    fn slice_and_elem_match_of_a_find() {
        let document = doc! { "_id": 1, "l": [1, 2, 3, 4], "o": [{ "k": 1 }, { "k": 2 }, { "k": 2, "z": 1 }] };
        assert_eq!(project(doc! { "l": { "$slice": 2 }, "o": 0 }, document.clone()), doc! { "_id": 1, "l": [1, 2] });
        assert_eq!(project(doc! { "l": { "$slice": -1 }, "o": 0 }, document.clone()), doc! { "_id": 1, "l": [4] });
        assert_eq!(
            project(doc! { "l": { "$slice": [1, 2] }, "o": 0 }, document.clone()),
            doc! { "_id": 1, "l": [2, 3] }
        );
        assert_eq!(project(doc! { "o": { "$elemMatch": { "k": 2 } } }, document), doc! { "_id": 1, "o": [{ "k": 2 }] });
    }

    #[test]
    fn what_is_refused() {
        let code = |spec: Document| Projection::parse(&spec, Kind::Find).map_err(|error| error.code()).err().flatten();
        assert_eq!(code(doc! { "a": 1, "b": 0 }), Some(31254));
        assert_eq!(code(doc! { "a": 0, "b": 1 }), Some(31253));
        assert_eq!(code(doc! { "a": 1, "a.b": 1 }), Some(31250));
        assert!(matches!(Projection::parse(&doc! { "a.$": 1 }, Kind::Find), Err(Error::Unsupported { .. })));
        assert_eq!(Projection::parse(&doc! {}, Kind::Project).map_err(|error| error.code()).err(), Some(Some(51272)));
    }

    #[test]
    fn add_fields_and_unset() {
        let document = doc! { "_id": 1, "a": 1, "l": [{ "x": 1 }, { "x": 2 }] };
        let added = AddFields::parse(&doc! { "b": { "$add": ["$a", 1] }, "a": 5, "l.y": 0 })
            .expect("a stage")
            .apply(&document, &Variables::default())
            .expect("applied");
        assert_eq!(added, doc! { "_id": 1, "a": 5, "l": [{ "x": 1, "y": 0 }, { "x": 2, "y": 0 }], "b": 2 });
        let unset = unset_projection(&Bson::Array(vec![Bson::String("a".into()), Bson::String("l.x".into())]))
            .expect("a stage");
        assert_eq!(unset.apply(&document, &Variables::default()).expect("applied"), doc! { "_id": 1, "l": [{}, {}] });
    }
}
