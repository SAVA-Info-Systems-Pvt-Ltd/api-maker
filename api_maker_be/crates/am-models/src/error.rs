//! What mongoose says when a value does not fit a schema.

use bson::{Bson, Document, doc};

use crate::inspect::inspect;

/// What was wrong underneath a cast error.
#[derive(Debug, Clone, PartialEq)]
pub enum Reason {
    /// Another value which could not be cast.
    Cast(Box<CastError>),
    /// Something handed to a sub document which is no object, in mongoose's words.
    NoObject(String),
}

impl Reason {
    /// The name of the error.
    #[must_use]
    pub fn name(&self) -> &'static str {
        match self {
            Self::Cast(_) => "CastError",
            Self::NoObject(_) => "ObjectParameterError",
        }
    }
}

/// A value which could not be made into what its path holds.
#[derive(Debug, Clone, PartialEq)]
pub struct CastError {
    /// What the value should have become (`string`, `Number`, `[string]`, `embedded`, …).
    pub kind: String,
    /// The value (boxed : an error travels through many results).
    pub value: Box<Bson>,
    /// The path, inside the document the error happened in.
    pub path: String,
    /// What went wrong underneath, when mongoose tells it.
    pub reason: Option<Reason>,
    /// The model, for a value of a filter.
    pub model: Option<String>,
    /// The key of an update which reached the path through a position or a sub document (`$fullPath`,
    /// `hooks.0.name`) : the JSON of the error names it, its message names `path`.
    pub full_path: Option<Box<str>>,
}

impl CastError {
    /// A cast error without a reason.
    #[must_use]
    pub fn new(kind: &str, value: Bson, path: &str) -> Self {
        Self {
            kind: kind.to_owned(),
            value: Box::new(value),
            path: path.to_owned(),
            reason: None,
            model: None,
            full_path: None,
        }
    }

    /// The same error, because of something.
    #[must_use]
    pub fn because_of(mut self, reason: Reason) -> Self {
        self.reason = Some(reason);
        self
    }

    /// `Cast to Number failed for value "abc" (type string) at path "count"`
    #[must_use]
    pub fn message(&self) -> String {
        let mut message = format!(
            "Cast to {} failed for value {} (type {}) at path \"{}\"",
            self.kind,
            string_value(&self.value),
            value_type(&self.value),
            self.path
        );
        if let Some(model) = &self.model {
            message.push_str(&format!(" for model \"{model}\""));
        }
        if let Some(reason) = &self.reason {
            message.push_str(&format!(" because of \"{}\"", reason.name()));
        }
        message
    }
}

impl CastError {
    /// The error as the Node.js backend writes it, every own property in its order (`Error.prototype.toJSON`) :
    /// `stringValue`, `valueType`, `kind`, `value`, `path`, `reason`, `name`, `message`. The reason is what the
    /// cast function of the schema type threw : `null` for a text, an `Error` for a number, an `AssertionError`
    /// for a date, the `BSONError` of an id, the `CastError` of a value of a list.
    #[must_use]
    pub fn json(&self) -> Document {
        let mut json = doc! {
            "stringValue": string_value(&self.value),
            "valueType": value_type(&self.value),
            "kind": self.kind.as_str(),
            "value": match self.value.as_ref() { Bson::Undefined => Bson::Null, other => other.clone() },
        };
        // The cast of a boolean throws without a path (`castBoolean(value)`).
        if !(self.kind == "boolean" && self.path == "undefined") {
            json.insert("path", self.full_path.as_deref().unwrap_or(&self.path));
        }
        let reason = match &self.reason {
            Some(Reason::Cast(inner)) => Some(Bson::Document(inner.json())),
            Some(Reason::NoObject(message)) => Some(Bson::Document(error_json("ObjectParameterError", message))),
            None => self.underneath(),
        };
        if let Some(reason) = reason {
            json.insert("reason", reason);
        }
        json.insert("name", "CastError");
        json.insert("message", self.message());
        json
    }

