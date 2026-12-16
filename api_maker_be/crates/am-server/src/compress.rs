//! Answers of APIs compressed as the Node.js backend compresses them (`@fastify/compress` 9 on the routes of the
//! APIs of tables, the system APIs and the custom APIs; the pages of the admin panel are not compressed, but the
//! few which have options of their own : see [`ROUTE_ENCODINGS`]).
//!
//! An answer is compressed when the caller takes an encoding the server has (`gzip` first : Brotli costs a lot more
//! CPU for a modest gain), sends no `x-no-compression` header, the answer is of a kind worth compressing and is at
//! least `compressThreshold` bytes long. A file an API sends is compressed whatever its length, as Node.js does with
//! a stream. The rows an API streams are never compressed : Node.js writes them past the plugin.

use std::io::Write as _;

use bytes::Bytes;
use futures_util::StreamExt as _;
use http::header::{
    ACCEPT_ENCODING, CONTENT_ENCODING, CONTENT_LENGTH, CONTENT_RANGE, CONTENT_TYPE, HeaderMap, HeaderValue, VARY,
};
use http::{Response, StatusCode};
use http_body::Frame;
use http_body_util::{BodyExt as _, StreamBody};

use crate::body::{Body, BoxError};

/// The encodings of answers, the preferred first (`encodings` of the options of the plugin).
pub const ENCODINGS: [&str; 4] = ["gzip", "br", "deflate", "identity"];

/// The encodings of a route with options of its own (`compress: FastifyUtils.compressionSettings` : the code editor
/// types, the API and console logs) : the options of the route replace the encodings of the plugin with every one
/// the plugin has, in its order (zstd first on Node.js 22.15 and later), and its threshold with
/// [`ROUTE_THRESHOLD`].
pub const ROUTE_ENCODINGS: [&str; 5] = ["zstd", "br", "gzip", "deflate", "identity"];

/// The threshold of a route with options of its own (`compressionSettings.threshold`).
pub const ROUTE_THRESHOLD: u64 = 1024;

/// Answers shorter than this are sent as they are, when the settings name no threshold (`DEFAULT_COMPRESSION`).
pub const DEFAULT_THRESHOLD: u64 = 51_200;

/// The quality of Brotli : the one `@fastify/compress` recommends, as 11 costs many times the CPU.
const BROTLI_QUALITY: u32 = 4;
/// The level of zstd : the default of the library, which Node.js keeps (it takes no `level` of zlib).
const ZSTD_LEVEL: i32 = 3;
/// The window of Brotli : the default of zlib.
const BROTLI_WINDOW: u32 = 22;
/// What the Brotli writer keeps before it compresses.
const BROTLI_BUFFER: usize = 4096;

/// The header which asks for an answer as it is.
const NO_COMPRESSION: &str = am_core::consts::header::NO_COMPRESSION;

/// How an answer is compressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encoding {
    /// `gzip`
    Gzip,
    /// `br`
    Brotli,
    /// `deflate` (zlib)
    Deflate,
    /// `zstd`
    Zstd,
}

impl Encoding {
    /// The name of the encoding in `content-encoding`.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Gzip => "gzip",
            Self::Brotli => "br",
            Self::Deflate => "deflate",
            Self::Zstd => "zstd",
        }
    }
}

/// How the answer to a request with these headers is compressed, if it is (the request side of `onSend`).
#[must_use]
pub fn wanted(headers: &HeaderMap) -> Option<Encoding> {
    wanted_of(headers, &ENCODINGS)
}

