//! What an upload carries : the bytes of the file, its type, how long a browser keeps it, its encoding, and the metadata the app
//! gives it (`upload(path, file, { metadata })` of supabase-js). It comes as the body of the request, or as a form of several
//! parts (`multipart/form-data`), whose fields stand before the file.

use base64::Engine as _;
use bytes::Bytes;
use serde_json::{Map, Value};

use super::Asked;
use super::form::{self, Said};
use super::storage::{Result, StorageError};
use super::storage_checks::{encoding, is_request_type, no_request_type, robots};

/// The most fields a form of an upload has.
const MOST_FIELDS: usize = 10;

/// The most bytes of the metadata of one file.
const MOST_METADATA: usize = 1024 * 1024;

/// An upload, as it was read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Upload {
    /// The bytes.
    pub bytes: Bytes,
    /// The type (`image/png`).
    pub kind: String,
    /// `Cache-Control` of the file.
    pub cache: String,
    /// `Content-Encoding` of its bytes.
    pub encoding: Option<String>,
    /// What the app says of the file (`user_metadata`).
    pub metadata: Option<Map<String, Value>>,
    /// `X-Robots-Tag` it is served with.
    pub robots: Option<String>,
    /// `Expires` it is served with by the S3 protocol.
    pub expires: Option<String>,
}

/// The metadata of a file, from the JSON an app wrote. What is no object says nothing, as in Storage.
fn object_of(text: &[u8]) -> Option<Map<String, Value>> {
    match serde_json::from_slice(text) {
        Ok(Value::Object(object)) => Some(object),
        _ => None,
    }
}

/// The metadata a header carries (`x-metadata`) : its JSON in Base64.
pub(super) fn metadata_of_header(asked: &Asked) -> Option<Map<String, Value>> {
    object_of(&lenient_base64(asked.header("x-metadata")?)?)
}

/// Base64 of either alphabet, with or without its end.
pub(super) fn lenient_base64(text: &str) -> Option<Vec<u8>> {
    let text = text.trim().trim_end_matches('=').replace('-', "+").replace('_', "/");
    let lenient = base64::engine::GeneralPurpose::new(
        &base64::alphabet::STANDARD,
        base64::engine::GeneralPurposeConfig::new()
            .with_decode_allow_trailing_bits(true)
            .with_decode_padding_mode(base64::engine::DecodePaddingMode::Indifferent),
    );
    lenient.decode(text).ok()
}

/// The metadata of an upload whose fields are read one by one (a form, a resumable upload).
///
/// # Errors
///
/// More of it than Storage takes.
pub(super) fn metadata_of_text(text: &[u8]) -> Result<Option<Map<String, Value>>> {
    if text.len() > MOST_METADATA {
        let said = "The user_metadata exceeded the maximum allowed size";
        return Err(StorageError::new(413, "Payload too large", said, "EntityTooLarge"));
    }
    Ok(object_of(text))
}

fn nothing(said: &str) -> StorageError {
    StorageError::new(400, "InvalidRequest", said, "InvalidRequest")
}

/// Reads an upload.
///
/// # Errors
///
/// A body without a type, a form without a file, an encoding or an `X-Robots-Tag` which is none.
pub(super) fn upload_of(asked: &Asked) -> Result<Upload> {
    let robots_tag = asked.header("x-robots-tag").filter(|value| !value.is_empty());
    if let Some(value) = robots_tag {
        robots(value)?;
    }
    let robots = robots_tag.map(str::to_owned);
    let kind = asked.header("content-type").unwrap_or_default();
    if kind.to_ascii_lowercase().starts_with("multipart/form-data") {
        return of_form(&asked.body, kind).map(|upload| Upload { robots, ..upload });
    }
    if kind.is_empty() && !asked.body.is_empty() {
        return Err(no_request_type());
    }
    Ok(Upload {
        bytes: asked.body.clone(),
        kind: if kind.is_empty() { "application/octet-stream" } else { kind }.to_owned(),
        cache: asked.header("cache-control").unwrap_or("no-cache").to_owned(),
        encoding: encoding(asked.header("content-encoding").unwrap_or_default())?,
        metadata: metadata_of_header(asked),
        robots,
        expires: None,
    })
}