    /// What the cast function of the kind threws, when the error does not carry it.
    fn underneath(&self) -> Option<Bson> {
        let thrown = match self.kind.as_str() {
            "string" => return Some(Bson::Null),
            "Number" => error_json("Error", "Cast to Number failed: value is not a valid number"),
            "ObjectId" => {
                error_json("BSONError", "input must be a 24 character hex string, 12 byte Uint8Array, or an integer")
            }
            "date" => {
                // `assert.ok(...)` of `castDate`, its expression in the message.
                let expression = if matches!(self.value.as_ref(), Bson::Boolean(_)) {
                    "typeof value !== 'boolean'"
                } else {
                    "false"
                };
                let message = format!("The expression evaluated to a falsy value:\n\n  assert.ok({expression})\n");
                doc! {
                    "stack": format!("AssertionError [ERR_ASSERTION]: {message}"),
                    "message": message,
                    "generatedMessage": true,
                    "name": "AssertionError",
                    "code": "ERR_ASSERTION",
                    "actual": false,
                    "expected": true,
                    "operator": "==",
                }
            }
            _ => return None,
        };
        Some(Bson::Document(thrown))
    }
}

/// An `Error` of JavaScript as JSON : its stack (here its first line) and its message.
fn error_json(name: &str, message: &str) -> Document {
    doc! { "stack": format!("{name}: {message}"), "message": message }
}

/// What mongoose says about something handed to a document which is no object.
#[must_use]
pub fn no_object_message(value: &Bson) -> String {
    format!(
        "Parameter \"obj\" to Document() must be an object, got {} (type {})",
        string_value(value),
        value_type(value)
    )
}

/// The value of a cast error, as its message names it.
#[must_use]
pub fn string_value(value: &Bson) -> String {
    let mut text = inspect(value);
    if text.starts_with('\'') {
        text.replace_range(..1, "\"");
    }
    if text.ends_with('\'') {
        text.replace_range(text.len() - 1.., "\"");
    }
    if text.starts_with('"') { text } else { format!("\"{text}\"") }
}

/// The kind of a value, as a cast error names it.
#[must_use]
pub fn value_type(value: &Bson) -> &'static str {
    match value {
        Bson::Null => "null",
        Bson::Undefined => "undefined",
        Bson::String(_) => "string",
        Bson::Boolean(_) => "boolean",
        Bson::Int32(_) | Bson::Int64(_) | Bson::Double(_) => "number",
        Bson::Array(_) => "Array",
        Bson::ObjectId(_) => "ObjectId",
        Bson::DateTime(_) => "Date",
        _ => "Object",
    }
}

/// One thing which is wrong with a document.
#[derive(Debug, Clone, PartialEq)]
pub enum Problem {
    /// A value which could not be cast.
    Cast(CastError),
    /// An item of a list of sub documents which is no object.
    NoObject {
        /// What mongoose says about it.
        message: String,
    },
    /// A path which needs a value and has none.
    Required {
        /// The path, inside the document it belongs to.
        path: String,
        /// The message of the schema.
        message: String,
        /// What the path holds (`Bson::Undefined` for nothing).
        value: Bson,
    },
}

impl Problem {
    /// The message of the error.
    #[must_use]
    pub fn message(&self) -> String {
        match self {
            Self::Cast(error) => error.message(),
            Self::NoObject { message } | Self::Required { message, .. } => message.clone(),
        }
    }

    /// The entry of the `errors` an API answers with (`GeneralUtils.getErrorsArray`).
    #[must_use]
    pub fn answer(&self) -> Document {
        let (kind, path, value) = match self {
            Self::Cast(error) => ("CastError", &error.path, error.value.as_ref()),
            Self::Required { path, value, .. } => ("required", path, value),
            Self::NoObject { message } => {
                return doc! { "type": "ObjectParameterError", "message": message.as_str() };
            }
        };
        let mut answer = doc! { "type": kind, "field": path.as_str(), "message": self.message() };
        if !matches!(value, Bson::Undefined) {
            answer.insert("value", value.clone());
        }
        answer
    }
}

