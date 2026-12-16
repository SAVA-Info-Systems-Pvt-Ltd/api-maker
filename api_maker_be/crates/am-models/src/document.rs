//! A document of a model, built from what a caller gave : `new Model(given)` of mongoose, its validation, and
//! what `save` stores.
//!
//! The order of the keys is the one mongoose ends up with : the objects of nested paths, the defaults which are
//! values, the given keys (in the order of the schema), then the top level put in the order of the schema, then
//! the defaults which are made late (lists of sub documents), the times and the version.

use bson::oid::ObjectId;
use bson::{Bson, Document};
use indexmap::IndexMap;

use crate::cast::{self, is_nullish};
use crate::error::{CastError, Problem, Reason, ValidationError};
use crate::schema::{CREATED_AT, Default, Kind, Path, PathType, Schema, Tree, UPDATED_AT, VERSION_KEY};

/// What building a document needs from outside.
pub struct Context<'a> {
    /// The time of now.
    pub now: bson::DateTime,
    /// The time the models were loaded.
    pub started: bson::DateTime,
    /// Makes a new id.
    pub new_id: &'a mut dyn FnMut() -> ObjectId,
}

/// Where the paths of a document are, for the order mongoose validates them in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Modified,
    Defaulted,
}

/// An error which leaves the constructor of a document.
#[derive(Debug, Clone)]
pub(crate) enum Thrown {
    /// What was given is no object.
    NoObject,
    /// A value could not be cast, and there is no parent to note it with.
    Cast(CastError),
}

impl Thrown {
    /// The error as the reason of the cast error of the list the document was meant for.
    pub(crate) fn into_reason(self, given: &Bson) -> Reason {
        match self {
            Self::NoObject => Reason::NoObject(crate::error::no_object_message(given)),
            Self::Cast(error) => Reason::Cast(Box::new(error)),
        }
    }
}

/// A sub document of a list, with what is known about how it was built.
#[derive(Debug)]
struct Sub {
    path: String,
    index: usize,
    built: Built,
}

/// A document as it was built, before it is checked.
#[derive(Debug, Default)]
pub(crate) struct Built {
    pub(crate) doc: Document,
    /// What happened to each path, in the order the paths last changed.
    states: IndexMap<String, State, foldhash::fast::RandomState>,
    errors: Vec<(String, Problem)>,
    subs: Vec<Sub>,
}

impl Built {
    fn mark(&mut self, path: &str, state: State) {
        match self.states.get(path) {
            Some(known) if *known == state => {}
            // A path which changes again goes to the end, as mongoose notes it.
            Some(_) => {
                self.states.shift_remove(path);
                self.states.insert(path.to_owned(), state);
            }
            None => {
                self.states.insert(path.to_owned(), state);
            }
        }
    }

    fn state_of(&self, path: &str) -> Option<State> {
        self.states.get(path).copied()
    }

    fn invalidate(&mut self, path: String, problem: Problem) {
        if !self.errors.iter().any(|(key, _)| *key == path) {
            self.errors.push((path, problem));
        }
    }
}

struct Builder<'s, 'c, 'i> {
    schema: &'s Schema,
    context: &'c mut Context<'i>,
    /// Without a parent which notes the errors of a sub document, a value which can not be cast is thrown.
    standalone: bool,
    built: Built,
}

fn get_path<'a>(doc: &'a Document, path: &str) -> Option<&'a Bson> {
    let mut parts = path.split('.');
    let mut at = doc.get(parts.next()?)?;
    for part in parts {
        at = at.as_document()?.get(part)?;
    }
    Some(at)
}

fn defined<'a>(doc: &'a Document, path: &str) -> Option<&'a Bson> {
    get_path(doc, path).filter(|value| !matches!(value, Bson::Undefined))
}

/// `doc[a][b] = value`, making the objects on the way which are not there.
fn set_value(doc: &mut Document, parts: &[&str], value: Bson) {
    let Some((first, rest)) = parts.split_first() else { return };
    if rest.is_empty() {
        doc.insert(*first, value);
        return;
    }
    if !matches!(doc.get(*first), Some(Bson::Document(_))) {
        doc.insert(*first, Bson::Document(Document::new()));
    }
    if let Some(Bson::Document(inner)) = doc.get_mut(*first) {
        set_value(inner, rest, value);
    }
}

