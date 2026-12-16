//! The envelope every JSON answer of API Maker is wrapped in.
//!
//! ```json
//! { "success": false, "statusCode": 404, "data": null, "errors": [{ "message": "API not found.", "code": 404 }], "stackTraceErrors": [] }
//! ```
//!
//! Clients read the fields by name, and tests and stored responses compare whole bodies, so the fields are always
//! written in this order.

use http::header::{CONTENT_TYPE, HeaderValue};
use http::{Response, StatusCode};
use serde::Serialize;
use serde_json::Value;

use crate::body::Body;

/// `content-type` of every JSON answer.
pub const JSON_CONTENT_TYPE: HeaderValue = HeaderValue::from_static("application/json; charset=utf-8");

/// One error of an answer.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ResponseError {
    /// What went wrong, for the caller.
    pub message: String,
    /// The HTTP status this error stands for. The first error of an answer decides the status of the answer.
    pub code: u16,
}

impl ResponseError {
    /// An error with the given status.
    #[must_use]
    pub fn new(code: StatusCode, message: impl Into<String>) -> Self {
        Self { message: message.into(), code: code.as_u16() }
    }
}

/// The envelope of an answer which failed.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ErrorEnvelope<'a> {
    success: bool,
    status_code: u16,
    data: Value,
    errors: &'a [ResponseError],
    stack_trace_errors: [Value; 0],
}

/// The answer for a request which failed : the status of the first error, and the errors in the envelope.
#[must_use]
pub fn error_response(errors: &[ResponseError]) -> Response<Body> {
    let status_code = errors.first().map_or(StatusCode::INTERNAL_SERVER_ERROR.as_u16(), |error| error.code);
    let status = StatusCode::from_u16(status_code).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    let envelope = ErrorEnvelope { success: false, status_code, data: Value::Null, errors, stack_trace_errors: [] };
    json_response(status, &envelope)
}

/// A JSON answer with the given status.
pub fn json_response<T: Serialize>(status: StatusCode, value: &T) -> Response<Body> {
    match serde_json::to_vec(value) {
        Ok(bytes) => json_bytes_response(status, bytes),
        Err(error) => {
            tracing::error!(%error, "a response could not be written as JSON");
            json_bytes_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                br#"{"success":false,"statusCode":500,"data":null,"errors":[{"message":"Unable to write the response.","code":500}],"stackTraceErrors":[]}"#.to_vec(),
            )
        }
    }
}

/// An answer whose body is JSON already.
pub fn json_bytes_response(status: StatusCode, json: impl Into<Body>) -> Response<Body> {
    let mut response = Response::new(json.into());
    *response.status_mut() = status;
    response.headers_mut().insert(CONTENT_TYPE, JSON_CONTENT_TYPE);
    response
}

#[cfg(test)]
mod tests {
    use http_body_util::BodyExt as _;

    use super::*;

    async fn text(response: Response<Body>) -> String {
        let bytes = response.into_body().collect().await.expect("body reads").to_bytes();
        String::from_utf8(bytes.to_vec()).expect("utf-8")
    }

    #[tokio::test]
    async fn an_error_answer_is_written_field_by_field_in_order() {
        let response = error_response(&[ResponseError::new(StatusCode::NOT_FOUND, "API not found.")]);
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
        assert_eq!(response.headers()[CONTENT_TYPE], "application/json; charset=utf-8");
        assert_eq!(
            text(response).await,
            r#"{"success":false,"statusCode":404,"data":null,"errors":[{"message":"API not found.","code":404}],"stackTraceErrors":[]}"#
        );
    }

    #[tokio::test]
    async fn the_first_error_decides_the_status() {
        let response = error_response(&[
            ResponseError::new(StatusCode::BAD_REQUEST, "first"),
            ResponseError::new(StatusCode::UNAUTHORIZED, "second"),
        ]);
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert!(text(response).await.starts_with(r#"{"success":false,"statusCode":400,"#));
    }

    #[tokio::test]
    async fn no_error_at_all_is_an_internal_error() {
        let response = error_response(&[]);
        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(
            text(response).await,
            r#"{"success":false,"statusCode":500,"data":null,"errors":[],"stackTraceErrors":[]}"#
        );
    }

    #[tokio::test]
    async fn json_answers() {
        let response = json_response(StatusCode::OK, &serde_json::json!({ "ping": "pong" }));
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(text(response).await, r#"{"ping":"pong"}"#);
    }
}
