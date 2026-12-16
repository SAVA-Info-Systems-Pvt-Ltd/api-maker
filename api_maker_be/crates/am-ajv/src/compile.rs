//! Schemas, compiled into what the validation walks.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use bson::Bson;
use regress::Regex;
use serde_json::{Map, Value as Json};

use crate::format::Format;
use crate::validate::{Run, ValidationError};
use crate::value::Type;

/// Why a schema can not be used.
#[derive(Debug, Clone, thiserror::Error)]
pub enum CompileError {
    /// A schema added to an [`Ajv`] needs an `$id`.
    #[error("the schema has no $id")]
    NoId,
    /// Two schemas with one `$id`.
    #[error("schema '{0}' was added twice")]
    Duplicate(String),
    /// A `$ref` to a schema which was not added.
    #[error("schema '{from}' refers to '{reference}', which is not known")]
    UnknownReference {
        /// The schema holding the `$ref`.
        from: String,
        /// The `$ref`.
        reference: String,
    },
    /// A keyword, or a use of one, which this crate does not know. Nothing is ignored silently.
    #[error("schema '{schema}{path}': {problem}")]
    Unsupported {
        /// `$id` of the schema.
        schema: String,
        /// Where in the schema.
        path: String,
        /// What is not supported.
        problem: String,
    },
}

pub(crate) type NodeId = usize;

/// A `$ref`.
#[derive(Debug)]
pub(crate) struct Reference {
    pub(crate) node: NodeId,
    /// Ajv puts a referenced schema which refers to nothing itself in place, and names its errors after the
    /// reference as it was written : this is that text. `None` : the schema is a function of its own, with its own
    /// errors, which the caller takes over when it returns.
    pub(crate) inline: Option<String>,
}

/// `additionalProperties`
#[derive(Debug)]
pub(crate) enum Additional {
    /// Not written, or `true`.
    Allowed,
    /// `false`
    Refused,
    /// A schema for them.
    Schema(NodeId),
}

/// `transform` of ajv-keywords.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Transform {
    Trim,
    TrimStart,
    TrimEnd,
    ToLowerCase,
    ToUpperCase,
}

/// Names with their messages, in the order they were written.
pub(crate) type Messages = Vec<(String, String)>;

/// `errorMessage` of ajv-errors.
#[derive(Debug, Default)]
pub(crate) struct ErrorMessage {
    /// The message for every error of the schema : `errorMessage` as a text, or its `_`.
    pub(crate) all: Option<String>,
    /// Keywords with one message, in the order they were written. `None` when there is none.
    pub(crate) keywords: Option<Vec<(String, String)>>,
    /// Keywords with a message per property (`required`), in the order they were written.
    pub(crate) keyword_properties: Option<Vec<(String, Messages)>>,
    /// Messages for the errors of properties.
    pub(crate) properties: Option<Messages>,
    /// Messages for the errors of items.
    pub(crate) items: Option<Vec<String>>,
}

/// One schema, or one schema inside a schema.
#[derive(Debug, Default)]
pub(crate) struct Node {
    /// Where the schema is in its root schema, the way Ajv writes it in `schemaPath` : `/properties/name`.
    pub(crate) path: String,
    pub(crate) types: Vec<Type>,
    /// `type` as Ajv prints it : `string`, or `object,string`.
    pub(crate) type_text: String,
    /// The type is checked before every keyword. Otherwise the group of keywords of the type reports it.
    pub(crate) type_first: bool,
    /// Only `$ref` : nothing else of the schema runs.
    pub(crate) reference_only: bool,

    pub(crate) reference: Option<Reference>,
    // The keywords most schemas do not have are boxed : a node is some 600 bytes instead of 1,200, and every schema of
    // the server (some 1,600 nodes) is kept for the life of the process once one validation ran.
    pub(crate) constant: Option<Box<Json>>,
    pub(crate) transform: Vec<Transform>,
    pub(crate) enumeration: Option<Vec<Json>>,
    pub(crate) not: Option<NodeId>,
    pub(crate) any_of: Option<Vec<NodeId>>,
    pub(crate) one_of: Option<Vec<NodeId>>,
    pub(crate) all_of: Option<Vec<NodeId>>,
    pub(crate) condition: Option<NodeId>,
    pub(crate) then: Option<NodeId>,
    pub(crate) otherwise: Option<NodeId>,

