//! The APIs this process answers itself : which request is for which API, and what the API gets of it.

use std::net::SocketAddr;

use am_core::consts::{InstanceApi, InstanceApiKind, header};
use am_core::files::Sending;
use am_core::instance::stream::Streamed;
use am_core::request::ApiRequest;
use am_core::response::Answer;
use am_core::system::SystemApi;
use bson::{Bson, Document, doc};
use http::header::{CONTENT_LENGTH, CONTENT_TYPE, HeaderName, HeaderValue, TRANSFER_ENCODING};
use http::{HeaderMap, Method, Response, StatusCode};
use http_body::Frame;
use http_body_util::StreamBody;

use crate::body::Body;
use crate::envelope::JSON_CONTENT_TYPE;

/// A parameter of a path is at most this long. A longer one matches no route.
const MAX_PARAM_LENGTH: usize = 500;

/// The API of a table a request is for, with the parameters of its path.
#[derive(Debug, Clone, PartialEq)]
pub struct InstanceRoute {
    /// The API.
    pub api: InstanceApi,
    /// `apiPath`, `instanceName`, `database`, `collection`, and `id`, `primaryKey`, `field`, `order` where the
    /// path has them.
    pub params: Document,
}

/// The API of a table `method path` is for (`CrudGenApi.load`). `None` for any other path, and for a path with
/// a part which is not valid percent encoding.
#[must_use]
pub fn instance_route(method: &Method, path: &str) -> Option<InstanceRoute> {
    let (schema, rest) = match path.strip_prefix("/api/schema/") {
        Some(rest) => (true, rest),
        None => (false, path.strip_prefix("/api/gen/")?),
    };
    // One slash at the end is ignored.
    let rest = rest.strip_suffix('/').unwrap_or(rest);
    let segments: Vec<&str> = rest.split('/').collect();
    if segments.len() < 4 || segments.iter().take(4).any(|segment| segment.is_empty()) {
        return None;
    }
    let tail = &segments[4..];

    use InstanceApiKind as K;
    let (kind, named): (K, &[&str]) = if *method == Method::GET {
        match tail {
            [] => (K::GetAll, &[]),
            ["stream"] => (K::GetAllStream, &[]),
            ["get-by-id"] => (K::GetById, &[]),
            ["get-by-id", _] => (K::GetById, &["id"]),
            ["get-by-id", _, _] => (K::GetById, &["id", "primaryKey"]),
            ["distinct", _] => (K::Distinct, &["field"]),
            ["distinct", _, _] => (K::Distinct, &["field", "order"]),
            _ => return None,
        }
    } else if *method == Method::POST {
        match tail {
            ["save-single-or-multiple"] => (K::BulkInsert, &[]),
            ["master-save"] => (K::MasterSave, &[]),
            ["query"] => (K::Query, &[]),
            ["query-stream"] => (K::QueryStream, &[]),
            ["query", "delete"] => (K::QueryDelete, &[]),
            ["aggregate"] => (K::Aggregate, &[]),
            ["count"] => (K::Count, &[]),
            ["distinct", _] => (K::DistinctQuery, &["field"]),
            ["distinct", _, _] => (K::DistinctQuery, &["field", "order"]),
            _ => return None,
        }
    } else if *method == Method::PUT {
        match tail {
            ["array-operations"] => (K::ArrayOperations, &[]),
            ["update-many"] => (K::UpdateMany, &[]),
            ["update-by-id"] => (K::UpdateById, &[]),
            ["update-by-id", _] => (K::UpdateById, &["id"]),
            ["update-by-id", _, _] => (K::UpdateById, &["id", "primaryKey"]),
            ["replace-by-id"] => (K::ReplaceById, &[]),
            ["replace-by-id", _] => (K::ReplaceById, &["id"]),
            ["replace-by-id", _, _] => (K::ReplaceById, &["id", "primaryKey"]),
            _ => return None,
        }
    } else if *method == Method::DELETE {
        match tail {
            [] => (K::DeleteById, &[]),
            [_] => (K::DeleteById, &["id"]),
            [_, _] => (K::DeleteById, &["id", "primaryKey"]),
            _ => return None,
        }
    } else {
        return None;
    };

    let mut params = Document::new();
    let first = ["apiPath", "instanceName", "database", "collection"];
    let values = segments[..4].iter().chain(tail.iter().skip(tail.len() - named.len()));
    for (name, value) in first.iter().chain(named).zip(values) {
        if value.len() > MAX_PARAM_LENGTH {
            return None;
        }
        // An empty part after the table (`get-by-id//`, `distinct//`) is a parameter the request does not give : the
        // API is found, and says in its own words what it misses (`Please provide id param value`).
        if value.is_empty() {
            continue;
        }
        params.insert(*name, decode_component(value)?);
    }
    Some(InstanceRoute { api: InstanceApi { kind, schema }, params })
}