/// [`wanted`] among the encodings of a route ([`ENCODINGS`] or [`ROUTE_ENCODINGS`]).
#[must_use]
pub fn wanted_of(headers: &HeaderMap, encodings: &[&str]) -> Option<Encoding> {
    if headers.contains_key(NO_COMPRESSION) {
        return None;
    }
    let mut values = headers.get_all(ACCEPT_ENCODING).iter().peekable();
    values.peek()?;
    // Node.js joins repeated headers with ", ", and reads their bytes as Latin-1.
    let header = values
        .map(|value| value.as_bytes().iter().map(|&byte| char::from(byte)).collect::<String>())
        .collect::<Vec<_>>()
        .join(", ");
    // "*" (no preference) and "x-gzip" are gzip (`gzipAlias`).
    let header = header.to_lowercase().replace('*', "gzip").replace("x-gzip", "gzip");
    match negotiate(&header, encodings)? {
        "gzip" => Some(Encoding::Gzip),
        "br" => Some(Encoding::Brotli),
        "deflate" => Some(Encoding::Deflate),
        "zstd" => Some(Encoding::Zstd),
        _ => None,
    }
}

/// The encoding of `supported` an `accept-encoding` header prefers : the highest quality, then the earliest in
/// `supported` (`@fastify/accept-negotiator`, its parser included).
#[must_use]
pub fn negotiate<'a>(header: &str, supported: &[&'a str]) -> Option<&'a str> {
    if header.is_empty() || supported.is_empty() {
        return None;
    }
    if header == "*" {
        return supported.first().copied();
    }

    let mut chosen: Option<&'a str> = None;
    let mut chosen_priority = usize::MAX;
    let mut chosen_quality = 0.0_f64;
    // `true` when nothing can beat what was found.
    let mut found = |token: &str, quality: f64| -> bool {
        if quality == 0.0 || chosen_quality > quality {
            return false;
        }
        let token = if token == "*" { supported[0] } else { token };
        let Some(priority) = supported.iter().position(|value| *value == token) else { return false };
        if priority == 0 && quality == 1.0 {
            chosen = Some(supported[0]);
            return true;
        }
        if chosen_quality < quality || chosen_priority > priority {
            chosen = Some(supported[priority]);
            chosen_priority = priority;
            chosen_quality = quality;
        }
        false
    };

    #[derive(PartialEq)]
    enum State {
        Begin,
        Token,
        Quality,
    }
    let letters: Vec<char> = header.chars().collect();
    let mut token = String::new();
    let mut quality = String::new();
    let mut state = State::Begin;
    let mut ended = false;
    for (at, &letter) in letters.iter().enumerate() {
        if letter == ' ' || letter == '\t' {
            continue;
        }
        if letter == ';' {
            if state == State::Token {
                state = State::Quality;
                quality.clear();
            }
            continue;
        }
        if letter == ',' {
            match state {
                State::Token => {
                    if found(&token, 1.0) {
                        ended = true;
                        break;
                    }
                }
                State::Quality => {
                    if found(&token, js_parse_float(&quality)) {
                        ended = true;
                        break;
                    }
                    quality.clear();
                }
                State::Begin => continue,
            }
            state = State::Begin;
            token.clear();
            continue;
        }
        match state {
            State::Quality if letter == 'q' || letter == '=' => continue,
            State::Quality if letter == '.' || letter.is_ascii_digit() => {
                quality.push(letter);
                continue;
            }
            State::Begin => {
                state = State::Token;
                token.push(letter);
                continue;
            }
            State::Token => {
                // A blank inside a token starts it again ("g zip" is "zip").
                if at > 0 && (letters[at - 1] == ' ' || letters[at - 1] == '\t') {
                    token.clear();
                }
                token.push(letter);
                continue;
            }
            State::Quality => {}
        }
        // Anything else after the quality ends the entry, and begins the next one.
        if found(&token, js_parse_float(&quality)) {
            ended = true;
            break;
        }
        state = State::Begin;
        token = letter.to_string();
        quality.clear();
    }
    if !ended {
        match state {
            State::Token => {
                found(&token, 1.0);
            }
            State::Quality => {
                found(&token, js_parse_float(&quality));
            }
            State::Begin => {}
        }
    }
    chosen
}