    pub(crate) maximum: Option<Box<(f64, String)>>,
    pub(crate) minimum: Option<Box<(f64, String)>>,
    pub(crate) exclusive_maximum: Option<Box<(f64, String)>>,
    pub(crate) exclusive_minimum: Option<Box<(f64, String)>>,
    pub(crate) multiple_of: Option<Box<(f64, String)>>,

    pub(crate) max_length: Option<u64>,
    pub(crate) min_length: Option<u64>,
    pub(crate) pattern: Option<Box<(String, Regex)>>,
    pub(crate) format: Option<Format>,
    pub(crate) regexp: Option<Box<Regex>>,

    pub(crate) max_items: Option<u64>,
    pub(crate) min_items: Option<u64>,
    pub(crate) items: Option<NodeId>,

    pub(crate) max_properties: Option<u64>,
    pub(crate) min_properties: Option<u64>,
    pub(crate) required: Vec<String>,
    pub(crate) additional: Option<Additional>,
    pub(crate) properties: Vec<(String, NodeId)>,
    pub(crate) property_names: HashSet<String>,
    pub(crate) pattern_properties: Vec<(String, Regex, NodeId)>,
    /// Keywords which stand for a schema (`oneRequired`), with that schema.
    pub(crate) macros: Vec<(&'static str, NodeId)>,

    pub(crate) error_message: Option<Box<ErrorMessage>>,

    pub(crate) number_group: bool,
    pub(crate) string_group: bool,
    pub(crate) array_group: bool,
    pub(crate) object_group: bool,
}

#[derive(Debug, Default)]
pub(crate) struct Compiled {
    pub(crate) nodes: Vec<Node>,
    /// `$id` → its node.
    roots: HashMap<String, NodeId>,
}

/// A set of schemas which refer to each other by `$id`.
#[derive(Debug, Default)]
pub struct Ajv {
    sources: HashMap<String, Json>,
    order: Vec<String>,
    compiled: Arc<Compiled>,
}

/// One compiled schema.
#[derive(Debug, Clone)]
pub struct Validator {
    compiled: Arc<Compiled>,
    root: NodeId,
}

impl Ajv {
    /// An empty set.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a schema. It is found by its `$id`, by [`Ajv::validator`] and by the `$ref` of other schemas.
    ///
    /// # Errors
    ///
    /// When the schema has no `$id`, or one which was added before.
    pub fn add_schema(&mut self, schema: Json) -> Result<(), CompileError> {
        let id = schema.get("$id").and_then(Json::as_str).ok_or(CompileError::NoId)?.to_owned();
        if self.sources.contains_key(&id) {
            return Err(CompileError::Duplicate(id));
        }
        self.order.push(id.clone());
        self.sources.insert(id, schema);
        Ok(())
    }

    /// Compiles every schema added so far. Call it once, after the last [`Ajv::add_schema`].
    ///
    /// # Errors
    ///
    /// When a schema refers to an unknown one, or uses a keyword this crate does not know.
    pub fn compile(&mut self) -> Result<(), CompileError> {
        let mut compiler = Compiler { sources: &self.sources, out: Compiled::default() };
        for id in &self.order {
            compiler.root(id, id)?;
        }
        // Kept as long as a validator : no room for nodes which never come.
        compiler.out.nodes.shrink_to_fit();
        self.compiled = Arc::new(compiler.out);
        Ok(())
    }

    /// The compiled schema with this `$id`.
    #[must_use]
    pub fn validator(&self, id: &str) -> Option<Validator> {
        let root = *self.compiled.roots.get(id)?;
        Some(Validator { compiled: Arc::clone(&self.compiled), root })
    }

    /// Compiles the schema with this `$id` and the schemas it refers to, and nothing else : a validator of its own, for
    /// who validates with few of many schemas ([`Ajv::compile`] is not needed before).
    ///
    /// # Errors
    ///
    /// As [`Ajv::compile`], for this schema and the ones it refers to.
    pub fn compile_one(&self, id: &str) -> Result<Validator, CompileError> {
        let mut compiler = Compiler { sources: &self.sources, out: Compiled::default() };
        let root = compiler.root(id, id)?;
        compiler.out.nodes.shrink_to_fit();
        Ok(Validator { compiled: Arc::new(compiler.out), root })
    }
}

impl Validator {
    /// Validates `data`. Keywords which change data (`transform`) change it in place.
    ///
    /// # Errors
    ///
    /// The errors of Ajv, in its order. Errors with an empty message are among them (ajv-errors with
    /// `singleError` writes those) : the caller decides what to do with them.
    pub fn validate(&self, data: &mut Bson) -> Result<(), Vec<ValidationError>> {
        Run::new(&self.compiled).validate(self.root, data)
    }

