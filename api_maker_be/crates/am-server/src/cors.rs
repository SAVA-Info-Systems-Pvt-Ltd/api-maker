//! Cross-origin access.
//!
//! API Maker's APIs are called from browsers on any origin : every answer allows every origin and exposes every
//! header, and every `OPTIONS` request is answered as a preflight, allowing the headers it asks for.

use http::header::{
    ACCESS_CONTROL_ALLOW_HEADERS, ACCESS_CONTROL_ALLOW_METHODS, ACCESS_CONTROL_ALLOW_ORIGIN,
    ACCESS_CONTROL_EXPOSE_HEADERS, ACCESS_CONTROL_REQUEST_HEADERS, CONTENT_LENGTH, HeaderMap, HeaderValue, VARY,
};
use http::{Response, StatusCode};

use crate::body::Body;

const ANY: HeaderValue = HeaderValue::from_static("*");
const ALLOWED_METHODS: HeaderValue = HeaderValue::from_static("GET, HEAD, POST, PUT, PATCH, DELETE, OPTIONS");
const VARY_ON_REQUEST_HEADERS: HeaderValue = HeaderValue::from_static("Access-Control-Request-Headers");
const ZERO: HeaderValue = HeaderValue::from_static("0");

/// Adds the headers every answer carries.
pub fn apply(headers: &mut HeaderMap) {
    headers.insert(ACCESS_CONTROL_ALLOW_ORIGIN, ANY);
    headers.insert(ACCESS_CONTROL_EXPOSE_HEADERS, ANY);
}

/// Adds the ones an answer does not have : an Edge Function says itself which origins it takes (one alone, when a browser is to
/// send its cookies), as on Supabase.
pub fn complete(headers: &mut HeaderMap) {
    for (name, value) in [(ACCESS_CONTROL_ALLOW_ORIGIN, ANY), (ACCESS_CONTROL_EXPOSE_HEADERS, ANY)] {
        if !headers.contains_key(&name) {
            headers.insert(name, value);
        }
    }
}

/// The answer to an `OPTIONS` request.
#[must_use]
pub fn preflight(request_headers: &HeaderMap) -> Response<Body> {
    let mut response = Response::new(Body::Empty);
    *response.status_mut() = StatusCode::NO_CONTENT;

    let headers = response.headers_mut();
    apply(headers);
    headers.insert(ACCESS_CONTROL_ALLOW_METHODS, ALLOWED_METHODS);
    headers.insert(VARY, VARY_ON_REQUEST_HEADERS);
    if let Some(requested) = request_headers.get(ACCESS_CONTROL_REQUEST_HEADERS) {
        headers.insert(ACCESS_CONTROL_ALLOW_HEADERS, requested.clone());
    }
    headers.insert(CONTENT_LENGTH, ZERO);
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_answer_allows_every_origin() {
        let mut headers = HeaderMap::new();
        apply(&mut headers);
        assert_eq!(headers[ACCESS_CONTROL_ALLOW_ORIGIN], "*");
        assert_eq!(headers[ACCESS_CONTROL_EXPOSE_HEADERS], "*");
        assert_eq!(headers.len(), 2);
    }

    #[test]
    fn a_function_keeps_the_origin_it_names() {
        let mut headers = HeaderMap::new();
        headers.insert(ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue::from_static("https://app.example.com"));
        complete(&mut headers);
        assert_eq!(headers[ACCESS_CONTROL_ALLOW_ORIGIN], "https://app.example.com");
        assert_eq!(headers[ACCESS_CONTROL_EXPOSE_HEADERS], "*");
    }

    #[test]
    fn a_preflight_allows_the_headers_it_asks_for() {
        let mut request_headers = HeaderMap::new();
        request_headers
            .insert(ACCESS_CONTROL_REQUEST_HEADERS, HeaderValue::from_static("content-type,x-am-authorization"));

        let response = preflight(&request_headers);
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
        let headers = response.headers();
        assert_eq!(headers[ACCESS_CONTROL_ALLOW_ORIGIN], "*");
        assert_eq!(headers[ACCESS_CONTROL_EXPOSE_HEADERS], "*");
        assert_eq!(headers[ACCESS_CONTROL_ALLOW_METHODS], "GET, HEAD, POST, PUT, PATCH, DELETE, OPTIONS");
        assert_eq!(headers[VARY], "Access-Control-Request-Headers");
        assert_eq!(headers[ACCESS_CONTROL_ALLOW_HEADERS], "content-type,x-am-authorization");
        assert_eq!(headers[CONTENT_LENGTH], "0");
    }

    #[test]
    fn a_bare_options_request_gets_no_allowed_headers() {
        let response = preflight(&HeaderMap::new());
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
        assert!(!response.headers().contains_key(ACCESS_CONTROL_ALLOW_HEADERS));
        assert_eq!(response.headers()[VARY], "Access-Control-Request-Headers");
    }
}