/// The keys of what was given, the ones the schema knows first, in its order.
fn keys_in_schema_order(level: Option<&Tree>, given: &Document) -> Vec<String> {
    let given_keys: Vec<String> = given.keys().cloned().collect();
    if given_keys.len() <= 1 {
        return given_keys;
    }
    let mut keys: Vec<String> = Vec::with_capacity(given_keys.len());
    if let Some(level) = level {
        keys.extend(level.keys().filter(|key| given.contains_key(*key)).map(str::to_owned));
    }
    for key in given_keys {
        if !keys.contains(&key) {
            keys.push(key);
        }
    }
    keys
}

impl Builder<'_, '_, '_> {
    fn default_of(&mut self, path: &Path) -> Bson {
        match &path.default {
            Default::None => Bson::Undefined,
            Default::Value(value) => cast::scalar(path, value, &path.name).unwrap_or(Bson::Undefined),
            Default::Started => Bson::DateTime(self.context.started),
            Default::NewId => Bson::ObjectId((self.context.new_id)()),
            Default::EmptyArray => Bson::Array(Vec::new()),
            Default::EmptyObject => Bson::Document(Document::new()),
        }
    }

    /// The objects of the nested paths.
    fn skeleton(&mut self) {
        for path in &self.schema.paths {
            let mut at = &mut self.built.doc;
            for part in &path.parts[..path.parts.len() - 1] {
                if !matches!(at.get(part), Some(Bson::Document(_))) {
                    at.insert(part.clone(), Bson::Document(Document::new()));
                }
                let Some(Bson::Document(next)) = at.get_mut(part) else { break };
                at = next;
            }
        }
    }

    /// The defaults mongoose fills in before (`first`) or after the given values are set.
    fn apply_defaults(&mut self, first: bool, skip_id: bool) {
        let schema = self.schema;
        for path in &schema.paths {
            if path.default == Default::None || path.default_runs_first() != first {
                continue;
            }
            if skip_id && path.name == "_id" {
                continue;
            }
            // The parents have to be objects, and the path itself without a value.
            let parents = &path.parts[..path.parts.len() - 1];
            let mut at = Some(&self.built.doc);
            for part in parents {
                at = at.and_then(|doc| doc.get(part)).and_then(Bson::as_document);
            }
            let Some(at) = at else { continue };
            let leaf = &path.parts[path.parts.len() - 1];
            if at.get(leaf).is_some_and(|value| !matches!(value, Bson::Undefined)) {
                continue;
            }
            let value = self.default_of(path);
            if matches!(value, Bson::Undefined) {
                continue;
            }
            let parts: Vec<&str> = path.parts.iter().map(String::as_str).collect();
            set_value(&mut self.built.doc, &parts, value);
            self.built.mark(&path.name, State::Defaulted);
        }
    }

    /// The defaults of the paths under a nested object which was given.
    fn apply_defaults_to_nested(&mut self, nested: &str) {
        if !matches!(get_path(&self.built.doc, nested), Some(Bson::Document(_))) {
            return;
        }
        let schema = self.schema;
        let prefix = format!("{nested}.");
        for path in &schema.paths {
            if !path.name.starts_with(&prefix) || path.default == Default::None {
                continue;
            }
            // Something which is no object on the way ends it; a value which is there stays.
            let mut blocked = false;
            let mut current = String::from(nested);
            for part in &path.parts[nested.split('.').count()..path.parts.len() - 1] {
                current.push('.');
                current.push_str(part);
                match get_path(&self.built.doc, &current) {
                    Some(Bson::Document(_)) => {}
                    Some(value) if am_value::js::value::is_truthy(value) => {
                        blocked = true;
                        break;
                    }
                    _ => {
                        let parts: Vec<&str> = current.split('.').collect();
                        set_value(&mut self.built.doc, &parts, Bson::Document(Document::new()));
                    }
                }
            }
            if blocked || defined(&self.built.doc, &path.name).is_some() {
                continue;
            }
            let value = self.default_of(path);
            if !matches!(value, Bson::Undefined) {
                let parts: Vec<&str> = path.parts.iter().map(String::as_str).collect();
                set_value(&mut self.built.doc, &parts, value);
            }
        }
    }

    /// `document.$set(given)` while the document is made.
    fn set_object(&mut self, given: &Document) {
        let schema = self.schema;
        for key in keys_in_schema_order(Some(&schema.tree), given) {
            let Some(value) = given.get(&key) else { continue };
            let path_type = schema.path_type(&key);
            // A nested object which is given replaces the one made for the defaults, to keep the order given.
            if !is_nullish(value)
                && path_type == PathType::Nested
                && self.built.doc.get(&key).is_some_and(|at| !is_nullish(at))
            {
                self.built.doc.remove(&key);
            }
            if matches!(value, Bson::Document(_)) && path_type == PathType::Nested {
                self.set_path(&key, value);
                self.apply_defaults_to_nested(&key);
                continue;
            }
            if matches!(value, Bson::Undefined) && defined(&self.built.doc, &key).is_some() {
                continue;
            }
            match path_type {
                PathType::Real => self.set_path(&key, value),
                PathType::Nested if is_nullish(value) => self.set_path(&key, value),
                _ => {}
            }
        }
        // The top level in the order of the schema.
        let mut ordered = Document::new();
        for key in schema.tree.keys() {
            if let Some(value) = self.built.doc.remove(key) {
                ordered.insert(key, value);
            }
        }
        ordered.extend(std::mem::take(&mut self.built.doc));
        self.built.doc = ordered;
    }

    /// `document.$set(path, value)`
    fn set_path(&mut self, path: &str, value: &Bson) {
        let schema = self.schema;
        let path_type = schema.path_type(path);
        let parts: Vec<&str> = path.split('.').collect();
        if path_type == PathType::Nested && am_value::js::value::is_truthy(value) {
            let no_keys = Document::new();
            let given = match value {
                Bson::Document(given) => given,
                // A list is an object too : one without a key the schema knows.
                Bson::Array(_) => &no_keys,
                _ => {
                    self.built
                        .invalidate(path.to_owned(), Problem::Cast(CastError::new("Object", value.clone(), path)));
                    return;
                }
            };
            set_value(&mut self.built.doc, &parts, Bson::Document(Document::new()));
            for key in keys_in_schema_order(schema.tree.at(path), given) {
                if let Some(inner) = given.get(&key) {
                    self.set_path(&format!("{path}.{key}"), inner);
                }
            }
            self.built.mark(path, State::Modified);
            return;
        }
        let schema_path = match path_type {
            PathType::Real => schema.path(path),
            // A nested path which gets a value that is no object holds that value.
            PathType::Nested => None,
            PathType::Virtual | PathType::Unknown => return,
        };
        let Some(schema_path) = schema_path else {
            set_value(&mut self.built.doc, &parts, value.clone());
            self.built.mark(path, State::Modified);
            return;
        };
        match self.cast(schema_path, value, path) {
            Ok(cast) => {
                set_value(&mut self.built.doc, &parts, cast);
                self.built.mark(path, State::Modified);
            }
            Err(error) => {
                let key = error.path.clone();
                self.built.invalidate(key, Problem::Cast(error));
            }
        }
    }

    /// The setters and the cast of a path. Sub documents are built, and what is wrong with them is noted.
    fn cast(&mut self, schema_path: &Path, value: &Bson, path: &str) -> Result<Bson, CastError> {
        let Kind::Documents(sub_schema) = &schema_path.kind else {
            return cast::scalar(schema_path, value, &schema_path.name);
        };
        if is_nullish(value) {
            return Ok(value.clone());
        }
        let wrapped;
        let items = match value {
            Bson::Array(items) => items,
            other => {
                wrapped = vec![other.clone()];
                &wrapped
            }
        };
        let mut documents = Vec::with_capacity(items.len());
        let mut subs = Vec::new();
        for (index, item) in items.iter().enumerate() {
            // What is falsy is left alone : mongoose looks at it again when the list is validated.
            if !am_value::js::value::is_truthy(item) {
                documents.push(item.clone());
                continue;
            }
            match build(sub_schema, item, self.context, false, self.standalone) {
                Ok(mut built) => {
                    for (key, problem) in std::mem::take(&mut built.errors) {
                        self.built.invalidate(format!("{path}.{index}.{key}"), problem);
                    }
                    documents.push(Bson::Document(Document::new()));
                    subs.push(Sub { path: path.to_owned(), index, built });
                }
                Err(thrown) => {
                    return Err(CastError::new("embedded", item.clone(), &schema_path.name)
                        .because_of(thrown.into_reason(item)));
                }
            }
        }
        self.built.subs.retain(|sub| sub.path != path);
        self.built.subs.extend(subs);
        Ok(Bson::Array(documents))
    }
}