    /// Whether `data` is valid, without the errors.
    #[must_use]
    pub fn is_valid(&self, data: &mut Bson) -> bool {
        self.validate(data).is_ok()
    }
}

struct Compiler<'a> {
    sources: &'a HashMap<String, Json>,
    out: Compiled,
}

/// Keywords which say nothing about validity.
const ANNOTATIONS: [&str; 9] =
    ["$id", "$schema", "$comment", "title", "description", "default", "examples", "definitions", "$defs"];

impl Compiler<'_> {
    fn root(&mut self, id: &str, from: &str) -> Result<NodeId, CompileError> {
        if let Some(node) = self.out.roots.get(id) {
            return Ok(*node);
        }
        let Some(schema) = self.sources.get(id) else {
            return Err(CompileError::UnknownReference { from: from.to_owned(), reference: id.to_owned() });
        };
        // The id is known before the schema is compiled : a schema can refer to itself, directly or not.
        let node = self.reserve();
        self.out.roots.insert(id.to_owned(), node);
        self.schema(node, schema, id, "")?;
        Ok(node)
    }

    fn reserve(&mut self) -> NodeId {
        self.out.nodes.push(Node::default());
        self.out.nodes.len() - 1
    }

    fn child(&mut self, schema: &Json, base: &str, path: &str) -> Result<NodeId, CompileError> {
        let node = self.reserve();
        self.schema(node, schema, base, path)?;
        Ok(node)
    }

    fn children(&mut self, schemas: &Json, base: &str, path: &str, keyword: &str) -> Result<Vec<NodeId>, CompileError> {
        let Json::Array(schemas) = schemas else {
            return Err(unsupported(base, path, format!("'{keyword}' must be an array")));
        };
        let mut nodes = Vec::with_capacity(schemas.len());
        for (index, schema) in schemas.iter().enumerate() {
            nodes.push(self.child(schema, base, &format!("{path}/{keyword}/{index}"))?);
        }
        Ok(nodes)
    }

    #[expect(clippy::too_many_lines, reason = "one arm per keyword of JSON schema")]
    fn schema(&mut self, id: NodeId, schema: &Json, base: &str, path: &str) -> Result<(), CompileError> {
        let mut node = Node { path: path.to_owned(), ..Node::default() };
        let object = match schema {
            Json::Object(object) => object,
            Json::Bool(true) => {
                self.out.nodes[id] = node;
                return Ok(());
            }
            _ => return Err(unsupported(base, path, "a schema must be an object or true".to_owned())),
        };

        // Ajv runs `$ref` alone when no other keyword of the schema is a rule.
        let mut other_rules = false;

        for (keyword, value) in object {
            if ANNOTATIONS.contains(&keyword.as_str()) {
                continue;
            }
            if keyword != "$ref" {
                other_rules = true;
            }
            match keyword.as_str() {
                "$ref" => node.reference = Some(self.reference(value, base, path)?),
                "type" => {
                    let names: Vec<&str> = match value {
                        Json::String(name) => vec![name.as_str()],
                        Json::Array(names) => names.iter().filter_map(Json::as_str).collect(),
                        _ => Vec::new(),
                    };
                    for name in &names {
                        let parsed =
                            Type::parse(name).ok_or_else(|| unsupported(base, path, format!("type '{name}'")))?;
                        node.types.push(parsed);
                    }
                    node.type_text = names.join(",");
                }
                "const" => node.constant = Some(Box::new(value.clone())),
                "enum" => node.enumeration = Some(array(value, base, path, keyword)?.clone()),
                "transform" => {
                    for name in array(value, base, path, keyword)? {
                        node.transform.push(match name.as_str() {
                            Some("trim") => Transform::Trim,
                            Some("trimStart" | "trimLeft") => Transform::TrimStart,
                            Some("trimEnd" | "trimRight") => Transform::TrimEnd,
                            Some("toLowerCase") => Transform::ToLowerCase,
                            Some("toUpperCase") => Transform::ToUpperCase,
                            _ => return Err(unsupported(base, path, format!("transform {name}"))),
                        });
                    }
                }
                "not" => node.not = Some(self.child(value, base, &format!("{path}/not"))?),
                "anyOf" => node.any_of = Some(self.children(value, base, path, keyword)?),
                "oneOf" => node.one_of = Some(self.children(value, base, path, keyword)?),
                "allOf" => node.all_of = Some(self.children(value, base, path, keyword)?),
                "if" => node.condition = Some(self.child(value, base, &format!("{path}/if"))?),
                "then" => node.then = Some(self.child(value, base, &format!("{path}/then"))?),
                "else" => node.otherwise = Some(self.child(value, base, &format!("{path}/else"))?),

                "maximum" => node.maximum = Some(Box::new(limit(value, base, path, keyword)?)),
                "minimum" => node.minimum = Some(Box::new(limit(value, base, path, keyword)?)),
                "exclusiveMaximum" => node.exclusive_maximum = Some(Box::new(limit(value, base, path, keyword)?)),
                "exclusiveMinimum" => node.exclusive_minimum = Some(Box::new(limit(value, base, path, keyword)?)),
                "multipleOf" => node.multiple_of = Some(Box::new(limit(value, base, path, keyword)?)),

                "maxLength" => node.max_length = Some(count(value, base, path, keyword)?),
                "minLength" => node.min_length = Some(count(value, base, path, keyword)?),
                "pattern" => {
                    let source = text(value, base, path, keyword)?;
                    node.pattern = Some(Box::new((source.to_owned(), regex(source, "u", base, path)?)));
                }
                "format" => {
                    let name = text(value, base, path, keyword)?;
                    node.format =
                        Some(Format::parse(name).ok_or_else(|| unsupported(base, path, format!("format '{name}'")))?);
                }
                "regexp" => node.regexp = Some(Box::new(regexp_keyword(value, base, path)?)),

                "maxItems" => node.max_items = Some(count(value, base, path, keyword)?),
                "minItems" => node.min_items = Some(count(value, base, path, keyword)?),
                "items" => {
                    if value.is_array() {
                        return Err(unsupported(base, path, "'items' as a list of schemas".to_owned()));
                    }
                    node.items = Some(self.child(value, base, &format!("{path}/items"))?);
                }

                "maxProperties" => node.max_properties = Some(count(value, base, path, keyword)?),
                "minProperties" => node.min_properties = Some(count(value, base, path, keyword)?),
                "required" => {
                    node.required =
                        array(value, base, path, keyword)?.iter().filter_map(Json::as_str).map(str::to_owned).collect();
                }
                "additionalProperties" => {
                    node.additional = Some(match value {
                        Json::Bool(true) => Additional::Allowed,
                        Json::Bool(false) => Additional::Refused,
                        schema => {
                            Additional::Schema(self.child(schema, base, &format!("{path}/additionalProperties"))?)
                        }
                    });
                }
                "properties" => {
                    for (name, schema) in map(value, base, path, keyword)? {
                        let mut child_path = format!("{path}/properties");
                        crate::value::push_pointer_segment(&mut child_path, name);
                        let child = self.child(schema, base, &child_path)?;
                        node.properties.push((name.clone(), child));
                        node.property_names.insert(name.clone());
                    }
                }
                "patternProperties" => {
                    for (source, schema) in map(value, base, path, keyword)? {
                        let mut child_path = format!("{path}/patternProperties");
                        crate::value::push_pointer_segment(&mut child_path, source);
                        let child = self.child(schema, base, &child_path)?;
                        node.pattern_properties.push((source.clone(), regex(source, "u", base, path)?, child));
                    }
                }
                "oneRequired" | "anyRequired" => {
                    let properties = array(value, base, path, keyword)?;
                    let name = if keyword == "oneRequired" { "oneRequired" } else { "anyRequired" };
                    // The macro of ajv-keywords : nothing for no property, `required` for one, a choice for more.
                    let stands_for = match properties.len() {
                        0 => Json::Bool(true),
                        1 => serde_json::json!({ "required": properties }),
                        _ => {
                            let choices: Vec<Json> = properties
                                .iter()
                                .map(|property| serde_json::json!({ "required": [property] }))
                                .collect();
                            let combination = if name == "oneRequired" { "oneOf" } else { "anyOf" };
                            serde_json::json!({ combination: choices })
                        }
                    };
                    let child = self.child(&stands_for, base, &format!("{path}/{name}"))?;
                    node.macros.push((name, child));
                }
                "errorMessage" => node.error_message = Some(Box::new(error_message(value, base, path)?)),
                other => return Err(unsupported(base, path, format!("keyword '{other}'"))),
            }
        }

        node.reference_only = node.reference.is_some() && !other_rules;
        node.number_group = node.maximum.is_some()
            || node.minimum.is_some()
            || node.exclusive_maximum.is_some()
            || node.exclusive_minimum.is_some()
            || node.multiple_of.is_some()
            || node.format.is_some();
        node.string_group = node.max_length.is_some()
            || node.min_length.is_some()
            || node.pattern.is_some()
            || node.format.is_some()
            || node.regexp.is_some();
        node.array_group = node.max_items.is_some() || node.min_items.is_some() || node.items.is_some();
        node.object_group = node.max_properties.is_some()
            || node.min_properties.is_some()
            || object.contains_key("required")
            || node.additional.is_some()
            || object.contains_key("properties")
            || object.contains_key("patternProperties")
            || !node.macros.is_empty();
        // A single type whose group of keywords runs reports the type itself, after the keywords of no type.
        let type_in_group = match node.types.as_slice() {
            [Type::Number] => node.number_group,
            [Type::String] => node.string_group,
            [Type::Array] => node.array_group,
            [Type::Object] => node.object_group,
            _ => false,
        };
        node.type_first = !node.types.is_empty() && !type_in_group;

        self.out.nodes[id] = node;
        Ok(())
    }

    fn reference(&mut self, value: &Json, base: &str, path: &str) -> Result<Reference, CompileError> {
        let written = text(value, base, path, "$ref")?;
        let target = resolve(base, written);
        let Some(target) = target else {
            return Err(unsupported(base, path, format!("$ref '{written}' into a part of a schema")));
        };
        let Some(source) = self.sources.get(&target) else {
            return Err(CompileError::UnknownReference { from: base.to_owned(), reference: written.to_owned() });
        };
        let inline = if has_reference(source) { None } else { Some(written.to_owned()) };
        let node = self.root(&target, base)?;
        Ok(Reference { node, inline })
    }
}

