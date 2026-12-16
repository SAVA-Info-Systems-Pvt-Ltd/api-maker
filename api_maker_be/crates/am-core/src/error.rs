//! What goes wrong on the way to an answer.
//!
//! The APIs know two kinds of failure, and answer them differently. A list of errors for the client
//! (`throw [{ code, message }]` in the Node.js backend) is answered as it is : the first error decides the status.
//! Anything else which is thrown (an error of a driver, a bug) is an [`Exception`], which the database of the
//! request may have its own words for.

use bson::{Bson, Document, doc};

use crate::consts::status;

/// One error of an answer : `code`, `message` and whatever else the error says (`field`, `type`, `value`), in the
/// order they are written to the client.
pub type ResponseError = Document;

/// What was thrown.
#[derive(Debug, Clone, PartialEq)]
pub enum Thrown {
    /// Errors for the client.
    Errors(Vec<ResponseError>),
    /// Anything else.
    Exception(Box<Exception>),
    /// The request needs something this server does not do, named here. Nothing was changed for it : it is
    /// answered with a 501 which says what is missing.
    NotDone(&'static str),
}

/// The result of a step of a request.
pub type Outcome<T> = Result<T, Thrown>;

/// An error which is not a list of errors for the client.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Exception {
    /// What happened.
    pub message: String,
    /// Where, when known : the lines of a stack trace.
    pub stack: Option<String>,
    /// What else the error carries, the way a driver hands it over (`code`, `keyValue`, `errmsg`).
    pub fields: Document,
}

impl Exception {
    /// An exception with a message.
    #[must_use]
    pub fn new(message: impl Into<String>) -> Self {
        Self { message: message.into(), stack: None, fields: Document::new() }
    }

    /// The first line of the stack when none is known : the name of the error and its message
    /// (`MongoServerError` for an answer of MongoDB, which carries what the server answered).
    #[must_use]
    pub fn first_line(&self) -> String {
        let name = if self.fields.contains_key("errorResponse") { "MongoServerError" } else { "Error" };
        format!("{name}: {}", self.message)
    }

    /// What the server said (`errmsg`, a getter of the errors of the Node.js driver of MongoDB) : the field, or
    /// the one of the answer of the server the error carries (`errorResponse`).
    #[must_use]
    pub fn errmsg(&self) -> Option<&Bson> {
        self.fields
            .get("errmsg")
            .or_else(|| self.fields.get_document("errorResponse").ok().and_then(|response| response.get("errmsg")))
    }
}

impl Thrown {
    /// One error with a status code.
    #[must_use]
    pub fn error(code: i32, message: impl Into<String>) -> Self {
        Self::Errors(vec![doc! { "code": code, "message": message.into() }])
    }

    /// `400` : the request is not what the API takes.
    #[must_use]
    pub fn bad_request(message: impl Into<String>) -> Self {
        Self::error(status::BAD_REQUEST, message)
    }

    /// `401` : the caller is not known.
    #[must_use]
    pub fn unauthorized(message: impl Into<String>) -> Self {
        Self::error(status::UNAUTHORIZED, message)
    }

    /// `403` : the caller may not do this.
    #[must_use]
    pub fn forbidden(message: impl Into<String>) -> Self {
        Self::error(status::FORBIDDEN, message)
    }

    /// `404` : there is no such API.
    #[must_use]
    pub fn not_found(message: impl Into<String>) -> Self {
        Self::error(status::NOT_FOUND, message)
    }

    /// An exception with a message.
    #[must_use]
    pub fn exception(message: impl Into<String>) -> Self {
        Self::Exception(Box::new(Exception::new(message)))
    }

    /// The messages of a failed validation, as errors of a bad request (`repairAjvErrors`).
    #[must_use]
    pub fn validation(messages: Vec<String>) -> Self {
        Self::Errors(
            messages.into_iter().map(|message| doc! { "message": message, "code": status::BAD_REQUEST }).collect(),
        )
    }
}

impl From<Vec<ResponseError>> for Thrown {
    fn from(errors: Vec<ResponseError>) -> Self {
        Self::Errors(errors)
    }
}

impl From<Exception> for Thrown {
    fn from(exception: Exception) -> Self {
        Self::Exception(Box::new(exception))
    }
}

impl From<am_meta::Error> for Thrown {
    fn from(error: am_meta::Error) -> Self {
        Self::exception(error.to_string())
    }
}

/// The status an answer with these errors gets (`getStatusCodeFromErrorsArray`) : the code of the first error when
/// it is one an answer can carry, 500 otherwise. A 405 of the first error is written as 404, in the error too.
pub fn status_of(errors: &mut [ResponseError]) -> i32 {
    let Some(first) = errors.first_mut() else { return status::INTERNAL_SERVER_ERROR };
    let code = match first.get("code") {
        Some(Bson::Int32(code)) => *code,
        Some(Bson::Int64(code)) => i32::try_from(*code).unwrap_or(0),
        #[expect(clippy::cast_possible_truncation, reason = "status codes are small whole numbers")]
        Some(Bson::Double(code)) if code.fract() == 0.0 => *code as i32,
        _ => return status::INTERNAL_SERVER_ERROR,
    };
    if code == 405 {
        first.insert("code", status::NOT_FOUND);
        return status::NOT_FOUND;
    }
    if status::is_valid(code) { code } else { status::INTERNAL_SERVER_ERROR }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_error_decides_the_status() {
        let mut errors = vec![doc! { "code": 400, "message": "a" }, doc! { "code": 401, "message": "b" }];
        assert_eq!(status_of(&mut errors), 400);
        assert_eq!(status_of(&mut []), 500);
        assert_eq!(status_of(&mut [doc! { "message": "no code" }]), 500);
        assert_eq!(status_of(&mut [doc! { "code": 418, "message": "not one of ours" }]), 500);
        assert_eq!(status_of(&mut [doc! { "code": "400", "message": "a text is not a code" }]), 500);
        // A status which is no answer of the server is a 500, whatever the error says next to it.
        for code in [409, 413, 422, 429, 503] {
            assert_eq!(status_of(&mut [doc! { "code": code, "message": "thrown by code" }]), 500);
            assert_eq!(status_of(&mut [doc! { "code": code, "message": "x", "retryAfterSeconds": 3 }]), 500);
        }
    }

    #[test]
    fn method_not_allowed_is_not_found() {
        let mut errors = vec![doc! { "code": 405, "message": "x" }];
        assert_eq!(status_of(&mut errors), 404);
        assert_eq!(errors[0].get("code"), Some(&Bson::Int32(404)));
    }

    #[test]
    fn errors_are_written_code_first_and_validation_messages_message_first() {
        let Thrown::Errors(errors) = Thrown::bad_request("x") else { panic!("errors") };
        assert_eq!(errors[0].keys().collect::<Vec<_>>(), ["code", "message"]);
        let Thrown::Errors(errors) = Thrown::validation(vec!["a".to_owned()]) else { panic!("errors") };
        assert_eq!(errors[0].keys().collect::<Vec<_>>(), ["message", "code"]);
    }
}