/// `parseFloat(text) || 0` for digits and dots : the longest number at the start, 0 when there is none.
fn js_parse_float(text: &str) -> f64 {
    let mut end = 0;
    let mut dot = false;
    let mut digits = false;
    for (at, letter) in text.char_indices() {
        if letter.is_ascii_digit() {
            digits = true;
        } else if letter == '.' && !dot {
            dot = true;
        } else {
            break;
        }
        end = at + letter.len_utf8();
    }
    if !digits {
        return 0.0;
    }
    let number = text[..end].trim_end_matches('.');
    let number = if number.starts_with('.') { format!("0{number}") } else { number.to_owned() };
    number.parse().unwrap_or(0.0)
}

/// The kinds of content `mime-db` 1.54 says are worth compressing, beyond those [`compressible`] knows by their
/// form.
const COMPRESSIBLE_TYPES: [&str; 38] = [
    "application/dart",
    "application/ecmascript",
    "application/javascript",
    "application/postscript",
    "application/raml+yaml",
    "application/rtf",
    "application/tar",
    "application/toml",
    "application/vnd.dart",
    "application/vnd.ms-fontobject",
    "application/vnd.ms-opentype",
    "application/wasm",
    "application/x-httpd-php",
    "application/x-javascript",
    "application/x-ns-proxy-autoconfig",
    "application/x-sh",
    "application/x-tar",
    "application/x-virtualbox-hdd",
    "application/x-virtualbox-ova",
    "application/x-virtualbox-ovf",
    "application/x-virtualbox-vbox",
    "application/x-virtualbox-vdi",
    "application/x-virtualbox-vhd",
    "application/x-virtualbox-vmdk",
    "application/x-www-form-urlencoded",
    "application/xml-dtd",
    "font/otf",
    "font/ttf",
    "image/bmp",
    "image/vnd.adobe.photoshop",
    "image/vnd.microsoft.icon",
    "image/vnd.ms-dds",
    "image/x-icon",
    "image/x-ms-bmp",
    "message/rfc822",
    "model/gltf-binary",
    "x-shader/x-fragment",
    "x-shader/x-vertex",
];

/// Whether an answer of this `content-type` is worth compressing (`shouldCompress`) :
/// `/^text\/(?!event-stream)|(?:\+|\/)json(?:;|$)|(?:\+|\/)text(?:;|$)|(?:\+|\/)xml(?:;|$)|octet-stream(?:;|$)/`,
/// then what `mime-db` says of the type without its parameters.
#[must_use]
pub fn compressible(content_type: &str) -> bool {
    if by_form(content_type) {
        return true;
    }
    let base = content_type.split(';').next().unwrap_or_default().trim().to_lowercase();
    COMPRESSIBLE_TYPES.contains(&base.as_str()) || (base != content_type && by_form(&base))
}

/// The regular expression of `@fastify/compress`.
fn by_form(content_type: &str) -> bool {
    if content_type.strip_prefix("text/").is_some_and(|rest| !rest.starts_with("event-stream")) {
        return true;
    }
    // `word` followed by ";" or the end, after `+` or `/` when `after_mark`.
    let ends_with_word = |word: &str, after_mark: bool| {
        content_type.match_indices(word).any(|(at, _)| {
            let before = content_type[..at].chars().next_back();
            let after = content_type[at + word.len()..].chars().next();
            (!after_mark || matches!(before, Some('+' | '/'))) && matches!(after, None | Some(';'))
        })
    };
    ends_with_word("json", true)
        || ends_with_word("text", true)
        || ends_with_word("xml", true)
        || ends_with_word("octet-stream", false)
}