/// The `$id` a `$ref` names, written relative to the `$id` of the schema holding it. `None` when it names a part
/// of a schema (a fragment which is not empty).
fn resolve(base: &str, reference: &str) -> Option<String> {
    let (address, fragment) = reference.split_once('#').unwrap_or((reference, ""));
    if !fragment.is_empty() {
        return None;
    }
    if address.is_empty() {
        return Some(base.to_owned());
    }
    if address.contains("://") {
        return Some(address.to_owned());
    }
    // Relative to the base : in place of its last segment.
    let directory = base.rfind('/').map_or("", |slash| &base[..=slash]);
    Some(format!("{directory}{address}"))
}

/// Ajv's `hasRef` : whether a `$ref` is written anywhere in the schema.
fn has_reference(schema: &Json) -> bool {
    match schema {
        Json::Object(object) => object.iter().any(|(key, value)| {
            matches!(key.as_str(), "$ref" | "$recursiveRef" | "$recursiveAnchor" | "$dynamicRef" | "$dynamicAnchor")
                || has_reference(value)
        }),
        Json::Array(items) => items.iter().any(has_reference),
        _ => false,
    }
}

fn unsupported(base: &str, path: &str, problem: String) -> CompileError {
    CompileError::Unsupported { schema: base.to_owned(), path: path.to_owned(), problem }
}

