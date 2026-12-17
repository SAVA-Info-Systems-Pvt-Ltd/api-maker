//! How a request and an answer cross the functions of C : bytes, with their lengths little-endian. Nothing is parsed
//! twice and no text format is in the way : a client writes a request with a few copies of memory, and reads an answer
//! the same way.
//!
//! **The head of a request** (its body is given apart, as it is) :
//!
//! ```text
//! u32 length, method   (GET, POST…)
//! u32 length, target   (the path and the query : /rest/v1/notes?select=*)
//! u32 count of headers, then for each : u32 length, name, u32 length, value
//! ```
//!
//! **An answer** (of a request, of a call of `g.sys`, of a socket which was opened) :
//!
//! ```text
//! u16 status
//! u16 flags            (STREAMED : the body comes in pieces, from the stream named after the headers)
//! u32 count of headers, then for each : u32 length, name, u32 length, value
//! u64 stream           (only when STREAMED)
//! the body             (the rest)
//! ```
//!
//! **A piece** of a stream or of a socket : `u8` kind ([`END`], [`DATA`], [`BINARY`], [`FAILED`]), then its bytes.

use bytes::Bytes;

/// The body of the answer comes in pieces, from the stream it names.
pub const STREAMED: u16 = 1;

/// No more pieces : the stream ended, the socket closed.
pub const END: u8 = 0;
/// Bytes of a body, a line of a call of `g.sys`, a message of text of a socket.
pub const DATA: u8 = 1;
/// A message of bytes of a socket.
pub const BINARY: u8 = 2;
/// The stream failed : the bytes say why. No piece comes after it.
pub const FAILED: u8 = 3;

/// A request of the app to the engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    /// `GET`, `POST`…
    pub method: String,
    /// The path and the query.
    pub target: String,
    /// The headers, as the app gave them.
    pub headers: Vec<(String, String)>,
    /// The body.
    pub body: Bytes,
}

impl Request {
    /// The path, without the query.
    #[must_use]
    pub fn path(&self) -> &str {
        self.target.split_once('?').map_or(self.target.as_str(), |(path, _)| path)
    }

    /// The query, without its `?` : empty when there is none.
    #[must_use]
    pub fn query(&self) -> &str {
        self.target.split_once('?').map_or("", |(_, query)| query)
    }
}

/// Reads bytes of the head of a request, one piece after the other.
struct Reader<'a> {
    bytes: &'a [u8],
}

impl<'a> Reader<'a> {
    fn u32(&mut self) -> Result<usize, String> {
        let (number, rest) = self.bytes.split_first_chunk::<4>().ok_or("the head of the request is cut short")?;
        self.bytes = rest;
        usize::try_from(u32::from_le_bytes(*number)).map_err(|_| "a length too long for this machine".to_owned())
    }

    fn text(&mut self) -> Result<&'a str, String> {
        let length = self.u32()?;
        if self.bytes.len() < length {
            return Err("the head of the request is cut short".to_owned());
        }
        let (text, rest) = self.bytes.split_at(length);
        self.bytes = rest;
        std::str::from_utf8(text).map_err(|_| "a text of the head of the request is not UTF-8".to_owned())
    }
}

/// The most headers a request may have : what no client sends, and what a mistake of a client would.
const MOST_HEADERS: usize = 1024;

/// Reads the head of a request, its body given apart.
///
/// # Errors
///
/// When the head is cut short, not UTF-8, or has bytes after its headers.
pub fn read_request(head: &[u8], body: Bytes) -> Result<Request, String> {
    let mut reader = Reader { bytes: head };
    let method = reader.text()?.to_owned();
    let target = reader.text()?.to_owned();
    let count = reader.u32()?;
    if count > MOST_HEADERS {
        return Err(format!("{count} headers : a request has {MOST_HEADERS} at the most"));
    }
    let mut headers = Vec::with_capacity(count);
    for _ in 0..count {
        let name = reader.text()?.to_ascii_lowercase();
        let value = reader.text()?.to_owned();
        headers.push((name, value));
    }
    if !reader.bytes.is_empty() {
        return Err("bytes after the headers of the request : the body is given apart".to_owned());
    }
    if method.is_empty() || !method.bytes().all(|byte| byte.is_ascii_alphabetic()) {
        return Err(format!("no method of HTTP : {method:?}"));
    }
    if !target.starts_with('/') {
        return Err(format!("the target of a request starts with / : {target:?}"));
    }
    Ok(Request { method, target, headers, body })
}