/// A document which is not valid : every path with what is wrong with it, in the order mongoose found them.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ValidationError {
    /// The name of the model.
    pub model: String,
    /// The paths (from the top of the document) and their problems.
    pub errors: Vec<(String, Problem)>,
}

impl ValidationError {
    /// Notes a problem, unless the path has one already.
    pub fn add(&mut self, path: String, problem: Problem) {
        if !self.has(&path) {
            self.errors.push((path, problem));
        }
    }

    /// Whether a path has a problem.
    #[must_use]
    pub fn has(&self, path: &str) -> bool {
        self.errors.iter().any(|(key, _)| key == path)
    }

    /// Whether nothing is wrong.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.errors.is_empty()
    }

    /// `am_users validation failed: email: Path `email` is required., name: …`
    #[must_use]
    pub fn message(&self) -> String {
        let problems: Vec<String> =
            self.errors.iter().map(|(path, problem)| format!("{path}: {}", problem.message())).collect();
        format!("{} validation failed: {}", self.model, problems.join(", "))
    }

    /// The `errors` an API answers with.
    #[must_use]
    pub fn answer(&self) -> Vec<Bson> {
        self.errors.iter().map(|(_, problem)| Bson::Document(problem.answer())).collect()
    }
}

/// Why mongoose refused something.
#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    /// A document which is not valid.
    Validation(ValidationError),
    /// A value of an update or a filter which could not be cast.
    Cast(CastError),
    /// Anything else, in mongoose's words.
    Other {
        /// The name of the error (`MongooseError`, `Error`, …).
        name: &'static str,
        /// Its message.
        message: String,
    },
}

impl Error {
    /// The message of the error.
    #[must_use]
    pub fn message(&self) -> String {
        match self {
            Self::Validation(error) => error.message(),
            Self::Cast(error) => error.message(),
            Self::Other { message, .. } => message.clone(),
        }
    }

    /// The name of the error.
    #[must_use]
    pub fn name(&self) -> &'static str {
        match self {
            Self::Validation(_) => "ValidationError",
            Self::Cast(_) => "CastError",
            Self::Other { name, .. } => name,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bson::bson;

    #[test]
    fn a_cast_error_names_the_value_as_mongoose_does() {
        let error = CastError::new("string", bson!([1]), "name");
        assert_eq!(error.message(), "Cast to string failed for value \"[ 1 ]\" (type Array) at path \"name\"");
        let inner = CastError::new("boolean", Bson::String("  padded  ".to_owned()), "undefined");
        let error = CastError::new("Boolean", Bson::String("  padded  ".to_owned()), "active")
            .because_of(Reason::Cast(Box::new(inner)));
        assert_eq!(
            error.message(),
            "Cast to Boolean failed for value \"  padded  \" (type string) at path \"active\" because of \"CastError\""
        );
        let error = CastError::new("ObjectId", bson!(12), "_id");
        assert_eq!(error.message(), "Cast to ObjectId failed for value \"12\" (type number) at path \"_id\"");
        let error = CastError::new("string", bson!({"$x": 1}), "name");
        assert_eq!(error.message(), "Cast to string failed for value \"{ '$x': 1 }\" (type Object) at path \"name\"");
    }

    #[test]
    fn the_errors_of_a_document_are_one_message() {
        let mut error = ValidationError { model: "am_users".to_owned(), errors: Vec::new() };
        for path in ["email", "name"] {
            error.add(
                path.to_owned(),
                Problem::Required {
                    path: path.to_owned(),
                    message: format!("Path `{path}` is required."),
                    value: Bson::Undefined,
                },
            );
        }
        assert_eq!(
            error.message(),
            "am_users validation failed: email: Path `email` is required., name: Path `name` is required."
        );
        assert_eq!(
            Bson::Array(error.answer()),
            bson!([
                {"type": "required", "field": "email", "message": "Path `email` is required."},
                {"type": "required", "field": "name", "message": "Path `name` is required."}
            ])
        );
    }
}
