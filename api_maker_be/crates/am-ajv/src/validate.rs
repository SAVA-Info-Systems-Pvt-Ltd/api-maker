//! Validation, in the steps of the code Ajv generates for a schema.
//!
//! Ajv runs the keywords of a schema in groups : the ones of no type first (`$ref`, `const`, `transform`, `enum`,
//! `not`, `anyOf`, `oneOf`, `allOf`, `if`), then the ones of numbers, of texts, of arrays and of objects, and
//! `errorMessage` last. With `allErrors` nothing stops at the first error.

use std::borrow::Cow;

use bson::Bson;

use crate::compile::{Additional, Compiled, ErrorMessage, Node, NodeId, Transform};
use crate::value::{self, Type};

/// One error of a validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationError {
    /// The keyword which failed. `errorMessage` for a message which stands for other errors.
    pub keyword: String,
    /// JSON pointer to the value in the data.
    pub instance_path: String,
    /// Where the keyword is in the schema.
    pub schema_path: String,
    /// The message. It can be empty, see [`crate::Validator::validate`].
    pub message: String,
}

struct Raised {
    keyword: Cow<'static, str>,
    instance_path: String,
    schema_path: String,
    message: String,
    /// `params.missingProperty` of `required`.
    property: Option<String>,
    /// ajv-errors has put this error into a message.
    used: bool,
}

enum Segment<'a> {
    /// A property written in a schema.
    Property(&'a str),
    /// A key of the data which no schema names (`additionalProperties`, `patternProperties`).
    Key(String),
    /// An item of an array.
    Index(usize),
}

pub(crate) struct Run<'a> {
    compiled: &'a Compiled,
    /// The errors of the function Ajv is in : a schema which is called has its own.
    errors: Vec<Raised>,
    /// Where the validation is in the data.
    path: Vec<Segment<'a>>,
    /// How many segments of `path` lead to the value the function Ajv is in was called for.
    function_start: usize,
    /// Where the schemas of the function are named from : `#`, or the `$ref` the schema was put in place for.
    prefix: &'a str,
    /// Off inside the condition of `if` and inside `not` : ajv-errors does nothing there.
    messages: bool,
}

impl<'a> Run<'a> {
    pub(crate) fn new(compiled: &'a Compiled) -> Self {
        Self { compiled, errors: Vec::new(), path: Vec::new(), function_start: 0, prefix: "#", messages: true }
    }

    pub(crate) fn validate(mut self, root: NodeId, data: &mut Bson) -> Result<(), Vec<ValidationError>> {
        self.node(root, data, false);
        if self.errors.is_empty() {
            return Ok(());
        }
        Err(self
            .errors
            .into_iter()
            .map(|error| ValidationError {
                keyword: error.keyword.into_owned(),
                instance_path: error.instance_path,
                schema_path: error.schema_path,
                message: error.message,
            })
            .collect())
    }

    fn instance_path(&self) -> String {
        let mut out = String::new();
        for segment in &self.path {
            match segment {
                Segment::Property(key) => value::push_pointer_segment(&mut out, key),
                Segment::Key(key) => value::push_pointer_segment(&mut out, key),
                Segment::Index(index) => {
                    out.push('/');
                    out.push_str(&index.to_string());
                }
            }
        }
        out
    }

    /// Whether the code of ajv-errors knows how long the path of the current value is.
    ///
    /// It writes `<path>.length`, where `<path>` is the expression Ajv builds for the path : the path the function
    /// was called with, plus the texts and variables which lead from there to the value. `.length` then belongs
    /// to the last piece of that sum only. The result is the length of the path in two cases : nothing was added
    /// to the path of the function, or the function was called for the whole value and only properties written in
    /// schemas lead to the current one (the sum is then `"" + "<all of them>".length`). In every other case it is
    /// a text like `/items/07`, and what ajv-errors does with it is in `error_message`.
    fn path_length_is_known(&self) -> bool {
        let added = &self.path[self.function_start..];
        added.is_empty()
            || (self.function_start == 0 && added.iter().all(|segment| matches!(segment, Segment::Property(_))))
    }

    fn raise(&mut self, node: &Node, keyword: &'static str, message: String) {
        self.raise_with(node, keyword, message, None);
    }