/// What compresses the bytes of one answer, as they come.
enum Encoder {
    Gzip(flate2::write::GzEncoder<Vec<u8>>),
    Deflate(flate2::write::ZlibEncoder<Vec<u8>>),
    Brotli(Box<brotli::CompressorWriter<Vec<u8>>>),
    Zstd(zstd::stream::write::Encoder<'static, Vec<u8>>),
}

impl Encoder {
    fn new(encoding: Encoding) -> std::io::Result<Self> {
        let level = flate2::Compression::new(6); // the default of zlib, as Node.js uses it.
        Ok(match encoding {
            Encoding::Gzip => Self::Gzip(flate2::write::GzEncoder::new(Vec::new(), level)),
            Encoding::Deflate => Self::Deflate(flate2::write::ZlibEncoder::new(Vec::new(), level)),
            Encoding::Brotli => Self::Brotli(Box::new(brotli::CompressorWriter::new(
                Vec::new(),
                BROTLI_BUFFER,
                BROTLI_QUALITY,
                BROTLI_WINDOW,
            ))),
            Encoding::Zstd => Self::Zstd(zstd::stream::write::Encoder::new(Vec::new(), ZSTD_LEVEL)?),
        })
    }

    /// Takes more bytes : what is compressed of them so far.
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<Vec<u8>> {
        let out = match self {
            Self::Gzip(encoder) => {
                encoder.write_all(bytes)?;
                encoder.get_mut()
            }
            Self::Deflate(encoder) => {
                encoder.write_all(bytes)?;
                encoder.get_mut()
            }
            Self::Brotli(encoder) => {
                encoder.write_all(bytes)?;
                encoder.get_mut()
            }
            Self::Zstd(encoder) => {
                encoder.write_all(bytes)?;
                encoder.get_mut()
            }
        };
        Ok(std::mem::take(out))
    }

    /// The rest of the compressed bytes.
    fn finish(self) -> std::io::Result<Vec<u8>> {
        match self {
            Self::Gzip(encoder) => encoder.finish(),
            Self::Deflate(encoder) => encoder.finish(),
            Self::Brotli(encoder) => Ok(encoder.into_inner()),
            Self::Zstd(encoder) => encoder.finish(),
        }
    }
}

/// Bytes compressed whole.
///
/// # Errors
///
/// Never in practice : the bytes are written into memory.
pub fn compressed(encoding: Encoding, bytes: &[u8]) -> std::io::Result<Vec<u8>> {
    let mut encoder = Encoder::new(encoding)?;
    let mut out = encoder.write(bytes)?;
    out.extend(encoder.finish()?);
    Ok(out)
}

/// The answer compressed, when it is worth it (the answer side of `onSend`). `threshold` is the setting
/// `compressThreshold` (0 is the default).
pub async fn apply(mut response: Response<Body>, encoding: Encoding, threshold: u64) -> Response<Body> {
    let threshold = if threshold == 0 { DEFAULT_THRESHOLD } else { threshold };
    let headers = response.headers();
    let already = headers.get(CONTENT_ENCODING).is_some_and(|value| value.as_bytes() != b"identity");
    let partial = response.status() == StatusCode::PARTIAL_CONTENT || headers.contains_key(CONTENT_RANGE);
    let kind = headers.get(CONTENT_TYPE).map_or_else(
        || "application/json".to_owned(),
        |value| value.as_bytes().iter().map(|&byte| char::from(byte)).collect(),
    );
    if already || partial || !compressible(&kind) {
        return response;
    }

    let body = std::mem::take(response.body_mut());
    let body = match body {
        Body::Empty | Body::Full(None) => return response,
        Body::Full(Some(bytes)) => {
            if (bytes.len() as u64) < threshold {
                *response.body_mut() = Body::Full(Some(bytes));
                return response;
            }
            let kept = bytes.clone();
            let made = tokio::task::spawn_blocking(move || compressed(encoding, &bytes)).await;
            match made.map_err(BoxError::from).and_then(|made| made.map_err(BoxError::from)) {
                Ok(out) => Body::full(out),
                Err(error) => {
                    tracing::warn!(%error, "an answer could not be compressed");
                    *response.body_mut() = Body::Full(Some(kept));
                    return response;
                }
            }
        }
        // A file : compressed while it is sent.
        other => match Encoder::new(encoding) {
            Ok(encoder) => compressing(other, encoder),
            Err(error) => {
                tracing::warn!(%error, "an answer could not be compressed");
                *response.body_mut() = other;
                return response;
            }
        },
    };
    *response.body_mut() = body;
    let headers = response.headers_mut();
    vary_on_encoding(headers);
    headers.insert(CONTENT_ENCODING, HeaderValue::from_static(encoding.name()));
    headers.remove(CONTENT_LENGTH);
    response
}

/// `vary: accept-encoding`, added to a `vary` the answer has (`setVaryHeader`).
fn vary_on_encoding(headers: &mut HeaderMap) {
    let present: Vec<String> =
        headers.get_all(VARY).iter().map(|value| String::from_utf8_lossy(value.as_bytes()).into_owned()).collect();
    if present.is_empty() {
        headers.insert(VARY, HeaderValue::from_static("accept-encoding"));
    } else if !present.iter().any(|value| value.contains("accept-encoding")) {
        let joined = format!("{}, accept-encoding", present.join(", "));
        if let Ok(value) = HeaderValue::from_str(&joined) {
            headers.insert(VARY, value);
        }
    }
}

/// A body compressed piece by piece while it is sent.
fn compressing(body: Body, encoder: Encoder) -> Body {
    let pieces = futures_util::stream::unfold(Some((body, Some(encoder))), |state| async move {
        let (mut body, mut encoder) = state?;
        loop {
            let current = encoder.as_mut()?;
            match body.frame().await {
                Some(Ok(frame)) => {
                    let Ok(bytes) = frame.into_data() else { continue };
                    match current.write(&bytes) {
                        Ok(out) if out.is_empty() => {}
                        Ok(out) => return Some((Ok(Bytes::from(out)), Some((body, encoder)))),
                        Err(error) => return Some((Err(BoxError::from(error)), None)),
                    }
                }
                Some(Err(error)) => return Some((Err(error), None)),
                None => {
                    let finished = encoder.take().map(Encoder::finish);
                    return match finished {
                        Some(Ok(out)) => Some((Ok(Bytes::from(out)), None)),
                        Some(Err(error)) => Some((Err(BoxError::from(error)), None)),
                        None => None,
                    };
                }
            }
        }
    });
    Body::stream(StreamBody::new(pieces.map(|piece| piece.map(Frame::data))))
}

#[cfg(test)]
mod tests {
    use std::io::Read as _;

