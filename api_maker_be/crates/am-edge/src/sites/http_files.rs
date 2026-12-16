//! What sending files over HTTP takes, as `@fastify/send` does it : the kind of a file by its extension (the table of
//! `mime` 3), ranges of bytes, the conditions of a request (`If-None-Match`, `If-Modified-Since`, `If-Match`,
//! `If-Unmodified-Since`, `If-Range`), the decoding of a path.
//!
//! The public files of API Maker (`am-server/src/public.rs`) and the files of the admin panel use these functions.
//! `tests/public_files.rs` of am-server guards their behaviour there.

use std::collections::HashMap;
use std::sync::LazyLock;
use std::time::{SystemTime, UNIX_EPOCH};

use http::HeaderMap;

/// The kind of content of a file by its extension : the table of `mime` 3.0.0, the one of `@fastify/send` 4.1.0.
static MIME_TYPES: LazyLock<HashMap<String, String>> =
    LazyLock::new(|| serde_json::from_str(include_str!("../../assets/mime_types.json")).unwrap_or_default());

/// `mime.getType(path)` of `mime` 3, `application/octet-stream` when it knows nothing of it.
#[must_use]
pub fn mime_type(path: &str) -> &'static str {
    let last = path.rsplit(['/', '\\']).next().unwrap_or(path).to_lowercase();
    let extension = last.rsplit('.').next().unwrap_or(&last);
    let has_dot = extension.len() + 1 < last.len();
    if !has_dot {
        return "application/octet-stream";
    }
    MIME_TYPES.get(extension).map_or("application/octet-stream", String::as_str)
}

/// `isUtf8MimeType` : the kinds of content which are sent with `charset=utf-8`.
#[must_use]
pub fn is_utf8_mime_type(kind: &str) -> bool {
    (kind.len() > 21 && kind.starts_with("application/javascript"))
        || (kind.len() > 14 && kind.starts_with("application/json"))
        || (kind.len() > 5 && kind.starts_with("text/"))
}

/// The milliseconds of a date as `Date.parse` reads the dates of HTTP. `None` when it is no such date.
#[must_use]
pub fn parse_date(text: &str) -> Option<i64> {
    let time = httpdate::parse_http_date(text.trim()).ok().or_else(|| {
        chrono::DateTime::parse_from_rfc3339(text.trim())
            .ok()
            .map(|date| SystemTime::from(date.with_timezone(&chrono::Utc)))
    })?;
    match time.duration_since(UNIX_EPOCH) {
        Ok(since) => i64::try_from(since.as_millis()).ok(),
        Err(before) => i64::try_from(before.duration().as_millis()).ok().map(|millis| -millis),
    }
}

/// `parseTokenList` : the entries of a list of tokens, separated by commas and blanks.
fn tokens(list: &str) -> Vec<&str> {
    list.split(',').map(|token| token.trim_matches(' ')).filter(|token| !token.is_empty()).collect()
}

fn header(request: &HeaderMap, name: &str) -> Option<String> {
    request.get(name).map(|value| String::from_utf8_lossy(value.as_bytes()).into_owned())
}

/// `isPreconditionFailure` : `If-Match` names another state of the file, or `If-Unmodified-Since` is before its time.
#[must_use]
pub fn precondition_failed(request: &HeaderMap, etag: &str, last_modified: &str) -> bool {
    if let Some(if_match) = header(request, "if-match").filter(|value| !value.is_empty())
        && if_match != "*"
        && !tokens(&if_match).iter().any(|token| *token == etag || format!("W/{token}") == etag)
    {
        return true;
    }
    if let Some(since) = header(request, "if-unmodified-since")
        && let Some(since) = parse_date(&since)
    {
        return parse_date(last_modified).is_none_or(|modified| modified > since);
    }
    false
}