    fn raise_with(&mut self, node: &Node, keyword: &'static str, message: String, property: Option<String>) {
        self.errors.push(Raised {
            keyword: Cow::Borrowed(keyword),
            instance_path: self.instance_path(),
            schema_path: format!("{}{}/{keyword}", self.prefix, node.path),
            message,
            property,
            used: false,
        });
    }

    /// A schema which runs for nothing but its answer : its errors are dropped.
    fn is_valid(&mut self, id: NodeId, data: &mut Bson, has_parent: bool) -> bool {
        let before = self.errors.len();
        let messages = std::mem::replace(&mut self.messages, false);
        self.node(id, data, has_parent);
        self.messages = messages;
        let valid = self.errors.len() == before;
        self.errors.truncate(before);
        valid
    }

    /// Runs a schema, and says whether it added no error.
    fn passes(&mut self, id: NodeId, data: &mut Bson, has_parent: bool) -> bool {
        let before = self.errors.len();
        self.node(id, data, has_parent);
        self.errors.len() == before
    }

    fn reference(&mut self, node: &'a Node, data: &mut Bson, has_parent: bool) {
        let Some(reference) = &node.reference else { return };
        if let Some(written) = &reference.inline {
            let prefix = std::mem::replace(&mut self.prefix, written);
            self.node(reference.node, data, has_parent);
            self.prefix = prefix;
        } else {
            // A function of its own : it starts without errors, which is what its `errorMessage` looks at, and the
            // caller appends what it ends with.
            let prefix = std::mem::replace(&mut self.prefix, "#");
            let function_start = std::mem::replace(&mut self.function_start, self.path.len());
            let outer = std::mem::take(&mut self.errors);
            self.node(reference.node, data, has_parent);
            let inner = std::mem::replace(&mut self.errors, outer);
            self.errors.extend(inner);
            self.function_start = function_start;
            self.prefix = prefix;
        }
    }

    fn node(&mut self, id: NodeId, data: &mut Bson, has_parent: bool) {
        let node: &'a Node = &self.compiled.nodes[id];
        if node.reference_only {
            self.reference(node, data, has_parent);
            return;
        }

        if node.type_first && !node.types.iter().any(|kind| kind.matches(data)) {
            self.raise(node, "type", format!("must be {}", node.type_text));
        }

        self.keywords_of_no_type(node, data, has_parent);
        self.keywords_of_numbers(node, data);
        self.keywords_of_texts(node, data);
        self.keywords_of_arrays(node, data);
        self.keywords_of_objects(node, data, has_parent);

        if self.messages
            && !self.errors.is_empty()
            && let Some(message) = &node.error_message
        {
            self.error_message(node, message, data);
        }
    }

    /// The type of a schema with one type is reported by the group of that type, when the group runs.
    fn type_in_group(&mut self, node: &Node, group: Type) {
        if !node.type_first && node.types.as_slice() == [group] {
            self.raise(node, "type", format!("must be {}", node.type_text));
        }
    }

    fn keywords_of_no_type(&mut self, node: &'a Node, data: &mut Bson, has_parent: bool) {
        self.reference(node, data, has_parent);

        if let Some(constant) = &node.constant
            && !value::equals(data, constant)
        {
            self.raise(node, "const", "must be equal to constant".to_owned());
        }

        // ajv-keywords changes a text only where it can write it back : in an object or an array.
        if has_parent
            && !node.transform.is_empty()
            && let Bson::String(text) = data
        {
            for transform in &node.transform {
                let changed = match transform {
                    Transform::Trim => value::js_trim(text).to_owned(),
                    Transform::TrimStart => text.trim_start_matches(value::is_js_space).to_owned(),
                    Transform::TrimEnd => text.trim_end_matches(value::is_js_space).to_owned(),
                    Transform::ToLowerCase => text.to_lowercase(),
                    Transform::ToUpperCase => text.to_uppercase(),
                };
                *text = changed;
            }
        }

        if let Some(allowed) = &node.enumeration
            && !allowed.iter().any(|allowed| value::equals(data, allowed))
        {
            self.raise(node, "enum", "must be equal to one of the allowed values".to_owned());
        }

        if let Some(not) = node.not
            && self.is_valid(not, data, has_parent)
        {
            self.raise(node, "not", "must NOT be valid".to_owned());
        }

        if let Some(choices) = &node.any_of {
            let before = self.errors.len();
            let mut valid = false;
            for choice in choices {
                if self.passes(*choice, data, has_parent) {
                    valid = true;
                    break;
                }
            }
            if valid {
                self.errors.truncate(before);
            } else {
                self.raise(node, "anyOf", "must match a schema in anyOf".to_owned());
            }
        }

        if let Some(choices) = &node.one_of {
            let before = self.errors.len();
            let mut valid = false;
            for (index, choice) in choices.iter().enumerate() {
                let choice_valid = self.passes(*choice, data, has_parent);
                // The code of Ajv, as it is : a third valid schema makes the value valid again.
                if index > 0 && choice_valid && valid {
                    valid = false;
                } else if choice_valid {
                    valid = true;
                }
            }
            if valid {
                self.errors.truncate(before);
            } else {
                self.raise(node, "oneOf", "must match exactly one schema in oneOf".to_owned());
            }
        }

        if let Some(all) = &node.all_of {
            for schema in all {
                self.node(*schema, data, has_parent);
            }
        }

        if let Some(condition) = node.condition
            && (node.then.is_some() || node.otherwise.is_some())
        {
            let holds = self.is_valid(condition, data, has_parent);
            let (clause, name) = if holds { (node.then, "then") } else { (node.otherwise, "else") };
            if let Some(clause) = clause
                && !self.passes(clause, data, has_parent)
            {
                self.raise(node, "if", format!("must match \"{name}\" schema"));
            }
        }
    }