    use super::*;

    fn headers(pairs: &[(&'static str, &'static str)]) -> HeaderMap {
        let mut map = HeaderMap::new();
        for (name, value) in pairs {
            map.append(*name, HeaderValue::from_static(value));
        }
        map
    }

    #[test]
    fn the_encoding_the_caller_takes_the_server_preferring_gzip() {
        let of = |value: &'static str| wanted(&headers(&[("accept-encoding", value)])).map(Encoding::name);
        assert_eq!(of("br, gzip"), Some("gzip"));
        assert_eq!(of("gzip, deflate, br, zstd"), Some("gzip"));
        assert_eq!(of("gzip"), Some("gzip"));
        assert_eq!(of("br"), Some("br"));
        assert_eq!(of("deflate"), Some("deflate"));
        assert_eq!(of("identity"), None);
        assert_eq!(of("*"), Some("gzip"));
        assert_eq!(of("x-gzip"), Some("gzip"));
        assert_eq!(of("GZIP"), Some("gzip"));
        assert_eq!(of("compress"), None);
        assert_eq!(of(""), None);
        assert_eq!(of("gzip;q=0.5, br;q=0.8"), Some("br"));
        assert_eq!(of("gzip;q=0, br"), Some("br"));
        assert_eq!(of("br;q=1.0, gzip;q=1.0"), Some("gzip"));
        assert_eq!(of("deflate;q=0.9, br;q=0.9"), Some("br"));
        assert_eq!(of("identity;q=1, br;q=0.5"), None, "identity is preferred");
        assert_eq!(wanted(&headers(&[("accept-encoding", "gzip"), ("x-no-compression", "true")])), None);
        assert_eq!(wanted(&headers(&[("accept-encoding", "gzip"), ("x-no-compression", "")])), None);
        assert_eq!(wanted(&HeaderMap::new()), None);
        assert_eq!(wanted(&headers(&[("accept-encoding", "br"), ("accept-encoding", "gzip")])), Some(Encoding::Gzip));
    }