/// `new Model(given)` : a document with the defaults of its schema and the given values, cast.
pub(crate) fn build(
    schema: &Schema,
    given: &Bson,
    context: &mut Context<'_>,
    skip_id: bool,
    standalone: bool,
) -> Result<Built, Thrown> {
    let empty = Document::new();
    let given = match given {
        Bson::Document(given) => given,
        // A list is an object without a key the schema knows.
        Bson::Array(_) => &empty,
        Bson::Null | Bson::Undefined => &empty,
        _ => return Err(Thrown::NoObject),
    };
    let mut builder = Builder { schema, context, standalone, built: Built::default() };
    builder.skeleton();
    builder.apply_defaults(true, skip_id);
    builder.set_object(given);
    builder.apply_defaults(false, skip_id);
    let mut built = builder.built;
    if standalone {
        // Nothing above notes what is wrong : the first value which could not be cast is thrown.
        if let Some(position) = built.errors.iter().position(|(_, problem)| matches!(problem, Problem::Cast(_))) {
            let (_, Problem::Cast(error)) = built.errors.remove(position) else { return Err(Thrown::NoObject) };
            return Err(Thrown::Cast(error));
        }
    }
    Ok(built)
}

/// Whether a path which needs a value has one.
fn has_value(kind: &Kind, value: Option<&Bson>) -> bool {
    let Some(value) = value else { return false };
    match kind {
        Kind::String => matches!(value, Bson::String(text) if !text.is_empty()),
        Kind::Number => matches!(value, Bson::Int32(_) | Bson::Int64(_) | Bson::Double(_)),
        Kind::Boolean => matches!(value, Bson::Boolean(_)),
        Kind::Date => matches!(value, Bson::DateTime(_)),
        Kind::ObjectId => matches!(value, Bson::ObjectId(_)),
        Kind::Mixed => !is_nullish(value),
        Kind::Array(_) | Kind::Documents(_) => matches!(value, Bson::Array(items) if !items.is_empty()),
    }
}