    fn keywords_of_numbers(&mut self, node: &Node, data: &Bson) {
        if !node.number_group {
            return;
        }
        let Some(number) = value::number(data) else {
            self.type_in_group(node, Type::Number);
            return;
        };
        if let Some((maximum, text)) = node.maximum.as_deref()
            && number > *maximum
        {
            self.raise(node, "maximum", format!("must be <= {text}"));
        }
        if let Some((minimum, text)) = node.minimum.as_deref()
            && number < *minimum
        {
            self.raise(node, "minimum", format!("must be >= {text}"));
        }
        if let Some((maximum, text)) = node.exclusive_maximum.as_deref()
            && number >= *maximum
        {
            self.raise(node, "exclusiveMaximum", format!("must be < {text}"));
        }
        if let Some((minimum, text)) = node.exclusive_minimum.as_deref()
            && number <= *minimum
        {
            self.raise(node, "exclusiveMinimum", format!("must be > {text}"));
        }
        if let Some((divisor, text)) = node.multiple_of.as_deref() {
            let division = number / divisor;
            if division != division.trunc() {
                self.raise(node, "multipleOf", format!("must be multiple of {text}"));
            }
        }
    }

    fn keywords_of_texts(&mut self, node: &Node, data: &Bson) {
        if !node.string_group {
            return;
        }
        let (Bson::String(text) | Bson::Symbol(text)) = data else {
            self.type_in_group(node, Type::String);
            return;
        };
        if let Some(maximum) = node.max_length
            && value::code_points(text) > maximum
        {
            self.raise(node, "maxLength", format!("must NOT have more than {maximum} characters"));
        }
        if let Some(minimum) = node.min_length
            && value::code_points(text) < minimum
        {
            self.raise(node, "minLength", format!("must NOT have fewer than {minimum} characters"));
        }
        if let Some((source, pattern)) = node.pattern.as_deref()
            && pattern.find(text).is_none()
        {
            self.raise(node, "pattern", format!("must match pattern \"{source}\""));
        }
        if let Some(format) = node.format
            && !format.is_valid(text)
        {
            self.raise(node, "format", format!("must match format \"{}\"", format.name()));
        }
        if let Some(regexp) = &node.regexp
            && regexp.find(text).is_none()
        {
            self.raise(node, "regexp", "must pass \"regexp\" keyword validation".to_owned());
        }
    }

    fn keywords_of_arrays(&mut self, node: &'a Node, data: &mut Bson) {
        if !node.array_group {
            return;
        }
        let Bson::Array(items) = data else {
            self.type_in_group(node, Type::Array);
            return;
        };
        let length = items.len() as u64;
        if let Some(maximum) = node.max_items
            && length > maximum
        {
            self.raise(node, "maxItems", format!("must NOT have more than {maximum} items"));
        }
        if let Some(minimum) = node.min_items
            && length < minimum
        {
            self.raise(node, "minItems", format!("must NOT have fewer than {minimum} items"));
        }
        if let Some(schema) = node.items {
            for (index, item) in items.iter_mut().enumerate() {
                self.path.push(Segment::Index(index));
                self.node(schema, item, true);
                self.path.pop();
            }
        }
    }