/// The system API `method path` is for (`SystemApi.load`), with the account its path names. `None` for any
/// other path.
#[must_use]
pub fn system_route(method: &Method, path: &str) -> Option<(SystemApi, Document)> {
    if *method != Method::POST {
        return None;
    }
    let rest = path.strip_prefix("/api/system-api/")?;
    let rest = rest.strip_suffix('/').unwrap_or(rest);
    let (account, tail) = rest.split_once('/')?;
    if account.is_empty() || account.len() > MAX_PARAM_LENGTH || tail.contains('/') {
        return None;
    }
    let api = SystemApi::of_path(&format!("/{tail}"))?;
    let mut params = Document::new();
    params.insert("apiPath", decode_component(account)?);
    Some((api, params))
}

/// The account and the path of the custom API `method path` is for (`CustomApiC.load`, `splitApiPath`). `None`
/// for any other path, and for a method custom APIs do not answer.
#[must_use]
pub fn custom_route(method: &Method, path: &str) -> Option<Document> {
    if ![Method::GET, Method::POST, Method::PUT, Method::PATCH, Method::DELETE].contains(method) {
        return None;
    }
    // The router does not see a slash at the end of a path : the account and the API are read without it.
    let rest = path.strip_prefix("/api/custom-api/")?;
    let rest = decode_component(rest.strip_suffix('/').unwrap_or(rest))?;
    let (account, tail) = am_core::custom::split_path(&rest);
    if account.len() > MAX_PARAM_LENGTH {
        return None;
    }
    let mut params = Document::new();
    params.insert("apiPath", account);
    params.insert("tail", tail);
    Some(params)
}

