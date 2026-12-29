//! How a file of Storage is given : the type a browser is told, the file whole or a part of it (`Range` : a film which is played
//! from the middle, a document read page by page), or nothing when whoever asks has it already (`If-None-Match`,
//! `If-Modified-Since`). The answers are the ones of Supabase's Storage (`testdata/storage/served.jsonl`).

use bytes::Bytes;
use chrono::{DateTime, Utc};
use serde_json::Value;

use super::storage::{Result, Served, StorageError, read_bytes, read_part};
use super::storage_checks::robots;
use super::{Asked, Context, Reply};

/// How HTTP writes a time.
pub(super) const HTTP_TIME: &str = "%a, %d %b %Y %H:%M:%S GMT";

/// What of a file is given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Given {
    /// All of it.
    Whole,
    /// Its bytes from the first of the two to the second one.
    Part(u64, u64),
    /// Nothing : whoever asks has it (`304`).
    Unchanged,
}

/// The type a file is given with. A page is given as a text, as Storage does : shown at the address of the API, its scripts
/// would run as the API's own.
pub(super) fn type_of(kind: &str) -> &str {
    if kind.to_ascii_lowercase().contains("text/html") { "text/plain" } else { kind }
}

/// The values of a list of a header : a comma between quotes is part of a value.
fn listed(list: &str) -> impl Iterator<Item = &str> {
    let mut quoted = false;
    list.split(move |c| {
        quoted ^= c == '"';
        c == ',' && !quoted
    })
    .map(str::trim)
    .filter(|value| !value.is_empty())
}

/// Whether the `ETag` of a file is among the ones of a condition. `strong` : a weak one (`W/"…"`) is the same as none (RFC
/// 9110, 8.8.3.2).
pub(super) fn is_among(condition: &str, etag: &str, strong: bool) -> bool {
    let bare = |tag: &str| {
        let tag = tag.trim();
        let tag = tag.strip_prefix("W/").unwrap_or(tag);
        tag.strip_prefix('"').and_then(|tag| tag.strip_suffix('"')).unwrap_or(tag).to_owned()
    };
    let is_weak = |tag: &str| tag.starts_with("W/");
    if strong && is_weak(etag.trim()) {
        return false;
    }
    let own = bare(etag);
    listed(condition).any(|tag| tag != "*" && !(strong && is_weak(tag)) && bare(tag) == own)
}

/// A time of a header, in seconds ; none for what is no time of HTTP.
pub(super) fn http_time(text: &str) -> Option<i64> {
    let time = httpdate::parse_http_date(text.trim()).ok()?;
    i64::try_from(time.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs()).ok()
}

/// The bytes a `Range` asks for of a file of `size` bytes, the first and the last : one range, `bytes=0-9`, `bytes=10-` or the last
/// ones, `bytes=-10`. None : there are no such bytes.
fn range_of(range: &str, size: u64) -> Option<(u64, u64)> {
    let unit = range.get(..6).filter(|unit| unit.eq_ignore_ascii_case("bytes="))?;
    let (start, end) = range[unit.len()..].split_once('-')?;
    let number = |text: &str| {
        let digits = text.bytes().all(|byte| byte.is_ascii_digit());
        digits.then(|| if text.is_empty() { None } else { Some(text.parse::<u64>().unwrap_or(u64::MAX)) })
    };
    let last = size.checked_sub(1)?;
    let (first, end) = match (number(start)?, number(end)?) {
        (Some(start), Some(end)) if start > end => return None,
        (Some(start), end) => (start, end.unwrap_or(last).min(last)),
        (None, Some(count)) => (size - count.min(size), last),
        (None, None) => return None,
    };
    (first <= last).then_some((first, end))
}

/// What of a file a request is given, by its conditions and its range, in the order HTTP reads them (RFC 9110, 13.2.2).
pub(super) fn given(asked: &Asked, etag: &str, modified: Option<i64>, size: u64) -> Result<Given> {
    let since = |name: &str| modified.zip(asked.header(name).and_then(http_time));
    let holds = match asked.header("if-match") {
        Some(wanted) => wanted.trim() == "*" || is_among(wanted, etag, true),
        None => since("if-unmodified-since").is_none_or(|(modified, since)| modified <= since),
    };
    if !holds {
        return Err(StorageError::of_http(412, "PreconditionFailed", "PreconditionFailed", "PreconditionFailed"));
    }
    let has_it = match asked.header("if-none-match").filter(|known| !known.is_empty()) {
        Some(known) => known.trim() == "*" || is_among(known, etag, false),
        None => since("if-modified-since").is_some_and(|(modified, since)| modified <= since),
    };
    if has_it {
        return Ok(Given::Unchanged);
    }
    // A part of the version whoever asks has the rest of ; of another one, they need all of it.
    let same = asked.header("if-range").is_none_or(|part_of| match http_time(part_of) {
        Some(time) => modified == Some(time),
        None => is_among(part_of, etag, true),
    });
    match asked.header("range").filter(|range| same && !range.is_empty()) {
        Some(range) => range_of(range, size)
            .map(|(first, last)| Given::Part(first, last))
            .ok_or_else(|| StorageError::of_http(416, "invalid_range", "invalid range provided", "InvalidRange")),
        None => Ok(Given::Whole),
    }
}