fn text<'a>(value: &'a Json, base: &str, path: &str, keyword: &str) -> Result<&'a str, CompileError> {
    value.as_str().ok_or_else(|| unsupported(base, path, format!("'{keyword}' must be a text")))
}

fn array<'a>(value: &'a Json, base: &str, path: &str, keyword: &str) -> Result<&'a Vec<Json>, CompileError> {
    value.as_array().ok_or_else(|| unsupported(base, path, format!("'{keyword}' must be an array")))
}

fn map<'a>(value: &'a Json, base: &str, path: &str, keyword: &str) -> Result<&'a Map<String, Json>, CompileError> {
    value.as_object().ok_or_else(|| unsupported(base, path, format!("'{keyword}' must be an object")))
}

fn count(value: &Json, base: &str, path: &str, keyword: &str) -> Result<u64, CompileError> {
    value.as_u64().ok_or_else(|| unsupported(base, path, format!("'{keyword}' must be a whole number")))
}

/// A number, and the text Ajv prints for it in a message.
fn limit(value: &Json, base: &str, path: &str, keyword: &str) -> Result<(f64, String), CompileError> {
    let number = value.as_f64().ok_or_else(|| unsupported(base, path, format!("'{keyword}' must be a number")))?;
    Ok((number, value.to_string()))
}