/// The checks of one document (not of its sub documents) : what mongoose finds, in its order.
fn check(schema: &Schema, built: &Built, prefix: &str, errors: &mut ValidationError) {
    // The paths which need a value and got none, last one first; then what was set; then what was filled in.
    // Each list keeps its order; the set says what is in it already.
    let mut order: Vec<&str> = Vec::new();
    let mut ordered: std::collections::HashSet<&str, foldhash::fast::RandomState> =
        std::collections::HashSet::default();
    for path in schema.required_paths() {
        if built.state_of(&path.name).is_none() && ordered.insert(&path.name) {
            order.push(&path.name);
        }
    }
    for wanted in [State::Modified, State::Defaulted] {
        for (name, state) in &built.states {
            if *state == wanted && ordered.insert(name) {
                order.push(name);
            }
        }
    }
    // The paths under a nested object which was set.
    let mut under: Vec<&str> = Vec::new();
    for name in &order {
        if schema.is_nested(name) {
            let inner = format!("{name}.");
            for path in &schema.paths {
                if path.name.starts_with(&inner) && !ordered.contains(path.name.as_str()) {
                    // In `under` once : the set notes it, it is no path of `order` either.
                    ordered.insert(&path.name);
                    under.push(&path.name);
                }
            }
        }
    }
    order.extend(under);

    for name in order {
        let Some(path) = schema.path(name) else { continue };
        let key = format!("{prefix}{name}");
        if matches!(path.kind, Kind::Documents(_))
            && let Some(Bson::Array(items)) = defined(&built.doc, name)
            && let Some(item) = items.iter().find(|item| !is_nullish(item) && !matches!(item, Bson::Document(_)))
        {
            errors.add(key.clone(), Problem::NoObject { message: crate::error::no_object_message(item) });
        }
        let Some(message) = &path.required else { continue };
        if errors.has(&key) || built.errors.iter().any(|(at, _)| at == name) {
            continue;
        }
        let value = defined(&built.doc, name);
        if !has_value(&path.kind, value) {
            errors.add(
                key,
                Problem::Required {
                    path: name.to_owned(),
                    message: message.clone(),
                    value: value.cloned().unwrap_or(Bson::Undefined),
                },
            );
        }
    }
}