/// `Cache-Control` with one more directive, unless it says that one already.
pub(super) fn with_directive(cache: &str, directive: &str) -> String {
    if has_directive(cache, directive) { cache.to_owned() } else { format!("{cache}, {directive}") }
}

/// Whether `Cache-Control` says a directive, whatever its value is.
fn has_directive(cache: &str, directive: &str) -> bool {
    let name = |directive: &str| directive.split('=').next().unwrap_or_default().trim().to_ascii_lowercase();
    listed(cache).any(|one| name(one) == name(directive))
}

/// `Cache-Control` of what a signed link gives : `Expires` says how long it is kept, and nothing else but that nobody may change it on
/// its way.
pub(super) fn cache_of_a_link(cache: &str) -> Option<&'static str> {
    has_directive(cache, "no-transform").then_some("no-transform")
}

/// `Expires` of what a signed link gives : when its token ends.
pub(super) fn expires_of(claims: &serde_json::Map<String, Value>) -> String {
    let ends = claims.get("exp").and_then(Value::as_i64).and_then(|ends| DateTime::from_timestamp(ends, 0));
    ends.map(|time| time.format(HTTP_TIME).to_string()).unwrap_or_default()
}

/// The answer to a request for a file : its bytes, or the part which was asked for, with Storage's headers. `extra` : the headers of
/// this address (`content-disposition`, `expires`).
///
/// # Errors
///
/// `412` when a condition does not hold, `416` for a range the file does not have, bytes which could not be read.
pub(super) async fn serve_file(
    context: &Context,
    bucket: &str,
    name: &str,
    served: &Served,
    asked: &Asked,
    extra: &[(&str, String)],
) -> Result<Reply> {
    let text = |key: &str| served.metadata.get(key).and_then(Value::as_str);
    let etag = text("eTag").unwrap_or_default();
    let modified = text("lastModified").and_then(|time| DateTime::parse_from_rfc3339(time).ok());
    let head = asked.method == "HEAD";
    // The row says how long the file is. One which does not : the file is read.
    let mut whole = None;
    let size = match served.metadata.get("size").and_then(Value::as_u64) {
        Some(size) => size,
        None => whole.insert(read_bytes(context, bucket, name, &served.version).await?).len() as u64,
    };
    // (`HEAD` is about the whole file : no condition and no range is read.)
    let given = if head { Given::Whole } else { given(asked, etag, modified.map(|time| time.timestamp()), size)? };
    let mut headers = vec![
        ("content-type".to_owned(), type_of(text("mimetype").unwrap_or("application/octet-stream")).to_owned()),
        ("accept-ranges".to_owned(), "bytes".to_owned()),
        ("etag".to_owned(), etag.to_owned()),
        ("x-robots-tag".to_owned(), text("xRobotsTag").filter(|tag| robots(tag).is_ok()).unwrap_or("none").to_owned()),
    ];
    // The bytes are kept as they came : packed ones are given as what they are.
    if let Some(encoding) = text("contentEncoding").filter(|encoding| !encoding.is_empty()) {
        headers.push(("content-encoding".to_owned(), encoding.to_owned()));
    }
    if let Some(modified) = modified {
        headers.push(("last-modified".to_owned(), modified.with_timezone(&Utc).format(HTTP_TIME).to_string()));
    }
    headers.extend(extra.iter().map(|(name, value)| ((*name).to_owned(), value.clone())));
    if !extra.iter().any(|(name, _)| *name == "expires") {
        let mut cache = text("cacheControl").unwrap_or("no-cache").to_owned();
        // Somebody who asks whether their copy is the file of today, and it is not.
        let is_old = asked.header("if-none-match").is_some_and(|known| !is_among(known, etag, false));
        if is_old && given != Given::Unchanged {
            cache = with_directive(&cache, if head { "must-revalidate" } else { "stale-while-revalidate=30" });
        }
        headers.push(("cache-control".to_owned(), cache));
    } else if let Some(cache) = cache_of_a_link(text("cacheControl").unwrap_or_default()) {
        headers.push(("cache-control".to_owned(), cache.to_owned()));
    }
    let (status, body) = match given {
        _ if head => {
            headers.push(("content-length".to_owned(), size.to_string()));
            (200, Vec::new())
        }
        Given::Unchanged => (304, Vec::new()),
        Given::Part(first, last) => {
            headers.push(("content-range".to_owned(), format!("bytes {first}-{last}/{size}")));
            let part = match whole {
                Some(bytes) => bytes[first as usize..=last as usize].to_vec(),
                None => read_part(context, bucket, name, &served.version, (first, last)).await?,
            };
            (206, part)
        }
        Given::Whole => match whole {
            Some(bytes) => (200, bytes),
            None => (200, read_bytes(context, bucket, name, &served.version).await?),
        },
    };
    Ok(Reply { status, headers, body: Bytes::from(body) })
}

#[cfg(test)]
#[path = "storage_serve_tests.rs"]
mod tests;