/// The file of a form, with its fields. They count before the file and after it ; an encoding counts before it alone.
fn of_form(body: &Bytes, kind: &str) -> Result<Upload> {
    if form::boundary_of(kind).is_none_or(|boundary| boundary.is_empty()) && !is_request_type(kind) {
        return Err(no_request_type());
    }
    let form = form::read(body, kind, MOST_FIELDS);
    let file = form.file.as_ref().ok_or_else(|| nothing(form.fault.unwrap_or("No content provided")))?;
    let no_encoding =
        || StorageError::new(400, "InvalidParameter", "Invalid Parameter contentEncoding", "InvalidParameter");
    let mut encodings = form.fields.iter().filter(|field| field.is_before && field.name == "contentEncoding");
    let packed = match (encodings.next().map(|field| &field.said), encodings.next()) {
        (_, Some(_)) => return Err(no_encoding()),
        _ if file.name == "contentEncoding" => return Err(no_encoding()),
        (None | Some(Said::Json(Value::Null)), None) => None,
        (Some(Said::Text(text) | Said::Json(Value::String(text))), None) => encoding(text)?,
        (Some(Said::Json(_)), None) => return Err(no_encoding()),
    };
    let text = |said: &Said| match said {
        Said::Text(text) | Said::Json(Value::String(text)) => Some(text.clone()),
        Said::Json(Value::Number(number)) if number.as_f64() != Some(0.0) => Some(number.to_string()),
        Said::Json(_) => None,
    };
    // (Older versions of storage-js write a second `cacheControl` behind the one of the app : the first one counts.)
    let seconds = form.fields.iter().find(|field| field.name == "cacheControl").and_then(|field| text(&field.said));
    let own_kind = form.only("contentType").and_then(text).filter(|kind| !kind.is_empty());
    let metadata = form.only("metadata").or_else(|| form.only("userMetadata")).and_then(|said| match said {
        Said::Text(text) | Said::Json(Value::String(text)) => object_of(text.as_bytes()),
        Said::Json(_) => None,
    });
    if !form.is_whole {
        return Err(nothing("Request stream closed before upload could begin"));
    }
    Ok(Upload {
        bytes: file.bytes.clone(),
        kind: own_kind.unwrap_or_else(|| file.kind.clone()),
        cache: seconds
            .filter(|seconds| !seconds.is_empty())
            .map_or_else(|| "no-cache".to_owned(), |seconds| format!("max-age={seconds}")),
        encoding: packed,
        metadata,
        robots: None,
        expires: None,
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn asked(headers: &[(&str, &str)], body: &[u8]) -> Asked {
        Asked {
            method: "POST".to_owned(),
            path: String::new(),
            query: String::new(),
            headers: headers.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect(),
            body: Bytes::copy_from_slice(body),
            remote: std::net::IpAddr::from([127, 0, 0, 1]),
        }
    }

    /// As supabase-js writes it : `cacheControl`, `metadata`, then the file under no name.
    #[test]
    fn the_file_and_its_metadata_are_read_of_a_form() {
        let form = "--b1\r\nContent-Disposition: form-data; name=\"cacheControl\"\r\n\r\n3600\r\n\
                    --b1\r\nContent-Disposition: form-data; name=\"metadata\"\r\n\r\n{\"by\":\"Ann\",\"n\":1}\r\n\
                    --b1\r\nContent-Disposition: form-data; name=\"\"; filename=\"blob\"\r\nContent-Type: image/png\r\n\r\n\
                    \u{1}\r\n--b\r\n--b1--\r\n";
        let read = upload_of(&asked(&[("content-type", "multipart/form-data; boundary=b1")], form.as_bytes())).unwrap();
        assert_eq!(&read.bytes[..], b"\x01\r\n--b");
        assert_eq!((read.kind.as_str(), read.cache.as_str()), ("image/png", "max-age=3600"));
        assert_eq!(read.metadata.map(Value::Object), Some(json!({ "by": "Ann", "n": 1 })));
    }

    /// Each answer is the one Supabase's Storage gives.
    #[test]
    fn a_form_without_a_file_has_nothing_to_keep() {
        let form = "--b1\r\nContent-Disposition: form-data; name=\"cacheControl\"\r\n\r\n3600\r\n--b1--\r\n";
        let open = "--b1\r\nContent-Disposition: form-data; name=\"\"; filename=\"x\"\r\n\r\nabc";
        for (kind, body, said) in [
            ("multipart/form-data; boundary=b1", form, "No content provided"),
            ("multipart/form-data; boundary=b1", "", "No content provided"),
            ("multipart/form-data; boundary=other", form, "Unexpected end of multipart data"),
            ("multipart/form-data; boundary=\"\"", form, "Unexpected end of multipart data"),
            ("multipart/form-data", form, "Multipart: Boundary not found"),
            ("multipart/form-datax; boundary=b1", form, "the request is not multipart"),
            ("multipart/form-data; boundary=b1", "--b1\r\nno end", "Unexpected end of multipart data"),
            ("multipart/form-data; boundary=b1", open, "Request stream closed before upload could begin"),
        ] {
            let error = upload_of(&asked(&[("content-type", kind)], body.as_bytes())).unwrap_err();
            assert_eq!((error.message.as_str(), error.code.as_str()), (said, "InvalidRequest"), "{kind} {body}");
        }
        let error = upload_of(&asked(&[("content-type", "multipart/form-data; boundary=")], b"")).unwrap_err();
        assert_eq!((error.message.as_str(), error.code.as_str()), ("Invalid Content-Type header", "InvalidMimeType"));
    }

    /// What the fields say of the file, as Supabase's Storage reads them.
    #[test]
    fn the_fields_of_a_form_say_the_rest() {
        let field = |name: &str, value: &str, more: &str| {
            format!("--x\r\nContent-Disposition: form-data; name=\"{name}\"\r\n{more}\r\n{value}\r\n")
        };
        let json = "Content-Type: application/json\r\n";
        let file =
            "--x\r\nContent-Disposition: form-data; name=\"\"; filename=\"x\"\r\nContent-Type: a/b; c=d\r\n\r\nabc\r\n";
        let read = |before: String, after: String| {
            upload_of(&asked(
                &[("content-type", "multipart/form-data; boundary=x")],
                format!("{before}{file}{after}--x--").as_bytes(),
            ))
        };
        let nothing = String::new;
        let cache = |before, after| read(before, after).unwrap().cache;
        assert_eq!(cache(field("cacheControl", "5", ""), nothing()), "max-age=5");
        assert_eq!(cache(nothing(), field("cacheControl", "5", "")), "max-age=5");
        assert_eq!(cache(field("cacheControl", "5", "") + &field("cacheControl", "6", ""), nothing()), "max-age=5");
        assert_eq!(cache(field("cacheControl", "", ""), nothing()), "no-cache");
        assert_eq!(cache(field("cacheControl", "7", json), nothing()), "max-age=7");
        let kind = |before| read(before, nothing()).unwrap().kind;
        assert_eq!(kind(nothing()), "a/b");
        assert_eq!(kind(field("contentType", "Image/PNG; x=1", "")), "Image/PNG; x=1");
        assert_eq!(kind(field("contentType", "", "")), "a/b");
        assert_eq!(kind(field("contentType", "c/d", "") + &field("contentType", "e/f", "")), "a/b");
        let metadata = |before| read(before, nothing()).unwrap().metadata.map(Value::Object);
        assert_eq!(metadata(field("metadata", "{\"a\":1}", "")), Some(json!({ "a": 1 })));
        assert_eq!(metadata(field("userMetadata", "{\"a\":1}", "")), Some(json!({ "a": 1 })));
        let both = field("userMetadata", "{\"a\":1}", "") + &field("metadata", "{\"a\":2}", "");
        assert_eq!(metadata(both), Some(json!({ "a": 2 })));
        for none in [field("metadata", "{\"a\":1}", json), field("metadata", "{\"a\"", ""), field("metadata", "5", "")]
        {
            assert_eq!(metadata(none), None);
        }
        let twice = field("metadata", "{\"a\":1}", "") + &field("metadata", "{\"a\":2}", "");
        assert_eq!(metadata(twice), None);
        let gzip = field("contentEncoding", "gzip", "");
        assert_eq!(read(gzip.clone(), nothing()).unwrap().encoding.as_deref(), Some("gzip"));
        assert_eq!(read(nothing(), gzip.clone()).unwrap().encoding, None);
        for wrong in [gzip.clone() + &gzip, field("contentEncoding", "a b", ""), field("contentEncoding", "{}", json)] {
            assert_eq!(read(wrong, nothing()).unwrap_err().message, "Invalid Parameter contentEncoding");
        }
        let named = file.replace("name=\"\"", "name=\"contentEncoding\"");
        let sent = format!("{named}--x--");
        let error =
            upload_of(&asked(&[("content-type", "multipart/form-data; boundary=x")], sent.as_bytes())).unwrap_err();
        assert_eq!(error.message, "Invalid Parameter contentEncoding");
    }

    #[test]
    fn a_body_says_the_rest_in_its_headers() {
        let read = upload_of(&asked(
            &[
                ("content-type", "text/css"),
                ("cache-control", "max-age=60"),
                ("content-encoding", "gzip"),
                ("x-metadata", "eyJhIjoiw7wifQ"),
                ("x-robots-tag", "noindex"),
            ],
            b"abc",
        ))
        .unwrap();
        assert_eq!((read.kind.as_str(), read.cache.as_str()), ("text/css", "max-age=60"));
        assert_eq!((read.encoding.as_deref(), read.robots.as_deref()), (Some("gzip"), Some("noindex")));
        assert_eq!(read.metadata.map(Value::Object), Some(json!({ "a": "ü" })));
        assert_eq!(upload_of(&asked(&[], b"abc")).unwrap_err().message, "Invalid Content-Type header");
        let odd = upload_of(&asked(&[("content-type", "a/b"), ("x-metadata", "%%")], b"")).unwrap();
        assert_eq!(odd.metadata, None);
    }
}