    #[test]
    fn a_route_with_options_of_its_own_prefers_zstd() {
        // What `@fastify/accept-negotiator` chooses among the encodings of such a route.
        let of = |value: &'static str| {
            wanted_of(&headers(&[("accept-encoding", value)]), &ROUTE_ENCODINGS).map(Encoding::name)
        };
        assert_eq!(of("gzip, deflate, br, zstd"), Some("zstd"));
        assert_eq!(of("gzip, deflate, br"), Some("br"));
        assert_eq!(of("br, gzip"), Some("br"));
        assert_eq!(of("gzip"), Some("gzip"));
        assert_eq!(of("*"), Some("gzip"));
        assert_eq!(of("x-gzip"), Some("gzip"));
        assert_eq!(of("zstd;q=0.5, gzip"), Some("gzip"));
        assert_eq!(of("identity"), None);
        assert_eq!(of("deflate"), Some("deflate"));
        assert_eq!(of("gzip;q=0.5, br;q=0.8, zstd;q=0.1"), Some("br"));
    }

    #[test]
    fn negotiation_follows_the_parser_of_node() {
        assert_eq!(negotiate("", &ENCODINGS), None);
        assert_eq!(negotiate("*", &ENCODINGS), Some("gzip"));
        assert_eq!(negotiate("g zip", &ENCODINGS), None, "a blank starts a token again : 'zip'");
        assert_eq!(negotiate("br;q=.5", &ENCODINGS), Some("br"));
        assert_eq!(negotiate("br;q=0.5x, deflate;q=0.4", &ENCODINGS), Some("br"));
        assert_eq!(negotiate("identity", &ENCODINGS), Some("identity"));
        assert_eq!(negotiate("unknown;q=1, deflate;q=0.1", &ENCODINGS), Some("deflate"));
        assert!((js_parse_float("1.0.1") - 1.0).abs() < f64::EPSILON);
        assert!((js_parse_float(".25") - 0.25).abs() < f64::EPSILON);
        assert!(js_parse_float("").abs() < f64::EPSILON);
        assert!(js_parse_float(".").abs() < f64::EPSILON);
    }

    #[test]
    fn kinds_of_content_worth_compressing() {
        for kind in [
            "application/json; charset=utf-8",
            "application/json",
            "application/problem+json",
            "text/plain",
            "text/html; charset=utf-8",
            "application/xml",
            "image/svg+xml",
            "application/octet-stream",
            "application/javascript",
            "font/ttf",
            "Application/JSON",
            "TEXT/CSV",
        ] {
            assert!(compressible(kind), "{kind}");
        }
        for kind in ["text/event-stream", "image/png", "application/zip", "application/pdf", "application/jsonx", ""] {
            assert!(!compressible(kind), "{kind}");
        }
    }

    fn decoded(encoding: Encoding, bytes: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        match encoding {
            Encoding::Gzip => {
                flate2::read::GzDecoder::new(bytes).read_to_end(&mut out).expect("gzip");
            }
            Encoding::Deflate => {
                flate2::read::ZlibDecoder::new(bytes).read_to_end(&mut out).expect("zlib");
            }
            Encoding::Brotli => {
                brotli::Decompressor::new(bytes, 4096).read_to_end(&mut out).expect("brotli");
            }
            Encoding::Zstd => {
                out = zstd::stream::decode_all(bytes).expect("zstd");
            }
        }
        out
    }

    fn long_answer() -> Vec<u8> {
        let rows: Vec<String> = (0..2500)
            .map(|at| format!("{{\"i\":{at},\"text\":\"API Maker compresses the long answers {at}\"}}"))
            .collect();
        format!("{{\"success\":true,\"data\":[{}]}}", rows.join(",")).into_bytes()
    }

    async fn collected(response: Response<Body>) -> Vec<u8> {
        response.into_body().collect().await.expect("body").to_bytes().to_vec()
    }