/// `isNotModifiedFailure` : whether the copy of the caller is the file as it is.
#[must_use]
pub fn not_modified(request: &HeaderMap, etag: &str, last_modified: &str) -> bool {
    if header(request, "cache-control").is_some_and(|value| value.contains("no-cache")) {
        return false;
    }
    if let Some(none_match) = header(request, "if-none-match") {
        if none_match == "*" {
            return true;
        }
        return tokens(&none_match).iter().any(|token| {
            (etag.len() == token.len() && *token == etag) || (etag.len() > token.len() && format!("W/{token}") == etag)
        });
    }
    if let Some(since) = header(request, "if-modified-since") {
        return match (parse_date(last_modified), parse_date(&since)) {
            (Some(modified), Some(since)) => modified <= since,
            _ => false,
        };
    }
    false
}

/// `isRangeFresh` : a range of an `If-Range` which names another state of the file is not sent.
#[must_use]
pub fn range_is_fresh(request: &HeaderMap, etag: &str, last_modified: &str) -> bool {
    let Some(if_range) = header(request, "if-range") else {
        return true;
    };
    if if_range.contains('"') {
        return if_range.contains(etag);
    }
    let Some(asked) = parse_date(&if_range) else { return false };
    parse_date(last_modified).is_none_or(|modified| modified <= asked)
}

/// `parseBytesRange` : the ranges of a `Range` header within `size` bytes, overlapping ones merged; none when none
/// can be sent.
#[must_use]
pub fn parse_bytes_range(size: u64, header: &str) -> Vec<(u64, u64)> {
    let values = header.split_once('=').map_or(header, |(_, values)| values);
    let size = i128::from(size);
    let mut ranges: Vec<(i128, i128, usize)> = Vec::new();
    for (index, part) in values.split(',').enumerate() {
        let (start, end) = part.split_once('-').unwrap_or((part, ""));
        let (start, end) = (parse_int(start), parse_int(end));
        let (start, end) = match (start, end) {
            (None, Some(end)) => (Some(size - end), Some(size - 1)),
            (Some(start), None) => (Some(start), Some(size - 1)),
            (Some(start), Some(end)) => (Some(start), Some(end.min(size - 1))),
            (None, None) => (None, None),
        };
        if let (Some(start), Some(end)) = (start, end)
            && start > -1
            && start <= end
        {
            ranges.push((start, end, index));
        }
    }
    if ranges.len() >= 2 {
        ranges.sort_by_key(|range| range.0);
        let mut merged: Vec<(i128, i128, usize)> = Vec::new();
        for range in ranges {
            match merged.last_mut() {
                Some(current) if range.0 <= current.1 + 1 => {
                    if range.1 > current.1 {
                        current.1 = range.1;
                    }
                    current.2 = current.2.min(range.2);
                }
                _ => merged.push(range),
            }
        }
        merged.sort_by_key(|range| range.2);
        ranges = merged;
    }
    ranges
        .into_iter()
        .filter_map(|(start, end, _)| Some((u64::try_from(start).ok()?, u64::try_from(end).ok()?)))
        .collect()
}

/// `parseInt(text, 10)` of whole numbers : the digits at the start, after blanks and a sign.
fn parse_int(text: &str) -> Option<i128> {
    let text = text.trim_start();
    let (negative, digits) = match text.as_bytes().first() {
        Some(b'-') => (true, &text[1..]),
        Some(b'+') => (false, &text[1..]),
        _ => (false, text),
    };
    let end = digits.bytes().take_while(u8::is_ascii_digit).count();
    let number: i128 = digits[..end].parse().ok()?;
    Some(if negative { -number } else { number })
}

/// Whether `decodeURI` takes a path : every escape is one, and they are UTF-8.
#[inline]
#[must_use]
pub fn is_decodable(path: &str) -> bool {
    decode_uri(path).is_some()
}