    fn keywords_of_objects(&mut self, node: &'a Node, data: &mut Bson, has_parent: bool) {
        if !node.object_group {
            return;
        }
        if !value::is_object(data) {
            self.type_in_group(node, Type::Object);
            return;
        }
        // An instance of a class (an id, a date) is an object without properties of its own for the schemas.
        let mut none = bson::Document::new();
        let object = if let Bson::Document(document) = data { document } else { &mut none };

        let count = object.len() as u64;
        if let Some(maximum) = node.max_properties
            && count > maximum
        {
            self.raise(node, "maxProperties", format!("must NOT have more than {maximum} properties"));
        }
        if let Some(minimum) = node.min_properties
            && count < minimum
        {
            self.raise(node, "minProperties", format!("must NOT have fewer than {minimum} properties"));
        }

        for property in &node.required {
            if matches!(object.get(property), None | Some(Bson::Undefined)) {
                self.raise_with(
                    node,
                    "required",
                    format!("must have required property '{property}'"),
                    Some(property.clone()),
                );
            }
        }

        match &node.additional {
            None | Some(Additional::Allowed) => {}
            Some(additional) => {
                // Every key counts, also one whose value is undefined. Keys are owned by the document being
                // changed below, so they are copied first.
                let keys: Vec<String> = object
                    .keys()
                    .filter(|key| {
                        !node.property_names.contains(*key)
                            && !node.pattern_properties.iter().any(|(_, pattern, _)| pattern.find(key).is_some())
                    })
                    .cloned()
                    .collect();
                for key in keys {
                    match additional {
                        Additional::Refused => {
                            self.raise(node, "additionalProperties", "must NOT have additional properties".to_owned());
                        }
                        Additional::Schema(schema) => {
                            if let Some(value) = object.get_mut(&key) {
                                self.keyed(*schema, key, value);
                            }
                        }
                        Additional::Allowed => {}
                    }
                }
            }
        }

        for (property, schema) in &node.properties {
            if let Some(value) = object.get_mut(property)
                && !matches!(value, Bson::Undefined)
            {
                self.path.push(Segment::Property(property));
                self.node(*schema, value, true);
                self.path.pop();
            }
        }

        for (_, pattern, schema) in &node.pattern_properties {
            let keys: Vec<String> = object.keys().filter(|key| pattern.find(key).is_some()).cloned().collect();
            for key in keys {
                if let Some(value) = object.get_mut(&key) {
                    self.keyed(*schema, key, value);
                }
            }
        }

        for (keyword, schema) in &node.macros {
            let before = self.errors.len();
            self.node(*schema, data, has_parent);
            if self.errors.len() != before {
                self.raise(node, keyword, format!("must pass \"{keyword}\" keyword validation"));
            }
        }
    }

    /// A schema for the value of a key which is not written in the schema.
    fn keyed(&mut self, schema: NodeId, key: String, value: &mut Bson) {
        self.path.push(Segment::Key(key));
        self.node(schema, value, true);
        self.path.pop();
    }