/// Everything which is wrong with a document : what was found while it was built, then the checks.
///
/// mongoose validates a document and all its sub documents at the same time, and a document notes its own
/// problems once everything inside it is done : the sub documents without sub documents come first, in the order
/// of the document, then the ones around them, the document itself last.
///
/// This is the order mongoose tells them in when one sub document is wrong, and for most documents with more.
/// With problems in several sub documents mongoose's order depends on how many steps each of their checks
/// takes, and a sub document which is slower than the first failure of the save can miss its list altogether :
/// here every problem is told, in the order above.
fn validate(schema: &Schema, built: &Built, model: &str) -> ValidationError {
    let mut errors = ValidationError { model: model.to_owned(), errors: Vec::new() };
    for (path, problem) in &built.errors {
        errors.add(path.clone(), problem.clone());
    }
    let mut subs: Vec<(usize, String, &Schema, &Built)> = Vec::new();
    collect_subs(schema, built, "", &mut subs);
    subs.sort_by_key(|(height, ..)| *height);
    for (_, prefix, sub_schema, sub) in subs {
        check(sub_schema, sub, &prefix, &mut errors);
    }
    check(schema, built, "", &mut errors);
    errors
}

/// The sub documents of a document in its order, each with how many levels of sub documents are inside it.
/// Gives the levels inside the document itself.
fn collect_subs<'a>(
    schema: &'a Schema,
    built: &'a Built,
    prefix: &str,
    out: &mut Vec<(usize, String, &'a Schema, &'a Built)>,
) -> usize {
    let mut height = 0;
    // The lists in the order of the keys of the document, the ones inside nested objects where their object is.
    let mut lists: Vec<&Path> = Vec::new();
    for key in built.doc.keys() {
        for path in &schema.paths {
            if matches!(path.kind, Kind::Documents(_)) && path.parts[0] == *key {
                lists.push(path);
            }
        }
    }
    for path in lists {
        let Kind::Documents(sub_schema) = &path.kind else { continue };
        for sub in built.subs.iter().filter(|sub| sub.path == path.name) {
            let sub_prefix = format!("{prefix}{}.{}.", path.name, sub.index);
            let position = out.len();
            out.push((0, sub_prefix.clone(), sub_schema.as_ref(), &sub.built));
            let inside = collect_subs(sub_schema, &sub.built, &sub_prefix, out);
            out[position].0 = inside;
            height = height.max(inside + 1);
        }
    }
    height
}

/// A value as `toObject` gives it : without what is undefined, and without empty objects when the schema
/// minimizes.
fn cleaned(value: &Bson, minimize: bool, in_array: bool) -> Option<Bson> {
    match value {
        Bson::Undefined => (in_array).then_some(Bson::Null),
        Bson::Document(document) => {
            let mut out = Document::new();
            for (key, inner) in document {
                if let Some(inner) = cleaned(inner, minimize, false) {
                    out.insert(key.clone(), inner);
                }
            }
            if minimize && out.is_empty() && !in_array { None } else { Some(Bson::Document(out)) }
        }
        Bson::Array(items) => {
            Some(Bson::Array(items.iter().filter_map(|item| cleaned(item, minimize, true)).collect()))
        }
        other => Some(other.clone()),
    }
}

/// A list of sub documents, each as its own schema stores it.
fn sub_objects(sub_schema: &Schema, built: &Built, path: &str, list: &Bson) -> Bson {
    let Bson::Array(items) = list else { return list.clone() };
    Bson::Array(
        items
            .iter()
            .enumerate()
            .map(|(index, item)| {
                built
                    .subs
                    .iter()
                    .find(|sub| sub.path == path && sub.index == index)
                    .map_or_else(|| item.clone(), |sub| Bson::Document(to_object(sub_schema, &sub.built)))
            })
            .collect(),
    )
}

/// A nested object : its lists of sub documents are stored by their own schemas.
fn nested_object(schema: &Schema, built: &Built, path: &str, nested: &Document) -> Option<Bson> {
    let mut out = Document::new();
    for (key, value) in nested {
        let inner = format!("{path}.{key}");
        let kept = match (schema.path(&inner).map(|path| &path.kind), value) {
            (Some(Kind::Documents(sub_schema)), Bson::Array(_)) => Some(sub_objects(sub_schema, built, &inner, value)),
            (None, Bson::Document(deeper)) if schema.is_nested(&inner) => nested_object(schema, built, &inner, deeper),
            _ => cleaned(value, schema.minimize, false),
        };
        if let Some(kept) = kept {
            out.insert(key.clone(), kept);
        }
    }
    if schema.minimize && out.is_empty() { None } else { Some(Bson::Document(out)) }
}

pub(crate) fn to_object(schema: &Schema, built: &Built) -> Document {
    let mut out = Document::new();
    for (key, value) in &built.doc {
        let kept = match (schema.path(key).map(|path| &path.kind), value) {
            // Sub documents are documents of their own schema.
            (Some(Kind::Documents(sub_schema)), Bson::Array(_)) => Some(sub_objects(sub_schema, built, key, value)),
            (None, Bson::Document(nested)) => nested_object(schema, built, key, nested),
            _ => cleaned(value, schema.minimize, false),
        };
        if let Some(kept) = kept {
            out.insert(key.clone(), kept);
        }
    }
    out
}