/// Writes the head of a request (what a client of Rust sends, and the tests).
#[must_use]
pub fn write_request(method: &str, target: &str, headers: &[(&str, &str)]) -> Vec<u8> {
    let mut head = Vec::with_capacity(16 + method.len() + target.len() + headers.len() * 48);
    put_text(&mut head, method);
    put_text(&mut head, target);
    put_u32(&mut head, headers.len());
    for (name, value) in headers {
        put_text(&mut head, name);
        put_text(&mut head, value);
    }
    head
}

fn put_u32(out: &mut Vec<u8>, number: usize) {
    out.extend_from_slice(&u32::try_from(number).unwrap_or(u32::MAX).to_le_bytes());
}

fn put_text(out: &mut Vec<u8>, text: &str) {
    put_u32(out, text.len());
    out.extend_from_slice(text.as_bytes());
}

/// Writes an answer : its status, its headers, the stream its body comes from when it comes in pieces, its body.
#[must_use]
pub fn answer(status: u16, headers: &[(String, String)], stream: Option<u64>, body: &[u8]) -> Vec<u8> {
    let named: usize = headers.iter().map(|(name, value)| 8 + name.len() + value.len()).sum();
    let mut out = Vec::with_capacity(16 + named + body.len());
    out.extend_from_slice(&status.to_le_bytes());
    out.extend_from_slice(&(if stream.is_some() { STREAMED } else { 0 }).to_le_bytes());
    put_u32(&mut out, headers.len());
    for (name, value) in headers {
        put_text(&mut out, name);
        put_text(&mut out, value);
    }
    if let Some(stream) = stream {
        out.extend_from_slice(&stream.to_le_bytes());
    }
    out.extend_from_slice(body);
    out
}

/// An answer of JSON the engine makes itself : a refusal, a failure.
#[must_use]
pub fn json_answer(status: u16, body: &[u8]) -> Vec<u8> {
    answer(status, &[("content-type".to_owned(), "application/json".to_owned())], None, body)
}

/// The answer of a request the engine could not answer : `{"message":…}`, as the endpoints say what went wrong.
#[must_use]
pub fn refused(status: u16, message: &str) -> Vec<u8> {
    let body = serde_json::json!({ "message": message }).to_string();
    json_answer(status, body.as_bytes())
}

/// The answer of a call of `g.sys` which could not be made : what a runner is answered.
#[must_use]
pub fn sys_refused(status: u16, message: &str) -> Vec<u8> {
    let body = serde_json::json!({ "ok": false, "errors": [{ "code": status, "message": message }] }).to_string();
    json_answer(status, body.as_bytes())
}

/// A piece of a stream : its kind and its bytes.
#[must_use]
pub fn piece(kind: u8, bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(1 + bytes.len());
    out.push(kind);
    out.extend_from_slice(bytes);
    out
}

/// An answer, read back : what the clients of Rust and the tests read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    /// The status.
    pub status: u16,
    /// The headers.
    pub headers: Vec<(String, String)>,
    /// The stream its body comes from, when it comes in pieces.
    pub stream: Option<u64>,
    /// The body (empty when it comes in pieces).
    pub body: Vec<u8>,
}

impl Answer {
    /// The value of a header : the first of that name, case aside.
    #[must_use]
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(named, _)| named.eq_ignore_ascii_case(name)).map(|(_, value)| value.as_str())
    }
}