fn regex(source: &str, flags: &str, base: &str, path: &str) -> Result<Regex, CompileError> {
    Regex::with_flags(source, flags)
        .map_err(|error| unsupported(base, path, format!("regular expression '{source}': {error}")))
}

/// `regexp` of ajv-keywords : `/pattern/flags` as a text, or `{pattern, flags}`.
fn regexp_keyword(value: &Json, base: &str, path: &str) -> Result<Regex, CompileError> {
    match value {
        Json::String(written) => {
            let inner = written.strip_prefix('/').and_then(|rest| rest.rfind('/').map(|slash| rest.split_at(slash)));
            let Some((source, flags)) = inner else {
                return Err(unsupported(base, path, format!("regexp '{written}' is not /pattern/flags")));
            };
            regex(source, &flags[1..], base, path)
        }
        Json::Object(object) => {
            let source = object.get("pattern").and_then(Json::as_str).unwrap_or_default();
            let flags = object.get("flags").and_then(Json::as_str).unwrap_or_default();
            regex(source, flags, base, path)
        }
        _ => Err(unsupported(base, path, "'regexp' must be a text or an object".to_owned())),
    }
}

fn error_message(value: &Json, base: &str, path: &str) -> Result<ErrorMessage, CompileError> {
    let message = |value: &Json| -> Result<String, CompileError> {
        let message =
            value.as_str().ok_or_else(|| unsupported(base, path, "an error message must be a text".to_owned()))?;
        if message.contains("${") {
            return Err(unsupported(base, path, "an error message with ${...}".to_owned()));
        }
        Ok(message.to_owned())
    };

    let mut out = ErrorMessage::default();
    match value {
        Json::String(_) => out.all = Some(message(value)?),
        Json::Object(object) => {
            for (key, value) in object {
                match (key.as_str(), value) {
                    ("properties", Json::Object(properties)) => {
                        let mut messages = Vec::with_capacity(properties.len());
                        for (property, value) in properties {
                            messages.push((property.clone(), message(value)?));
                        }
                        out.properties = Some(messages);
                    }
                    ("items", Json::Array(items)) => {
                        out.items = Some(items.iter().map(&message).collect::<Result<_, _>>()?);
                    }
                    ("properties" | "items", _) => {
                        return Err(unsupported(base, path, format!("errorMessage.{key}")));
                    }
                    (_, Json::Object(properties)) => {
                        let mut messages = Vec::with_capacity(properties.len());
                        for (property, value) in properties {
                            messages.push((property.clone(), message(value)?));
                        }
                        out.keyword_properties.get_or_insert_default().push((key.clone(), messages));
                    }
                    _ => {
                        let text = message(value)?;
                        if key == "_" {
                            out.all = Some(text.clone());
                        }
                        // `_` is among the keywords for ajv-errors too. No error has it as its keyword.
                        out.keywords.get_or_insert_default().push((key.clone(), text));
                    }
                }
            }
        }
        _ => return Err(unsupported(base, path, "errorMessage must be a text or an object".to_owned())),
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn one_schema_is_compiled_with_what_it_refers_to_and_nothing_else() {
        let mut ajv = Ajv::new();
        ajv.add_schema(json!({ "$id": "leaf", "type": "integer", "minimum": 1 })).expect("added");
        ajv.add_schema(json!({ "$id": "root", "type": "object", "properties": { "l": { "$ref": "leaf#" } } }))
            .expect("added");
        ajv.add_schema(json!({ "$id": "other", "type": "string", "pattern": "^a" })).expect("added");
        let root = ajv.compile_one("root").expect("compiled");
        assert!(root.compiled.roots.contains_key("leaf") && !root.compiled.roots.contains_key("other"));
        assert!(root.is_valid(&mut bson::bson!({ "l": 2 })));
        assert!(!root.is_valid(&mut bson::bson!({ "l": 0 })));
        // The same answers as the schema compiled with all the others.
        let mut all = Ajv::new();
        for schema in [
            json!({ "$id": "leaf", "type": "integer", "minimum": 1 }),
            json!({ "$id": "root", "type": "object", "properties": { "l": { "$ref": "leaf#" } } }),
        ] {
            all.add_schema(schema).expect("added");
        }
        all.compile().expect("compiled");
        let whole = all.validator("root").expect("a validator");
        for value in [bson::bson!({ "l": 2 }), bson::bson!({ "l": 0 }), bson::bson!({ "l": "x" }), bson::bson!(3)] {
            assert_eq!(root.validate(&mut value.clone()).err(), whole.validate(&mut value.clone()).err(), "{value}");
        }
        assert!(ajv.compile_one("missing").is_err());
    }

    #[test]
    fn references_are_resolved_against_the_id_of_the_schema() {
        assert_eq!(resolve("am://base/Query", "find#").as_deref(), Some("am://base/find"));
        assert_eq!(resolve("am://base/Query", "find").as_deref(), Some("am://base/find"));
        assert_eq!(resolve("am://base/Query", "#").as_deref(), Some("am://base/Query"));
        assert_eq!(resolve("am://base/Query", "other://x/y#").as_deref(), Some("other://x/y"));
        assert_eq!(resolve("Query", "find#").as_deref(), Some("find"));
        assert_eq!(resolve("am://base/Query", "find#/properties/a"), None);
    }

    #[test]
    fn a_schema_without_references_is_put_in_place() {
        let mut ajv = Ajv::new();
        ajv.add_schema(json!({ "$id": "a://b/leaf", "type": "string" })).expect("added");
        ajv.add_schema(json!({ "$id": "a://b/branch", "properties": { "x": { "$ref": "leaf#" } } })).expect("added");
        ajv.add_schema(
            json!({ "$id": "a://b/root", "properties": { "l": { "$ref": "leaf#" }, "b": { "$ref": "branch#" } } }),
        )
        .expect("added");
        ajv.compile().expect("compiled");

        let root = &ajv.compiled.nodes[ajv.compiled.roots["a://b/root"]];
        let reference = |name: &str| {
            let (_, node) = root.properties.iter().find(|(property, _)| property == name).expect("the property");
            ajv.compiled.nodes[*node].reference.as_ref().expect("a reference")
        };
        assert_eq!(reference("l").inline.as_deref(), Some("leaf#"));
        assert_eq!(reference("b").inline, None);
    }

    #[test]
    fn a_schema_can_refer_to_itself() {
        let mut ajv = Ajv::new();
        ajv.add_schema(json!({ "$id": "a://b/tree", "type": "object", "properties": { "children": { "type": "array", "items": { "$ref": "tree#" } } } }))
            .expect("added");
        ajv.compile().expect("compiled");
        assert!(ajv.validator("a://b/tree").is_some());
        assert!(ajv.validator("a://b/other").is_none());
    }

    #[test]
    fn what_is_not_known_is_refused() {
        let mut ajv = Ajv::new();
        assert!(matches!(ajv.add_schema(json!({ "type": "string" })), Err(CompileError::NoId)));
        ajv.add_schema(json!({ "$id": "x", "uniqueItems": true })).expect("added");
        assert!(matches!(ajv.add_schema(json!({ "$id": "x" })), Err(CompileError::Duplicate(_))));
        assert!(matches!(ajv.compile(), Err(CompileError::Unsupported { .. })));

        let mut ajv = Ajv::new();
        ajv.add_schema(json!({ "$id": "y", "$ref": "missing#" })).expect("added");
        assert!(matches!(ajv.compile(), Err(CompileError::UnknownReference { .. })));
    }

    #[test]
    fn the_type_is_checked_first_unless_its_own_keywords_run() {
        let mut ajv = Ajv::new();
        ajv.add_schema(json!({ "$id": "plain", "type": "string" })).expect("added");
        ajv.add_schema(json!({ "$id": "trimmed", "type": "string", "transform": ["trim"] })).expect("added");
        ajv.add_schema(json!({ "$id": "limited", "type": "string", "minLength": 1 })).expect("added");
        ajv.add_schema(json!({ "$id": "whole", "type": "integer", "minimum": 1 })).expect("added");
        ajv.add_schema(json!({ "$id": "union", "type": ["string", "object"], "minLength": 1 })).expect("added");
        ajv.compile().expect("compiled");
        let type_first = |id: &str| ajv.compiled.nodes[ajv.compiled.roots[id]].type_first;
        assert!(type_first("plain"));
        assert!(type_first("trimmed"));
        assert!(!type_first("limited"));
        assert!(type_first("whole"));
        assert!(type_first("union"));
    }
}