    /// ajv-errors : puts the messages of the schema in place of the errors they are written for.
    fn error_message(&mut self, node: &Node, message: &ErrorMessage, data: &Bson) {
        let instance_path = self.instance_path();
        let schema_path = format!("{}{}", self.prefix, node.path);

        if let Some(keywords) = &message.keywords {
            let mut found = vec![false; keywords.len()];
            for error in &mut self.errors {
                if error.keyword == "errorMessage" || error.used || error.instance_path != instance_path {
                    continue;
                }
                let Some(position) = keywords.iter().position(|(keyword, _)| *keyword == error.keyword) else {
                    continue;
                };
                if is_keyword_of(&error.schema_path, &schema_path) {
                    found[position] = true;
                    error.used = true;
                }
            }
            // `singleError` : one error for all of them. It is written even when nothing was found : empty then.
            let mut text = String::new();
            for ((_, keyword_message), found) in keywords.iter().zip(found) {
                if found {
                    if !text.is_empty() {
                        text.push(';');
                    }
                    text.push_str(keyword_message);
                }
            }
            self.message(text, instance_path.clone(), &schema_path);
        }

        if let Some(keywords) = &message.keyword_properties {
            let mut found: Vec<Vec<bool>> =
                keywords.iter().map(|(_, properties)| vec![false; properties.len()]).collect();
            for error in &mut self.errors {
                if error.keyword == "errorMessage" || error.used || error.instance_path != instance_path {
                    continue;
                }
                let Some(position) = keywords.iter().position(|(keyword, _)| *keyword == error.keyword) else {
                    continue;
                };
                if !is_keyword_of(&error.schema_path, &schema_path) {
                    continue;
                }
                // The parameter naming the property : `missingProperty` of `required`.
                let Some(property) = &error.property else { continue };
                if let Some(index) = keywords[position].1.iter().position(|(name, _)| name == property) {
                    found[position][index] = true;
                    error.used = true;
                }
            }
            for ((_, properties), found) in keywords.iter().zip(found) {
                for ((_, property_message), found) in properties.iter().zip(found) {
                    if found {
                        self.message(property_message.clone(), instance_path.clone(), &schema_path);
                    }
                }
            }
        }

        self.child_messages(message, data, &instance_path, &schema_path);

        if let Some(all) = &message.all {
            // Errors of what is below the value are only found where ajv-errors knows the length of the path.
            let below_too = self.path_length_is_known();
            let mut found = false;
            for error in &mut self.errors {
                if error.keyword == "errorMessage" || error.used {
                    continue;
                }
                let here_or_below = error.instance_path == instance_path
                    || (below_too
                        && error.instance_path.starts_with(&instance_path)
                        && error.instance_path.as_bytes().get(instance_path.len()) == Some(&b'/'));
                let of_this_schema = error.schema_path.starts_with(&schema_path)
                    && error.schema_path.as_bytes().get(schema_path.len()) == Some(&b'/');
                if here_or_below && of_this_schema {
                    found = true;
                    error.used = true;
                }
            }
            if found {
                self.message(all.clone(), instance_path, &schema_path);
            }
        }

        self.errors.retain(|error| !error.used);
    }

    /// The messages for the errors of properties and of items.
    fn child_messages(&mut self, message: &ErrorMessage, data: &Bson, instance_path: &str, schema_path: &str) {
        let is_array = matches!(data, Bson::Array(_));
        let is_object = value::is_object(data);
        let items: Vec<(String, &String)>;
        let children: Vec<(&str, &String)> = match (&message.properties, &message.items) {
            (_, Some(messages)) if is_array => {
                items = messages.iter().enumerate().map(|(index, message)| (index.to_string(), message)).collect();
                items.iter().map(|(index, message)| (index.as_str(), *message)).collect()
            }
            (Some(messages), _) if is_object => {
                messages.iter().map(|(name, message)| (name.as_str(), message)).collect()
            }
            _ => return,
        };

        // Where the length of the path is not known, the whole path of the error is looked at instead of what
        // follows the path of this schema : its first segment is taken for the child.
        let skip = if self.path_length_is_known() { instance_path.len() } else { 0 };
        let mut found = vec![false; children.len()];
        for error in &mut self.errors {
            if error.keyword == "errorMessage" || error.used || !error.instance_path.starts_with(instance_path) {
                continue;
            }
            // /^\/([^/]*)(?:\/|$)/
            let Some(below) = error.instance_path[skip..].strip_prefix('/') else { continue };
            let child = value::unescape_pointer_segment(below.split('/').next().unwrap_or_default());
            if let Some(position) = children.iter().position(|(name, _)| *name == child) {
                found[position] = true;
                error.used = true;
            }
        }
        for ((name, child_message), found) in children.iter().zip(found) {
            if found {
                let mut path = instance_path.to_owned();
                value::push_pointer_segment(&mut path, name);
                self.message((*child_message).clone(), path, schema_path);
            }
        }
    }

    fn message(&mut self, message: String, instance_path: String, schema_path: &str) {
        self.errors.push(Raised {
            keyword: Cow::Borrowed("errorMessage"),
            instance_path,
            schema_path: format!("{schema_path}/errorMessage"),
            message,
            property: None,
            used: false,
        });
    }
}

/// Whether `error_path` names a keyword written in the schema at `schema_path` itself : `<schema_path>/<keyword>`.
fn is_keyword_of(error_path: &str, schema_path: &str) -> bool {
    error_path
        .strip_prefix(schema_path)
        .and_then(|rest| rest.strip_prefix('/'))
        .is_some_and(|keyword| !keyword.contains('/'))
}