/// Reads an answer.
///
/// # Errors
///
/// When it is cut short.
pub fn read_answer(bytes: &[u8]) -> Result<Answer, String> {
    let (status, rest) = bytes.split_first_chunk::<2>().ok_or("the answer is cut short")?;
    let (flags, rest) = rest.split_first_chunk::<2>().ok_or("the answer is cut short")?;
    let mut reader = Reader { bytes: rest };
    let count = reader.u32()?;
    let mut headers = Vec::with_capacity(count.min(MOST_HEADERS));
    for _ in 0..count {
        let name = reader.text()?.to_owned();
        let value = reader.text()?.to_owned();
        headers.push((name, value));
    }
    let stream = if u16::from_le_bytes(*flags) & STREAMED == 0 {
        None
    } else {
        let (stream, rest) = reader.bytes.split_first_chunk::<8>().ok_or("the answer is cut short")?;
        reader.bytes = rest;
        Some(u64::from_le_bytes(*stream))
    };
    Ok(Answer { status: u16::from_le_bytes(*status), headers, stream, body: reader.bytes.to_vec() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_is_read_as_it_was_written() {
        let head = write_request("POST", "/rest/v1/notes?select=*", &[("Apikey", "k"), ("content-type", "x")]);
        let request = read_request(&head, Bytes::from_static(b"{}")).expect("read");
        assert_eq!(request.method, "POST");
        assert_eq!(request.path(), "/rest/v1/notes");
        assert_eq!(request.query(), "select=*");
        assert_eq!(
            request.headers,
            [("apikey".to_owned(), "k".to_owned()), ("content-type".to_owned(), "x".to_owned())]
        );
        assert_eq!(&request.body[..], b"{}");
        let plain = read_request(&write_request("GET", "/ping", &[]), Bytes::new()).expect("read");
        assert_eq!((plain.path(), plain.query()), ("/ping", ""));
    }

    #[test]
    fn a_head_which_is_not_one_is_refused() {
        let head = write_request("GET", "/x", &[("a", "b")]);
        for cut in 0..head.len() {
            assert!(read_request(&head[..cut], Bytes::new()).is_err(), "cut at {cut}");
        }
        let mut more = head;
        more.push(0);
        assert!(read_request(&more, Bytes::new()).is_err(), "bytes after the headers");
        assert!(read_request(&write_request("GET", "x", &[]), Bytes::new()).is_err(), "no path");
        assert!(read_request(&write_request("GE T", "/x", &[]), Bytes::new()).is_err(), "no method");
        let mut many = Vec::new();
        put_text(&mut many, "GET");
        put_text(&mut many, "/x");
        put_u32(&mut many, MOST_HEADERS + 1);
        assert!(read_request(&many, Bytes::new()).is_err(), "too many headers");
        let mut odd = Vec::new();
        put_text(&mut odd, "GET");
        put_u32(&mut odd, 2);
        odd.extend_from_slice(&[0xff, 0xfe]);
        put_u32(&mut odd, 0);
        assert!(read_request(&odd, Bytes::new()).is_err(), "not UTF-8");
    }

    #[test]
    fn an_answer_is_read_as_it_was_written() {
        let headers = vec![("content-type".to_owned(), "application/json".to_owned())];
        let whole = read_answer(&answer(201, &headers, None, b"[1]")).expect("read");
        assert_eq!(whole.status, 201);
        assert_eq!(whole.header("Content-Type"), Some("application/json"));
        assert_eq!((whole.stream, whole.body.as_slice()), (None, &b"[1]"[..]));
        let streamed = read_answer(&answer(200, &[], Some(42), b"")).expect("read");
        assert_eq!((streamed.status, streamed.stream, streamed.body.len()), (200, Some(42), 0));
        let refusal = read_answer(&sys_refused(503, "starting")).expect("read");
        assert_eq!(refusal.status, 503);
        let body: serde_json::Value = serde_json::from_slice(&refusal.body).expect("json");
        assert_eq!(body["errors"][0]["message"], "starting");
        assert!(read_answer(&[1, 0, 0]).is_err());
    }
}