/// What `Model.create` stores for what a caller gave.
///
/// # Errors
///
/// What is wrong with the document, as mongoose tells it.
pub fn create(
    model: &crate::schema::Model,
    given: &Bson,
    context: &mut Context<'_>,
) -> Result<Document, crate::error::Error> {
    let schema = model.schema.as_ref();
    let mut built = build(schema, given, context, false, false).map_err(|thrown| match thrown {
        Thrown::Cast(error) => crate::error::Error::Cast(error),
        Thrown::NoObject => {
            crate::error::Error::Other { name: "ObjectParameterError", message: crate::error::no_object_message(given) }
        }
    })?;

    if schema.timestamps {
        // A time of creation which is given stays, and the document was last changed when it was made.
        let created = match defined(&built.doc, CREATED_AT) {
            Some(value) if am_value::js::value::is_truthy(value) => value.clone(),
            _ => {
                let now = Bson::DateTime(context.now);
                built.doc.insert(CREATED_AT, now.clone());
                built.mark(CREATED_AT, State::Modified);
                now
            }
        };
        built.doc.insert(UPDATED_AT, created);
        built.mark(UPDATED_AT, State::Modified);
    }

    let errors = validate(schema, &built, &model.name);
    if !errors.is_empty() {
        return Err(crate::error::Error::Validation(errors));
    }

    let mut stored = to_object(schema, &built);
    stored.insert(VERSION_KEY, Bson::Int32(0));
    Ok(stored)
}

/// What `Model.replaceOne` puts in the place of a document : a new document without an id. A value which does
/// not fit its path is left out.
#[must_use]
pub fn replacement(model: &crate::schema::Model, given: &Document, context: &mut Context<'_>) -> Document {
    let schema = model.schema.as_ref();
    let mut given = given.clone();
    if schema.timestamps {
        if !given.get(CREATED_AT).is_some_and(am_value::js::value::is_truthy) {
            given.insert(CREATED_AT, Bson::DateTime(context.now));
        }
        given.insert(UPDATED_AT, Bson::DateTime(context.now));
    }
    if !given.contains_key(VERSION_KEY) {
        given.insert(VERSION_KEY, Bson::Int32(0));
    }
    match build(schema, &Bson::Document(given), context, true, false) {
        Ok(built) => to_object(schema, &built),
        Err(_) => Document::new(),
    }
}

/// A stored document as `JSON.stringify` of mongoose gives it to the caller : with the getters of the model, a
/// document and every sub document tell their id a second time, as `id`.
#[must_use]
pub fn json_of(model: &crate::schema::Model, stored: &Document) -> Document {
    if model.schema.json_getters { with_ids(&model.schema, stored, "") } else { stored.clone() }
}

fn with_ids(schema: &Schema, document: &Document, prefix: &str) -> Document {
    let mut out = Document::new();
    for (key, value) in document {
        let path = format!("{prefix}{key}");
        let kept = match (schema.path(&path).map(|path| &path.kind), value) {
            (Some(Kind::Documents(sub_schema)), Bson::Array(items)) => Bson::Array(
                items
                    .iter()
                    .map(|item| match item {
                        Bson::Document(sub) => Bson::Document(with_ids(sub_schema, sub, "")),
                        other => other.clone(),
                    })
                    .collect(),
            ),
            (None, Bson::Document(nested)) if schema.is_nested(&path) => {
                Bson::Document(with_ids_nested(schema, nested, &format!("{path}.")))
            }
            _ => value.clone(),
        };
        out.insert(key.clone(), kept);
    }
    // The id a second time : the text of `_id`, or nothing.
    if prefix.is_empty() && schema.path("_id").is_some() {
        out.insert(
            "id",
            match document.get("_id") {
                Some(Bson::ObjectId(id)) => Bson::ObjectId(*id),
                _ => Bson::Null,
            },
        );
    }
    out
}

fn with_ids_nested(schema: &Schema, nested: &Document, prefix: &str) -> Document {
    let mut out = with_ids(schema, nested, prefix);
    out.remove("id");
    for (key, value) in nested {
        if key == "id" {
            out.insert(key.clone(), value.clone());
        }
    }
    out
}