/// `decodeURIComponent` : `None` when the text is not valid percent encoded UTF-8.
#[must_use]
pub fn decode_component(text: &str) -> Option<String> {
    if !text.contains('%') {
        return Some(text.to_owned());
    }
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'%' {
            let high = char::from(*bytes.get(at + 1)?).to_digit(16)?;
            let low = char::from(*bytes.get(at + 2)?).to_digit(16)?;
            out.push(u8::try_from(high << 4 | low).ok()?);
            at += 3;
        } else {
            out.push(bytes[at]);
            at += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// A query string as the object the APIs get (`fast-querystring`) : every name with its value, a name written
/// more than once with the list of its values. `+` is a space; what can not be decoded stays as it is.
#[must_use]
pub fn parse_query(query: &str) -> Document {
    let mut result = Document::new();
    for pair in query.split('&') {
        let (key, value) = match pair.split_once('=') {
            Some((key, value)) => (key, Some(value)),
            None => (pair, None),
        };
        if key.is_empty() && value.is_none() {
            continue;
        }
        let decode = |text: &str| {
            let spaced = text.replace('+', " ");
            decode_component(&spaced).unwrap_or(spaced)
        };
        let key = decode(key);
        let value = Bson::String(value.map(decode).unwrap_or_default());
        match result.get_mut(&key) {
            None => {
                result.insert(key, value);
            }
            Some(Bson::Array(values)) => values.push(value),
            Some(existing) => {
                let first = std::mem::replace(existing, Bson::Null);
                *existing = Bson::Array(vec![first, value]);
            }
        }
    }
    result
}

/// The headers as the object the APIs get : names in lower case, a header sent more than once with its values
/// joined by `, `.
#[must_use]
pub fn headers_of(headers: &HeaderMap) -> Document {
    let mut out = Document::new();
    for name in headers.keys() {
        let mut sent = headers.get_all(name).iter().map(|value| String::from_utf8_lossy(value.as_bytes()).into_owned());
        let first = sent.next().unwrap_or_default();
        // Nearly every header is sent once : there is nothing to join.
        let Some(second) = sent.next() else {
            out.insert(name.as_str(), first);
            continue;
        };
        let values: Vec<String> = [first, second].into_iter().chain(sent).collect();
        // Node keeps the first of the headers which can only be sent once, and joins cookies with `; `.
        let joined = match name.as_str() {
            "cookie" => values.join("; "),
            "host"
            | "content-type"
            | "content-length"
            | "user-agent"
            | "authorization"
            | "referer"
            | "from"
            | "if-modified-since"
            | "if-unmodified-since"
            | "max-forwards"
            | "age"
            | "etag"
            | "expires"
            | "last-modified"
            | "location"
            | "retry-after"
            | "server"
            | "proxy-authorization" => values.into_iter().next().unwrap_or_default(),
            _ => values.join(", "),
        };
        out.insert(name.as_str(), joined);
    }
    out
}

/// What an API gets of a request which has no body it reads.
#[must_use]
pub fn api_request(
    method: &Method,
    path_and_query: &str,
    headers: &HeaderMap,
    params: Document,
    remote: SocketAddr,
    now_millis: i64,
) -> ApiRequest {
    let query = path_and_query.split_once('?').map_or("", |(_, query)| query);
    let headers = headers_of(headers);
    let request_id = headers
        .get_str(header::REQUEST_ID)
        .ok()
        .filter(|id| !id.is_empty())
        .map_or_else(|| uuid::Uuid::new_v4().to_string(), str::to_owned);
    ApiRequest {
        method: method.as_str().to_owned(),
        url: path_and_query.to_owned(),
        headers,
        params,
        query: Bson::Document(parse_query(query)),
        body: Bson::Undefined,
        internals: am_core::request::Internals::default(),
        request_id,
        request_time: now_millis,
        remote_ip: remote.ip().to_string(),
        there: None,
        files: None,
        secure: false,
    }
}

/// The body of a request, read the way fastify and the plugins of the Node.js backend read it.
#[derive(Debug, Clone, PartialEq)]
pub enum ReadBody {
    /// What the APIs get : JSON for `application/json` (`{}` for a `POST` or `PUT` which sends nothing), a text for
    /// `text/plain`, the fields of a form for `application/x-www-form-urlencoded`, nothing without a body.
    Body(Bson),
    /// A form of several parts : only the custom APIs read it (their files), the others get nothing.
    Multipart,
    /// A body fastify refuses, with the status and the envelope of its answer.
    Refused(u16, Document),
}

/// Reads the body of a request (`addContentTypeParser` of the Node.js backend, `@fastify/formbody`, the parser of
/// `multipart/*`).
#[must_use]
pub fn read_body(method: &Method, headers: &HeaderMap, bytes: &[u8]) -> ReadBody {
    let content_type = headers.get(CONTENT_TYPE).and_then(|value| value.to_str().ok());
    let Some(content_type) = content_type else {
        // A body which names no kind is no body fastify reads.
        return if bytes.is_empty() { ReadBody::Body(Bson::Undefined) } else { unsupported() };
    };
    let kind = content_type.split(';').next().unwrap_or_default().trim().to_ascii_lowercase();
    match kind.as_str() {
        "application/json" => {
            if bytes.is_empty() {
                // An empty body is no body, as fastify 4 read it (`DELETE` and `OPTIONS` with the header).
                return ReadBody::Body(if *method == Method::POST || *method == Method::PUT {
                    Bson::Document(Document::new())
                } else {
                    Bson::Undefined
                });
            }
            let options = am_value::json::ParseOptions { forbid_prototype_keys: true };
            match std::str::from_utf8(bytes).ok().and_then(|text| am_value::json::parse_with(text, options).ok()) {
                Some(body) => ReadBody::Body(body),
                None => fastify_error(
                    doc! { "code": "FST_ERR_CTP_INVALID_JSON_BODY", "name": "FastifyError", "statusCode": 400, "message": "Body is not valid JSON but content-type is set to 'application/json'" },
                ),
            }
        }
        "text/plain" => ReadBody::Body(Bson::String(String::from_utf8_lossy(bytes).into_owned())),
        "application/x-www-form-urlencoded" => {
            ReadBody::Body(Bson::Document(parse_query(&String::from_utf8_lossy(bytes))))
        }
        kind if kind.starts_with("multipart/") => ReadBody::Multipart,
        _ => unsupported(),
    }
}

/// `FST_ERR_CTP_INVALID_MEDIA_TYPE`.
fn unsupported() -> ReadBody {
    fastify_error(doc! {
        "code": "FST_ERR_CTP_INVALID_MEDIA_TYPE", "name": "FastifyError", "statusCode": 415, "message": "Unsupported Media Type",
        "stack": "FastifyError: Unsupported Media Type",
    })
}

/// An error of fastify, as the error handler of the Node.js backend answers it (`getErrorObject`) : 500, the code of
/// the error being no number.
fn fastify_error(error: Document) -> ReadBody {
    ReadBody::Refused(
        500,
        doc! { "success": false, "statusCode": 500, "data": null, "errors": [error], "stackTraceErrors": [] },
    )
}

/// Whether the body of a request is a form of several parts, by what it says of itself (`multipart/*`) : such a
/// body is read while it arrives, never kept whole.
#[must_use]
pub fn is_form_of_parts(headers: &HeaderMap) -> bool {
    headers.get(CONTENT_TYPE).and_then(|value| value.to_str().ok()).is_some_and(|kind| {
        kind.split(';').next().unwrap_or_default().trim().to_ascii_lowercase().starts_with("multipart/")
    })
}

/// What a request whose body is longer than the limit is answered (`FST_ERR_CTP_BODY_TOO_LARGE`) : the status and the
/// envelope. fastify refuses such a body before it reads it, and so does this server : a body is kept in memory
/// while it is read, and one without a limit takes all the memory there is.
#[must_use]
pub fn body_too_large() -> (u16, Document) {
    let error = doc! {
        "code": "FST_ERR_CTP_BODY_TOO_LARGE", "name": "FastifyError", "statusCode": 413, "message": "Request body is too large",
        "stack": "FastifyError: Request body is too large",
    };
    match fastify_error(error) {
        ReadBody::Refused(status, envelope) => (status, envelope),
        ReadBody::Body(_) | ReadBody::Multipart => (500, Document::new()),
    }
}

/// The HTTP answer for an answer of an API.
#[must_use]
pub fn response_of(answer: Answer) -> Response<Body> {
    // An answer which says there is no content has none, and names no kind of content (as fastify sends it); so
    // does an answer whose kind of content is named empty (a route which answered nothing at all).
    let without_content = answer.status == 204 || (100..200).contains(&answer.status);
    let without_kind =
        answer.headers.iter().any(|(name, value)| name.eq_ignore_ascii_case("content-type") && value.is_empty());
    let body = if without_content { Vec::new() } else { answer.body };
    let mut response = response_with(answer.status, answer.headers, Body::full(body));
    if without_content || without_kind {
        response.headers_mut().remove(CONTENT_TYPE);
    }
    // What the code of the account set goes out with the answer. A header the answer has itself stays as it
    // is, and the length of the body is never the one the code says.
    for (name, value) in answer.more {
        if let (Ok(name), Ok(value)) = (HeaderName::from_bytes(name.as_bytes()), HeaderValue::from_str(&value))
            && name != CONTENT_LENGTH
            && name != TRANSFER_ENCODING
            && !response.headers().contains_key(&name)
        {
            response.headers_mut().insert(name, value);
        }
    }
    response
}

/// The HTTP answer for an answer of an API which is sent while it is made.
#[must_use]
pub fn streamed_response_of(streamed: Streamed) -> Response<Body> {
    response_with(streamed.status, streamed.headers, Body::pieces(streamed.first, streamed.rest))
}

/// The HTTP answer for a file which is the answer of an API : its bytes, sent while they are read. Nothing
/// says how many there are, as the Node.js backend sends a file.
#[must_use]
pub fn file_response_of(sending: Sending) -> Response<Body> {
    use futures_util::TryStreamExt as _;

    let mut response = Response::new(Body::Empty);
    for (name, value) in sending.headers() {
        if let Ok(value) = HeaderValue::from_bytes(&value) {
            response.headers_mut().insert(HeaderName::from_static(name), value);
        }
    }
    *response.body_mut() = Body::stream(StreamBody::new(sending.into_pieces().map_ok(Frame::data)));
    response
}

/// An answer with the status and the headers of an API : JSON, unless the headers say otherwise.
fn response_with(status: u16, named: Vec<(&'static str, String)>, body: Body) -> Response<Body> {
    let mut response = Response::new(body);
    *response.status_mut() = StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    let headers = response.headers_mut();
    headers.insert(CONTENT_TYPE, JSON_CONTENT_TYPE);
    for (name, value) in named {
        if let (Ok(name), Ok(value)) = (HeaderName::from_bytes(name.as_bytes()), HeaderValue::from_str(&value)) {
            headers.insert(name, value);
        }
    }
    response
}

#[cfg(test)]
mod tests {
    use bson::{bson, doc};

    use super::*;

    fn route(method: &Method, path: &str) -> Option<(InstanceApiKind, bool, Document)> {
        instance_route(method, path).map(|route| (route.api.kind, route.api.schema, route.params))
    }

    #[test]
    fn paths_name_their_api() {
        use InstanceApiKind as K;
        let base =
            doc! { "apiPath": "test", "instanceName": "mongodb", "database": "inventory", "collection": "customers" };
        assert_eq!(
            route(&Method::GET, "/api/schema/test/mongodb/inventory/customers"),
            Some((K::GetAll, true, base.clone()))
        );
        assert_eq!(
            route(&Method::GET, "/api/gen/test/mongodb/inventory/customers/"),
            Some((K::GetAll, false, base.clone()))
        );
        assert_eq!(
            route(&Method::GET, "/api/gen/test/mongodb/inventory/customers/stream"),
            Some((K::GetAllStream, false, base.clone()))
        );
        assert_eq!(
            route(&Method::GET, "/api/gen/test/mongodb/inventory/customers/get-by-id"),
            Some((K::GetById, false, base.clone()))
        );

        let mut with_id = base.clone();
        with_id.insert("id", "a b");
        assert_eq!(
            route(&Method::GET, "/api/gen/test/mongodb/inventory/customers/get-by-id/a%20b"),
            Some((K::GetById, false, with_id.clone()))
        );
        with_id.insert("primaryKey", "customer_id");
        assert_eq!(
            route(&Method::GET, "/api/gen/test/mongodb/inventory/customers/get-by-id/a%20b/customer_id"),
            Some((K::GetById, false, with_id.clone()))
        );
        assert_eq!(
            route(&Method::DELETE, "/api/gen/test/mongodb/inventory/customers/a%20b/customer_id"),
            Some((K::DeleteById, false, with_id))
        );
        assert_eq!(
            route(&Method::DELETE, "/api/gen/test/mongodb/inventory/customers"),
            Some((K::DeleteById, false, base.clone()))
        );
        assert_eq!(
            route(&Method::POST, "/api/gen/test/mongodb/inventory/customers/query"),
            Some((K::Query, false, base.clone()))
        );
        assert_eq!(
            route(&Method::POST, "/api/gen/test/mongodb/inventory/customers/query/delete"),
            Some((K::QueryDelete, false, base.clone()))
        );
        assert_eq!(
            route(&Method::PUT, "/api/gen/test/mongodb/inventory/customers/update-many"),
            Some((K::UpdateMany, false, base.clone()))
        );

        let mut distinct = base;
        distinct.insert("field", "city");
        distinct.insert("order", "asc");
        assert_eq!(
            route(&Method::POST, "/api/gen/test/mongodb/inventory/customers/distinct/city/asc"),
            Some((K::DistinctQuery, false, distinct))
        );
    }

    #[test]
    fn other_paths_name_none() {
        assert_eq!(route(&Method::GET, "/api/gen/test/mongodb/inventory"), None);
        assert_eq!(route(&Method::GET, "/api/gen/test//inventory/customers"), None);
        assert_eq!(route(&Method::GET, "/api/gen/test/mongodb/inventory/customers/nope"), None);
        assert_eq!(route(&Method::GET, "/api/gen/test/mongodb/inventory/customers/get-by-id/1/2/3"), None);
        assert_eq!(route(&Method::POST, "/api/gen/test/mongodb/inventory/customers"), None);
        assert_eq!(route(&Method::PATCH, "/api/gen/test/mongodb/inventory/customers"), None);
        assert_eq!(route(&Method::GET, "/api/sites/users"), None);
        assert_eq!(route(&Method::GET, "/api/gen/test/mongodb/inventory/customers/get-by-id/%zz"), None);
        let long = "a".repeat(501);
        assert_eq!(route(&Method::GET, &format!("/api/gen/test/mongodb/inventory/customers/get-by-id/{long}")), None);
    }

    #[test]
    fn an_empty_part_after_the_table_is_a_parameter_which_is_not_given() {
        use InstanceApiKind as K;
        let base =
            doc! { "apiPath": "test", "instanceName": "mongodb", "database": "inventory", "collection": "customers" };
        // The API is found without the parameter : it answers what it misses, not `API not found.`.
        for (method, path, kind) in [
            (Method::GET, "/api/schema/test/mongodb/inventory/customers/get-by-id//", K::GetById),
            (Method::GET, "/api/schema/test/mongodb/inventory/customers/distinct//", K::Distinct),
            (Method::POST, "/api/schema/test/mongodb/inventory/customers/distinct//", K::DistinctQuery),
            (Method::PUT, "/api/schema/test/mongodb/inventory/customers/update-by-id//", K::UpdateById),
            (Method::PUT, "/api/schema/test/mongodb/inventory/customers/replace-by-id//", K::ReplaceById),
            (Method::DELETE, "/api/schema/test/mongodb/inventory/customers//", K::DeleteById),
        ] {
            assert_eq!(route(&method, path), Some((kind, true, base.clone())), "{method} {path}");
        }
        // The part after an empty one is still its own parameter.
        let mut keyed = base;
        keyed.insert("primaryKey", "customer_id");
        assert_eq!(
            route(&Method::GET, "/api/gen/test/mongodb/inventory/customers/get-by-id//customer_id"),
            Some((K::GetById, false, keyed))
        );
        // One slash at the end is no part : `distinct/` names no API, as before.
        assert_eq!(route(&Method::GET, "/api/gen/test/mongodb/inventory/customers/distinct/"), None);
    }

    #[test]
    fn query_strings_are_read_like_fastify_reads_them() {
        assert_eq!(
            parse_query("select=a,b&find=%7B%22a%22%3A1%7D&name=x+y&flag&a=1&a=2&a=3&empty=&x%zz=1"),
            doc! {
                "select": "a,b", "find": "{\"a\":1}", "name": "x y", "flag": "", "a": ["1", "2", "3"], "empty": "",
                "x%zz": "1",
            }
        );
        assert_eq!(parse_query(""), doc! {});
        assert_eq!(parse_query("&&a=b=c&"), doc! { "a": "b=c" });
        assert_eq!(parse_query("=v"), doc! { "": "v" });
    }

    #[test]
    fn bodies_are_read_like_fastify_reads_them() {
        let with = |kind: &'static str| {
            let mut headers = HeaderMap::new();
            headers.insert(CONTENT_TYPE, HeaderValue::from_static(kind));
            headers
        };
        let json = with("application/json; charset=utf-8");
        let body = |headers: &HeaderMap, method: &Method, bytes: &[u8]| match read_body(method, headers, bytes) {
            ReadBody::Body(body) => Some(body),
            _ => None,
        };
        assert_eq!(body(&json, &Method::POST, br#"{"find":{"a":1}}"#), Some(bson!({ "find": { "a": 1 } })));
        assert_eq!(body(&json, &Method::POST, b"[1,2]"), Some(bson!([1, 2])));
        assert_eq!(body(&json, &Method::POST, b""), Some(bson!({})));
        assert_eq!(body(&json, &Method::DELETE, b""), Some(Bson::Undefined));
        assert_eq!(body(&HeaderMap::new(), &Method::POST, b""), Some(Bson::Undefined));
        assert_eq!(body(&with("text/plain"), &Method::POST, b"a text"), Some(Bson::String("a text".to_owned())));
        assert_eq!(
            body(&with("application/x-www-form-urlencoded"), &Method::POST, b"a=1&b=2"),
            Some(bson!({ "a": "1", "b": "2" }))
        );
        assert_eq!(body(&with("application/x-www-form-urlencoded"), &Method::POST, b""), Some(bson!({})));
        assert_eq!(read_body(&Method::POST, &with("multipart/form-data; boundary=x"), b"--x--"), ReadBody::Multipart);
        // Refused as fastify refuses them : not JSON, a key which could reach the prototype, another kind of body.
        let refused = |headers: &HeaderMap, bytes: &[u8]| match read_body(&Method::POST, headers, bytes) {
            ReadBody::Refused(status, envelope) => Some((
                status,
                envelope
                    .get_array("errors")
                    .ok()
                    .and_then(|errors| errors[0].as_document())
                    .and_then(|error| error.get_str("code").ok())
                    .unwrap_or_default()
                    .to_owned(),
            )),
            _ => None,
        };
        assert_eq!(refused(&json, b"{find:"), Some((500, "FST_ERR_CTP_INVALID_JSON_BODY".to_owned())));
        assert_eq!(
            refused(&json, br#"{"__proto__":{"a":1}}"#),
            Some((500, "FST_ERR_CTP_INVALID_JSON_BODY".to_owned()))
        );
        assert_eq!(refused(&HeaderMap::new(), b"a=1"), Some((500, "FST_ERR_CTP_INVALID_MEDIA_TYPE".to_owned())));
        assert_eq!(refused(&with("application/xml"), b""), Some((500, "FST_ERR_CTP_INVALID_MEDIA_TYPE".to_owned())));
    }

    #[test]
    fn a_header_sent_more_than_once_is_joined_the_way_node_does_it() {
        let mut headers = HeaderMap::new();
        for (name, value) in [
            ("host", "one"),
            ("cookie", "a=1"),
            ("x-once", ""),
            ("host", "two"),
            ("cookie", "b=2"),
            ("cookie", "c=3"),
            ("x-list", "1"),
            ("x-list", "2"),
            ("x-list", "3"),
        ] {
            headers.append(name, HeaderValue::from_static(value));
        }
        headers.insert("x-bytes", HeaderValue::from_bytes(b"a\xffb").expect("a value"));
        let expected = doc! { "host": "one", "cookie": "a=1; b=2; c=3", "x-once": "", "x-list": "1, 2, 3", "x-bytes": "a\u{fffd}b" };
        assert_eq!(headers_of(&headers), expected);
    }

    #[test]
    fn a_request_is_handed_over_complete() {
        let mut headers = HeaderMap::new();
        headers.insert("x-am-request-id", HeaderValue::from_static("r1"));
        headers.append("accept", HeaderValue::from_static("a"));
        headers.append("accept", HeaderValue::from_static("b"));
        let remote = SocketAddr::from(([127, 0, 0, 1], 5000));
        let request =
            api_request(&Method::GET, "/api/gen/t/i/d/c?limit=5", &headers, doc! { "apiPath": "t" }, remote, 42);
        assert_eq!(request.method, "GET");
        assert_eq!(request.url, "/api/gen/t/i/d/c?limit=5");
        assert_eq!(request.request_id, "r1");
        assert_eq!(request.headers.get_str("accept").ok(), Some("a, b"));
        assert_eq!(request.query, bson!({ "limit": "5" }));
        assert_eq!(request.remote_ip, "127.0.0.1");
        assert_eq!(request.request_time, 42);

        let request = api_request(&Method::GET, "/api/gen/t/i/d/c", &HeaderMap::new(), doc! {}, remote, 42);
        assert_eq!(request.request_id.len(), 36);
        assert_eq!(request.query, bson!({}));
    }

    #[test]
    fn the_headers_the_code_gave_go_out_beside_the_ones_of_the_answer() {
        // Bytes as a proxy of files answers with them : `g.res.contentType`, `g.res.headers` and the bytes.
        let picture = b"\x89PNG\r\n\x1a\n\x00\xff".to_vec();
        let answer = Answer {
            status: 200,
            headers: vec![
                ("x-am-data-source", "api".to_owned()),
                ("content-type", "application/octet-stream".to_owned()),
            ],
            more: vec![
                ("content-type".to_owned(), "image/png".to_owned()),
                ("content-disposition".to_owned(), "inline; filename*=UTF-8''a%20b.png".to_owned()),
                ("cache-control".to_owned(), "public, max-age=31536000, immutable".to_owned()),
                ("content-length".to_owned(), "1".to_owned()),
            ],
            body: picture.clone(),
            kept_as: None,
        };
        let response = response_of(answer);
        let header = |name: &str| response.headers().get(name).and_then(|value| value.to_str().ok());
        assert_eq!(response.status(), StatusCode::OK);
        // The kind of content of the answer stays the one the code named as `g.res.contentType`.
        assert_eq!(header("content-type"), Some("application/octet-stream"));
        assert_eq!(header("x-am-data-source"), Some("api"));
        assert_eq!(header("content-disposition"), Some("inline; filename*=UTF-8''a%20b.png"));
        assert_eq!(header("cache-control"), Some("public, max-age=31536000, immutable"));
        // The length of the body is never the one the code says.
        assert_eq!(header("content-length"), None);
        assert!(matches!(response.body(), Body::Full(Some(bytes)) if bytes.as_ref() == picture.as_slice()));
    }

    #[test]
    fn a_custom_api_takes_the_five_methods_of_rest_and_no_other() {
        for method in [Method::GET, Method::POST, Method::PUT, Method::PATCH, Method::DELETE] {
            let params = custom_route(&method, "/api/custom-api/shop/users/5").expect("taken");
            assert_eq!(
                (params.get_str("apiPath").ok(), params.get_str("tail").ok()),
                (Some("shop"), Some("/users/5")),
                "{method}"
            );
        }
        for method in [Method::HEAD, Method::OPTIONS, Method::TRACE, Method::CONNECT] {
            assert_eq!(custom_route(&method, "/api/custom-api/shop/users/5"), None, "{method}");
        }
        assert_eq!(custom_route(&Method::PATCH, "/api/other/shop/users"), None);
    }
}