    #[tokio::test]
    async fn long_answers_are_compressed_short_ones_are_not() {
        let long = long_answer();
        for encoding in [Encoding::Gzip, Encoding::Brotli, Encoding::Deflate, Encoding::Zstd] {
            let response = crate::envelope::json_bytes_response(StatusCode::OK, long.clone());
            let response = apply(response, encoding, 51_200).await;
            assert_eq!(response.headers()[CONTENT_ENCODING], encoding.name());
            assert_eq!(response.headers()[VARY], "accept-encoding");
            let bytes = collected(response).await;
            assert!(bytes.len() < long.len() / 4, "{encoding:?} : {} of {}", bytes.len(), long.len());
            assert_eq!(decoded(encoding, &bytes), long);
        }

        let short = crate::envelope::json_bytes_response(StatusCode::OK, Bytes::from_static(b"{\"a\":1}"));
        let short = apply(short, Encoding::Gzip, 0).await;
        assert!(!short.headers().contains_key(CONTENT_ENCODING));
        assert_eq!(collected(short).await, b"{\"a\":1}");

        // A threshold of 1 compresses all but empty answers.
        let tiny =
            apply(crate::envelope::json_bytes_response(StatusCode::OK, Bytes::from_static(b"{}")), Encoding::Gzip, 1)
                .await;
        assert_eq!(tiny.headers()[CONTENT_ENCODING], "gzip");
        let empty = apply(Response::new(Body::Empty), Encoding::Gzip, 1).await;
        assert!(!empty.headers().contains_key(CONTENT_ENCODING));
    }

    #[tokio::test]
    async fn answers_left_as_they_are() {
        let long = long_answer();
        let mut encoded = crate::envelope::json_bytes_response(StatusCode::OK, long.clone());
        encoded.headers_mut().insert(CONTENT_ENCODING, HeaderValue::from_static("gzip"));
        let encoded = apply(encoded, Encoding::Brotli, 1).await;
        assert_eq!(encoded.headers()[CONTENT_ENCODING], "gzip");
        assert_eq!(collected(encoded).await, long);

        let mut partial = crate::envelope::json_bytes_response(StatusCode::PARTIAL_CONTENT, long.clone());
        partial.headers_mut().insert(CONTENT_RANGE, HeaderValue::from_static("bytes 0-10/100"));
        assert!(!apply(partial, Encoding::Gzip, 1).await.headers().contains_key(CONTENT_ENCODING));

        let mut image = crate::envelope::json_bytes_response(StatusCode::OK, long.clone());
        image.headers_mut().insert(CONTENT_TYPE, HeaderValue::from_static("image/png"));
        assert!(!apply(image, Encoding::Gzip, 1).await.headers().contains_key(CONTENT_ENCODING));

        let mut varied = crate::envelope::json_bytes_response(StatusCode::OK, long.clone());
        varied.headers_mut().insert(VARY, HeaderValue::from_static("origin"));
        let varied = apply(varied, Encoding::Gzip, 1).await;
        assert_eq!(varied.headers()[VARY], "origin, accept-encoding");
    }

    #[tokio::test]
    async fn a_file_is_compressed_while_it_is_sent_whatever_its_length() {
        for encoding in [Encoding::Gzip, Encoding::Brotli, Encoding::Deflate] {
            let pieces: Vec<Result<Frame<Bytes>, std::io::Error>> =
                vec![Ok(Frame::data(Bytes::from_static(b"first,"))), Ok(Frame::data(Bytes::from_static(b"second")))];
            let mut response = Response::new(Body::stream(StreamBody::new(futures_util::stream::iter(pieces))));
            response.headers_mut().insert(CONTENT_TYPE, HeaderValue::from_static("application/octet-stream"));
            let response = apply(response, encoding, 51_200).await;
            assert_eq!(response.headers()[CONTENT_ENCODING], encoding.name());
            assert_eq!(decoded(encoding, &collected(response).await), b"first,second");
        }
    }
}