/// `decodeURI` : the escapes of what a path can not hold as it is, the escapes of `; / ? : @ & = + $ , #` kept.
/// `None` for an escape which is no UTF-8.
#[inline]
#[must_use]
pub fn decode_uri(text: &str) -> Option<String> {
    const KEPT: &[u8] = b";/?:@&=+$,#";
    let bytes = text.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] != b'%' {
            out.push(bytes[at]);
            at += 1;
            continue;
        }
        let first = hex_byte(bytes, at)?;
        if first < 0x80 {
            if KEPT.contains(&first) {
                out.extend_from_slice(&bytes[at..at + 3]);
            } else {
                out.push(first);
            }
            at += 3;
            continue;
        }
        let count = match first {
            0xC0..=0xDF => 2,
            0xE0..=0xEF => 3,
            0xF0..=0xF7 => 4,
            _ => return None,
        };
        let mut sequence = vec![first];
        for more in 1..count {
            let next = hex_byte(bytes, at + more * 3)?;
            sequence.push(next);
        }
        std::str::from_utf8(&sequence).ok()?;
        out.extend_from_slice(&sequence);
        at += count * 3;
    }
    String::from_utf8(out).ok()
}

/// Every escape of a path decoded (`decodeURIComponent`) : what names a file. `None` for an escape which is none, or
/// bytes which are no UTF-8.
#[must_use]
pub fn decode_component(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'%' {
            out.push(hex_byte(bytes, at)?);
            at += 3;
        } else {
            out.push(bytes[at]);
            at += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// The byte of the escape at `at` (`%41`).
fn hex_byte(bytes: &[u8], at: usize) -> Option<u8> {
    if bytes.get(at) != Some(&b'%') {
        return None;
    }
    let digits = bytes.get(at + 1..at + 3)?;
    u8::from_str_radix(std::str::from_utf8(digits).ok()?, 16).ok()
}

/// Whether a path holds a `..` part (`(?:^|[\\/])\.\.(?:[\\/]|$)`).
#[must_use]
pub fn has_dot_dot(path: &str) -> bool {
    path.split(['/', '\\']).any(|part| part == "..")
}

/// Whether a path begins with a `..` part (`^\/?\.\.(?:[\\/]|$)`).
#[must_use]
pub fn starts_with_dot_dot(path: &str) -> bool {
    let rest = path.strip_prefix('/').unwrap_or(path);
    rest == ".." || rest.starts_with("../") || rest.starts_with("..\\")
}

/// `path.normalize` of POSIX : `.` and empty parts go, `..` takes the part before it away, a slash at the end stays.
#[must_use]
pub fn normalize(path: &str) -> String {
    let absolute = path.starts_with('/');
    let trailing = path.ends_with('/');
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if parts.last().is_some_and(|last| *last != "..") {
                    parts.pop();
                } else if !absolute {
                    parts.push("..");
                }
            }
            part => parts.push(part),
        }
    }
    let mut joined = parts.join("/");
    if joined.is_empty() && !absolute {
        joined.push('.');
    }
    if trailing && !joined.is_empty() {
        joined.push('/');
    }
    if absolute { format!("/{joined}") } else { joined }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_kind_of_a_file_is_the_one_of_mime_3() {
        assert_eq!(mime_type("/a/css/styles.css"), "text/css");
        assert_eq!(mime_type("/a/index.hbs"), "text/x-handlebars-template");
        assert_eq!(mime_type("/a/x.JS"), "application/javascript");
        assert_eq!(mime_type("/a/fonts/x.woff2"), "font/woff2");
        assert_eq!(mime_type("/a/favicon.ico"), "image/vnd.microsoft.icon");
        assert_eq!(mime_type("/a/LICENSE"), "application/octet-stream");
        assert_eq!(mime_type("/a/.bashrc"), "application/octet-stream");
        assert_eq!(mime_type("/a/x.unknown"), "application/octet-stream");
        assert!(is_utf8_mime_type("text/css"));
        assert!(is_utf8_mime_type("application/javascript"));
        assert!(is_utf8_mime_type("application/json"));
        assert!(!is_utf8_mime_type("image/png"));
        assert!(!is_utf8_mime_type("application/manifest+json"));
    }

    #[test]
    fn ranges_are_read_as_range_parser_reads_them() {
        assert_eq!(parse_bytes_range(62, "bytes=2-5"), [(2, 5)]);
        assert_eq!(parse_bytes_range(62, "bytes=-10"), [(52, 61)]);
        assert_eq!(parse_bytes_range(62, "bytes=50-"), [(50, 61)]);
        assert_eq!(parse_bytes_range(62, "bytes=50-100"), [(50, 61)]);
        assert!(parse_bytes_range(62, "bytes=500-600").is_empty());
        assert!(parse_bytes_range(62, "bytes=5-2").is_empty());
        assert_eq!(parse_bytes_range(62, "bytes=0-1,1-3"), [(0, 3)]);
        assert_eq!(parse_bytes_range(62, "bytes=10-12,0-1"), [(10, 12), (0, 1)]);
    }

    #[test]
    fn paths_are_decoded_as_decode_uri_decodes_them() {
        assert_eq!(decode_uri("/css/a%20b.css").as_deref(), Some("/css/a b.css"));
        assert_eq!(decode_uri("/a%2Fb%3F").as_deref(), Some("/a%2Fb%3F"));
        assert_eq!(decode_uri("/%E0%A4%A4").as_deref(), Some("/\u{924}"));
        assert_eq!(decode_uri("/%E0%A4%A"), None);
        assert_eq!(decode_uri("/%zz"), None);
        assert_eq!(decode_uri("/%C0%80"), None, "an overlong form");
        assert!(has_dot_dot("/a/../b"));
        assert!(!has_dot_dot("/a/..b"));
        assert!(starts_with_dot_dot("/../a"));
        assert!(!starts_with_dot_dot("/a/../b"));
        assert_eq!(normalize(".//css/x.css"), "css/x.css");
        assert_eq!(normalize(".//../x"), "../x");
        assert_eq!(normalize("/root/./css/"), "/root/css/");
        assert_eq!(decode_component("/a%2Fb%3F").as_deref(), Some("/a/b?"));
        assert_eq!(decode_component("/%zz"), None);
        assert_eq!(decode_component("/%FF"), None);
    }

    #[test]
    fn the_conditions_of_a_request_are_read_as_send_reads_them() {
        let headers = |pairs: &[(&'static str, &str)]| {
            let mut map = HeaderMap::new();
            for (name, value) in pairs {
                map.insert(*name, value.parse().expect("a value"));
            }
            map
        };
        let etag = "\"a-1\"";
        let modified = "Wed, 21 Oct 2015 07:28:00 GMT";
        assert!(not_modified(&headers(&[("if-none-match", "\"a-1\"")]), etag, modified));
        assert!(not_modified(&headers(&[("if-none-match", "*")]), etag, modified));
        assert!(!not_modified(&headers(&[("if-none-match", "\"b\""), ("cache-control", "no-cache")]), etag, modified));
        assert!(not_modified(&headers(&[("if-modified-since", "Wed, 21 Oct 2015 07:28:00 GMT")]), etag, modified));
        assert!(!not_modified(&headers(&[("if-modified-since", "Tue, 20 Oct 2015 07:28:00 GMT")]), etag, modified));
        assert!(precondition_failed(&headers(&[("if-match", "\"b\"")]), etag, modified));
        assert!(!precondition_failed(&headers(&[("if-match", "\"a-1\"")]), etag, modified));
        assert!(precondition_failed(
            &headers(&[("if-unmodified-since", "Tue, 20 Oct 2015 07:28:00 GMT")]),
            etag,
            modified
        ));
        assert!(range_is_fresh(&headers(&[]), etag, modified));
        assert!(range_is_fresh(&headers(&[("if-range", "\"a-1\"")]), etag, modified));
        assert!(!range_is_fresh(&headers(&[("if-range", "\"b\"")]), etag, modified));
        assert!(range_is_fresh(&headers(&[("if-range", modified)]), etag, modified));
    }
}
