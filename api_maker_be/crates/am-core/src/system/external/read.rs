//! The answer of a call, as the code is given it : its body unpacked when it came compressed, read as the text of
//! the character set it is written in, as JSON, or as the bytes it is, and written to a file of the folder of the
//! uploads when the call downloads it.

use std::io::Read as _;
use std::path::{Path, PathBuf};

use am_value::js::value::to_text;
use bson::{Bson, Document, doc};

use super::asked::{Download, Reads};
use super::sent::{ending_of, header_of, mime_of};
use crate::error::{Outcome, Thrown};
use crate::files;

/// The body of an answer, as the place the request left from hands it over : a text when it is one (UTF-8), else
/// the bytes it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Came {
    Text(String),
    Bytes(Vec<u8>),
}

impl Came {
    pub(super) fn len(&self) -> usize {
        match self {
            Self::Text(text) => text.len(),
            Self::Bytes(bytes) => bytes.len(),
        }
    }

    pub(super) fn into_bytes(self) -> Vec<u8> {
        match self {
            Self::Text(text) => text.into_bytes(),
            Self::Bytes(bytes) => bytes,
        }
    }
}

/// Takes the body out of what a place answered : `body` is the text of the body, `bodyBase64` its bytes when they
/// are no text.
pub(super) fn came(answered: &mut Document) -> Came {
    let text = answered.remove("body");
    match answered.remove("bodyBase64") {
        Some(Bson::String(bytes)) => Came::Bytes(am_value::base64::decode_like_node(&bytes)),
        Some(Bson::Binary(binary)) => Came::Bytes(binary.bytes),
        _ => match text {
            Some(Bson::String(text)) => Came::Text(text),
            Some(Bson::Binary(binary)) => Came::Bytes(binary.bytes),
            _ => Came::Text(String::new()),
        },
    }
}

fn too_long() -> Thrown {
    Thrown::exception("length limit exceeded")
}

/// The body as it was before it was compressed for its way (`Content-Encoding` : gzip, deflate, br), for a place
/// which hands it over as it came. Bytes which are not what the header says stay the bytes they are : some places
/// unpack on their own, and leave the header.
///
/// # Errors
///
/// A body which is longer than `most` bytes once it is unpacked.
pub(super) fn unpacked(headers: &Document, came: Came, most: u64) -> Outcome<Came> {
    // What is a text was not compressed : no compressed body is UTF-8.
    let Came::Bytes(mut bytes) = came else { return Ok(came) };
    let Some(encodings) = header_of(headers, "content-encoding").map(to_text) else { return Ok(Came::Bytes(bytes)) };
    // The last encoding was put on last : it comes off first.
    for encoding in encodings.rsplit(',').map(|encoding| encoding.trim().to_ascii_lowercase()) {
        let limit = most.saturating_add(1);
        let mut out = Vec::new();
        let read = match encoding.as_str() {
            "gzip" | "x-gzip" => flate2::read::MultiGzDecoder::new(bytes.as_slice()).take(limit).read_to_end(&mut out),
            "deflate" => {
                // With the head of zlib, as the standard says, or without, as some servers send it.
                let with_head = flate2::read::ZlibDecoder::new(bytes.as_slice()).take(limit).read_to_end(&mut out);
                with_head.or_else(|_| {
                    out.clear();
                    flate2::read::DeflateDecoder::new(bytes.as_slice()).take(limit).read_to_end(&mut out)
                })
            }
            "br" => brotli::Decompressor::new(bytes.as_slice(), 4096).take(limit).read_to_end(&mut out),
            "identity" | "" => continue,
            _ => break,
        };
        if read.is_err() {
            break;
        }
        if u64::try_from(out.len()).unwrap_or(u64::MAX) > most {
            return Err(too_long());
        }
        bytes = out;
    }
    // What was compressed text is a text again.
    Ok(match String::from_utf8(bytes) {
        Ok(text) => Came::Text(text),
        Err(not_text) => Came::Bytes(not_text.into_bytes()),
    })
}

/// The content type of an answer, in small letters, without what follows it (`; charset=…`).
pub(super) fn content_type_of(headers: &Document) -> String {
    let written = header_of(headers, "content-type").map(to_text).unwrap_or_default();
    written.split(';').next().unwrap_or_default().trim().to_ascii_lowercase()
}

/// The character set the content type of an answer names, in small letters.
fn charset_of(headers: &Document) -> Option<String> {
    let written = header_of(headers, "content-type").map(to_text)?;
    written.split(';').skip(1).find_map(|part| {
        let (name, value) = part.split_once('=')?;
        name.trim().eq_ignore_ascii_case("charset").then(|| value.trim().trim_matches(['"', '\'']).to_ascii_lowercase())
    })
}

/// Whether a content type is one of text : what is read as a text even when its bytes are not all UTF-8.
fn is_textual(content_type: &str) -> bool {
    content_type.starts_with("text/")
        || content_type.ends_with("json")
        || content_type.ends_with("xml")
        || content_type.ends_with("javascript")
        || content_type == "application/x-www-form-urlencoded"
}

/// Whether a content type is one of what is no text, whatever its bytes are : a picture, a sound, a PDF, an archive.
fn is_no_text(content_type: &str) -> bool {
    ["image/", "audio/", "video/", "font/"].iter().any(|kind| content_type.starts_with(kind))
        || matches!(content_type, "application/pdf" | "application/zip" | "application/gzip")
}

/// Whether bytes which are no UTF-8 read as a text all the same : a text of a character set of one byte a letter
/// (Latin-1, Windows-1252…) has no byte 0 and hardly a control character, where what is no text (an archive, a
/// document of an office, a program) has them from its start. Its first 8 KB say it.
fn looks_like_text(bytes: &[u8]) -> bool {
    let start = &bytes[..bytes.len().min(8 * 1024)];
    let controls =
        start.iter().filter(|byte| matches!(byte, 0x00..=0x08 | 0x0B | 0x0E..=0x1A | 0x1C..=0x1F | 0x7F)).count();
    !start.contains(&0) && controls * 100 <= start.len()
}

/// Bytes as the text of a character set of the web (`iso-8859-1`, `windows-1256`, `shift_jis`, `utf-16`…), `None`
/// for a set which is not known, and for UTF-8, which is read as every text without a set is. What is no letter of
/// the set is replaced, and the mark a text can start with says which set it is, whatever its name says.
fn text_in(charset: &str, bytes: &[u8]) -> Option<String> {
    let encoding =
        encoding_rs::Encoding::for_label(charset.as_bytes()).filter(|encoding| *encoding != encoding_rs::UTF_8)?;
    Some(encoding.decode(bytes).0.into_owned())
}

/// Whether a character set writes the letters of ASCII as something else than their bytes (UTF-16) : a text of it
/// can be UTF-8 byte for byte, and say something else.
fn is_no_kin_of_ascii(charset: &str) -> bool {
    encoding_rs::Encoding::for_label(charset.as_bytes()).is_some_and(|encoding| !encoding.is_ascii_compatible())
}

/// The body as a text : in the character set its content type names, else UTF-8, with what is no letter of it
/// replaced. The mark a text of UTF-8 can start with is no part of the text.
///
/// Bytes which are UTF-8 are read as UTF-8 whatever set is named, as they always were : many servers name
/// `iso-8859-1` and send UTF-8. Only a set which is no kin of ASCII is believed against them.
fn text_of(headers: &Document, came: Came) -> String {
    let text = match came {
        Came::Text(text) => match charset_of(headers).filter(|charset| is_no_kin_of_ascii(charset)) {
            Some(charset) => text_in(&charset, text.as_bytes()).unwrap_or(text),
            None => text,
        },
        Came::Bytes(bytes) => match charset_of(headers).and_then(|charset| text_in(&charset, &bytes)) {
            Some(text) => text,
            None => match String::from_utf8(bytes) {
                Ok(text) => text,
                Err(not_text) => String::from_utf8_lossy(not_text.as_bytes()).into_owned(),
            },
        },
    };
    match text.strip_prefix('\u{feff}') {
        Some(without) => without.to_owned(),
        None => text,
    }
}

/// A text as JSON when it is JSON. No body reads as an empty object, and what is no JSON stays the text it is.
fn json_or_text(text: String) -> Bson {
    match am_value::json::parse(if text.is_empty() { "{}" } else { &text }) {
        Ok(body) => body,
        Err(_) => Bson::String(text),
    }
}

fn bytes_of(bytes: Vec<u8>) -> Bson {
    Bson::Binary(bson::Binary { subtype: bson::spec::BinarySubtype::Generic, bytes })
}

/// The body of an answer, as the call asks for it (`responseType`).
///
/// # Errors
///
/// A body which is no JSON, for a call which asks for JSON.
pub(super) fn body_of(reads: Reads, headers: &Document, came: Came) -> Outcome<Bson> {
    Ok(match reads {
        Reads::Auto => match came {
            Came::Text(_) => json_or_text(text_of(headers, came)),
            // Bytes which are no UTF-8 : a text of another character set, or of a kind which is text, is read as
            // a text, and so is what reads as one where its kind says nothing (a list of values in Latin-1 sent as
            // `application/octet-stream` was a text before, and is one still). Anything else is the bytes it is :
            // a picture, a PDF, an archive.
            Came::Bytes(bytes) => {
                let kind = content_type_of(headers);
                let known = charset_of(headers).is_some_and(|charset| text_in(&charset, &[]).is_some());
                if known || is_textual(&kind) || (!is_no_text(&kind) && looks_like_text(&bytes)) {
                    json_or_text(text_of(headers, Came::Bytes(bytes)))
                } else {
                    bytes_of(bytes)
                }
            }
        },
        Reads::Json => {
            let text = text_of(headers, came);
            match am_value::json::parse(if text.is_empty() { "{}" } else { &text }) {
                Ok(body) => body,
                Err(_) => {
                    let start: String = text.chars().take(300).collect();
                    return Err(Thrown::exception(format!("The answer is no JSON : {start}")));
                }
            }
        }
        Reads::Text => Bson::String(text_of(headers, came)),
        Reads::Base64 => Bson::String(am_value::base64::encode(&came.into_bytes())),
        Reads::Buffer => bytes_of(came.into_bytes()),
    })
}

// ─────────────────────────────────────────────── a file which is downloaded ───────────────────────────────────────────────

/// The name of a file as a folder takes it : its last part, without what is no letter of a name. `None` for a name
/// which says nothing.
fn file_name(named: &str) -> Option<String> {
    let last = named.rsplit(['/', '\\']).next().unwrap_or_default();
    let clean: String = last
        .chars()
        .filter(|letter| !letter.is_control() && !matches!(letter, '"' | '<' | '>' | '|' | '?' | '*' | ':'))
        .collect();
    let clean = clean.trim().trim_matches('.').trim();
    (!clean.is_empty()).then(|| clean.chars().take(200).collect())
}

/// `%41` as the byte it stands for, everywhere in a text.
fn percent_decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let digits = (bytes[at] == b'%').then(|| text.get(at + 1..at + 3)).flatten();
        match digits.and_then(|digits| u8::from_str_radix(digits, 16).ok()) {
            Some(byte) => {
                out.push(byte);
                at += 3;
            }
            None => {
                out.push(bytes[at]);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The name the server gives the file it sends (`Content-Disposition`) : `filename*=UTF-8''…` before `filename=`,
/// as the standard says (RFC 6266).
fn name_in_disposition(written: &str) -> Option<String> {
    let mut plain = None;
    for part in written.split(';').skip(1) {
        let Some((name, value)) = part.split_once('=') else { continue };
        let (name, value) = (name.trim().to_ascii_lowercase(), value.trim());
        if name == "filename*" {
            // `UTF-8''na%C3%AFve.txt` : the character set, the language, and the name with its bytes written out.
            let encoded = value.splitn(3, '\'').nth(2).unwrap_or(value);
            if let Some(name) = file_name(&percent_decoded(encoded)) {
                return Some(name);
            }
        } else if name == "filename" {
            plain = file_name(&value.trim_matches('"').replace("\\\"", "\""));
        }
    }
    plain
}

/// The name of the file an answer is : the one the server gives it, else the last part of the path of its address,
/// else `download`, with the ending of its content type when it has none.
pub(super) fn name_of(headers: &Document, url: &str) -> String {
    let named =
        header_of(headers, "content-disposition").map(to_text).and_then(|written| name_in_disposition(&written));
    let named = named.or_else(|| {
        let path = url.split(['?', '#']).next().unwrap_or_default();
        let path = path.split_once("://").map_or(path, |(_, rest)| rest.split_once('/').map_or("", |(_, path)| path));
        file_name(&percent_decoded(path))
    });
    let name = named.unwrap_or_else(|| "download".to_owned());
    if name.contains('.') {
        return name;
    }
    match ending_of(&content_type_of(headers)) {
        Some(ending) => format!("{name}{ending}"),
        None => name,
    }
}

/// The ending of the name of a file (`.pdf`), when it has one a name of a file can end with.
fn ending_in(name: &str) -> &str {
    match name.rfind('.') {
        Some(at)
            if at > 0
                && (2..=11).contains(&(name.len() - at))
                && name[at + 1..].chars().all(|letter| letter.is_ascii_alphanumeric()) =>
        {
            &name[at..]
        }
        _ => "",
    }
}

/// The file a call downloads, while it is on its way : it is written next to where it goes, and is in its place
/// only once it is whole.
#[derive(Debug)]
pub(super) struct Saving {
    /// The folder of the uploads, without links in its path.
    root: PathBuf,
    /// Where the file is written.
    pub(super) written: PathBuf,
}

impl Saving {
    /// Makes ready for a file : the folder of the uploads is made when it is not there.
    ///
    /// # Errors
    ///
    /// A place which is not in the folder of the uploads, before anything is asked of another server, and a folder
    /// which can not be made.
    pub(super) async fn begin(uploads: &Path, asked: &Download) -> Outcome<Self> {
        if let Some(place) = asked.path.as_deref()
            && files::named_below(uploads, &format!("{place}{}", if place.ends_with('/') { "file" } else { "" }))
                .is_none()
        {
            return Err(Thrown::bad_request(format!("'{place}' is not in the folder of the uploads.")));
        }
        let failed = |error: std::io::Error| {
            Thrown::exception(format!("The folder of the uploads can not be written to : {error}"))
        };
        tokio::fs::create_dir_all(uploads).await.map_err(failed)?;
        let root = tokio::fs::canonicalize(uploads).await.map_err(failed)?;
        let written = root.join(format!(".am-download-{}.part", uuid::Uuid::new_v4().simple()));
        Ok(Self { root, written })
    }

    /// Removes what was written : the call gives no file.
    pub(super) async fn discard(self) {
        let _ = tokio::fs::remove_file(&self.written).await;
    }

    /// Puts the file in its place, and says what it is : `{ path, name, size, contentType }`. `bytes` is the body
    /// of the answer, for a place which handed it over ; a place which wrote the file itself hands over none.
    ///
    /// # Errors
    ///
    /// A place which is not in the folder of the uploads, and a file which can not be written.
    pub(super) async fn finish(
        self,
        uploads: &Path,
        asked: &Download,
        headers: &Document,
        url: &str,
        bytes: Option<Vec<u8>>,
    ) -> Outcome<Document> {
        let done = self.placed(uploads, asked, headers, url, bytes).await;
        if done.is_err() {
            let _ = tokio::fs::remove_file(&self.written).await;
        }
        done
    }

    async fn placed(
        &self,
        uploads: &Path,
        asked: &Download,
        headers: &Document,
        url: &str,
        bytes: Option<Vec<u8>>,
    ) -> Outcome<Document> {
        let failed = |error: std::io::Error| {
            Thrown::exception(format!("The file which was downloaded could not be written : {error}"))
        };
        if let Some(bytes) = bytes {
            tokio::fs::write(&self.written, bytes).await.map_err(failed)?;
        }
        let name = asked.name.as_deref().and_then(file_name).unwrap_or_else(|| name_of(headers, url));
        // Where the call says, a folder it names with the name of the file in it, or a place of its own : a name
        // nobody else has, with the ending of the file, so what reads it knows what it is.
        let (root, relative) = match asked.path.as_deref() {
            Some(folder) if folder.ends_with('/') => files::to_write(uploads, &format!("{folder}{name}")).await?,
            Some(place) => files::to_write(uploads, place).await?,
            None => {
                (self.root.clone(), PathBuf::from(format!("{}{}", uuid::Uuid::new_v4().simple(), ending_in(&name))))
            }
        };
        let place = root.join(&relative);
        tokio::fs::rename(&self.written, &place).await.map_err(failed)?;
        let size = tokio::fs::metadata(&place).await.map_err(failed)?.len();
        let content_type = Some(content_type_of(headers))
            .filter(|kind| !kind.is_empty())
            .or_else(|| mime_of(&name).map(str::to_owned))
            .unwrap_or_else(|| "application/octet-stream".to_owned());
        let path: Vec<String> =
            relative.components().map(|part| part.as_os_str().to_string_lossy().into_owned()).collect();
        Ok(doc! {
            "path": path.join("/"),
            "name": name,
            "size": i64::try_from(size).unwrap_or(i64::MAX),
            "contentType": content_type,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;

    use bson::bson;

    use super::*;

    fn bytes(bytes: &[u8]) -> Came {
        Came::Bytes(bytes.to_vec())
    }

    fn text(text: &str) -> Came {
        Came::Text(text.to_owned())
    }

    fn binary(bytes: &[u8]) -> Bson {
        bytes_of(bytes.to_vec())
    }

    #[test]
    fn the_body_is_taken_as_the_place_hands_it_over() {
        let mut answered = doc! { "statusCode": 200, "body": "héllo" };
        assert_eq!(came(&mut answered), text("héllo"));
        assert_eq!(answered, doc! { "statusCode": 200 });
        // Bytes which are no text come as their Base64, or as the bytes a runner of JavaScript hands over.
        assert_eq!(came(&mut doc! { "body": "", "bodyBase64": "AQL/" }), bytes(&[1, 2, 255]));
        assert_eq!(came(&mut doc! { "bodyBase64": binary(&[1, 2, 255]) }), bytes(&[1, 2, 255]));
        assert_eq!(came(&mut doc! { "body": binary(&[9]) }), bytes(&[9]));
        assert_eq!(came(&mut doc! {}), text(""));
        assert_eq!(came(&mut doc! { "body": null, "bodyBase64": null }), text(""));
        assert_eq!((text("é").len(), bytes(&[1, 2]).len()), (2, 2));
        assert_eq!((text("é").into_bytes(), bytes(&[1, 2]).into_bytes()), (vec![0xC3, 0xA9], vec![1, 2]));
    }

    #[test]
    fn a_body_which_came_compressed_is_unpacked() {
        let plain = "{\"text\":\"compressed, héllo, compressed, héllo\"}";
        let gzip = {
            let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
            encoder.write_all(plain.as_bytes()).expect("compressed");
            encoder.finish().expect("compressed")
        };
        let zlib = {
            let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
            encoder.write_all(plain.as_bytes()).expect("compressed");
            encoder.finish().expect("compressed")
        };
        let deflate = {
            let mut encoder = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
            encoder.write_all(plain.as_bytes()).expect("compressed");
            encoder.finish().expect("compressed")
        };
        let br = {
            let mut out = Vec::new();
            {
                let mut encoder = brotli::CompressorWriter::new(&mut out, 4096, 5, 22);
                encoder.write_all(plain.as_bytes()).expect("compressed");
            }
            out
        };
        for (encoding, packed) in [
            ("gzip", &gzip),
            ("x-gzip", &gzip),
            ("GZIP", &gzip),
            ("deflate", &zlib),
            ("deflate", &deflate),
            ("br", &br),
        ] {
            let headers = doc! { "Content-Encoding": encoding };
            assert_eq!(unpacked(&headers, bytes(packed), 1024).expect("unpacked"), text(plain), "{encoding}");
        }
        // Compressed twice : the last encoding comes off first.
        let twice = {
            let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
            encoder.write_all(&br).expect("compressed");
            encoder.finish().expect("compressed")
        };
        assert_eq!(
            unpacked(&doc! { "content-encoding": "br, identity, gzip" }, bytes(&twice), 1024).expect("unpacked"),
            text(plain)
        );
        // Bytes which are no text stay bytes.
        let picture = {
            let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
            encoder.write_all(&[0x89, b'P', b'N', b'G', 0xFF]).expect("compressed");
            encoder.finish().expect("compressed")
        };
        assert_eq!(
            unpacked(&doc! { "content-encoding": "gzip" }, bytes(&picture), 1024).expect("unpacked"),
            bytes(&[0x89, b'P', b'N', b'G', 0xFF])
        );
        // What is not what the header says stays what it is : a place which unpacked it already, an encoding
        // which is not known, no header at all, a text.
        assert_eq!(
            unpacked(&doc! { "content-encoding": "gzip" }, bytes(&[1, 2, 255]), 1024).expect("as it came"),
            bytes(&[1, 2, 255])
        );
        assert_eq!(
            unpacked(&doc! { "content-encoding": "zstd" }, bytes(&gzip), 1024).expect("as it came"),
            bytes(&gzip)
        );
        assert_eq!(unpacked(&doc! {}, bytes(&gzip), 1024).expect("as it came"), bytes(&gzip));
        assert_eq!(unpacked(&doc! { "content-encoding": "gzip" }, text(plain), 1024).expect("as it came"), text(plain));
        // A body which is longer than it may be once it is unpacked.
        let long = {
            let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
            encoder.write_all(&vec![b'a'; 100_000]).expect("compressed");
            encoder.finish().expect("compressed")
        };
        assert!(long.len() < 1000);
        let Err(Thrown::Exception(exception)) = unpacked(&doc! { "content-encoding": "gzip" }, bytes(&long), 99_999)
        else {
            panic!("too long")
        };
        assert_eq!(exception.message, "length limit exceeded");
        assert_eq!(
            unpacked(&doc! { "content-encoding": "gzip" }, bytes(&long), 100_000).expect("unpacked").len(),
            100_000
        );
    }

    #[test]
    fn the_body_is_json_when_it_is_json_and_the_text_it_is_else() {
        let json = doc! { "content-type": "application/json; charset=utf-8" };
        assert_eq!(body_of(Reads::Auto, &json, text("{\"a\":[1,\"é\"]}")).expect("a body"), bson!({ "a": [1, "é"] }));
        assert_eq!(body_of(Reads::Auto, &json, text("")).expect("a body"), bson!({}));
        assert_eq!(body_of(Reads::Auto, &json, text("12")).expect("a body"), bson!(12));
        assert_eq!(body_of(Reads::Auto, &doc! {}, text("plain text")).expect("a body"), bson!("plain text"));
        assert_eq!(
            body_of(Reads::Auto, &doc! { "content-type": "text/xml" }, text("<a>é</a>")).expect("a body"),
            bson!("<a>é</a>")
        );
        // The mark a text of UTF-8 can start with is no part of it : the JSON after it is JSON.
        assert_eq!(body_of(Reads::Auto, &json, text("\u{feff}{\"a\":1}")).expect("a body"), bson!({ "a": 1 }));
        assert_eq!(body_of(Reads::Auto, &json, bytes(b"\xEF\xBB\xBF{\"a\":1}")).expect("a body"), bson!({ "a": 1 }));
        assert_eq!(body_of(Reads::Text, &json, text("\u{feff}{\"a\":1}")).expect("a body"), bson!("{\"a\":1}"));
        // A text is what the call asks for : it is not read.
        assert_eq!(body_of(Reads::Text, &json, text("{\"a\":1}")).expect("a body"), bson!("{\"a\":1}"));
        assert_eq!(body_of(Reads::Text, &json, text("")).expect("a body"), bson!(""));
        // JSON is what the call asks for : anything else is an error which shows what came.
        assert_eq!(body_of(Reads::Json, &doc! {}, text("[1]")).expect("a body"), bson!([1]));
        assert_eq!(body_of(Reads::Json, &doc! {}, text("")).expect("a body"), bson!({}));
        let Err(Thrown::Exception(exception)) = body_of(Reads::Json, &doc! {}, text("<html>Bad Gateway</html>")) else {
            panic!("no JSON")
        };
        assert_eq!(exception.message, "The answer is no JSON : <html>Bad Gateway</html>");
        let Err(Thrown::Exception(exception)) = body_of(Reads::Json, &doc! {}, text(&"x".repeat(1000))) else {
            panic!("no JSON")
        };
        assert_eq!(exception.message.len(), "The answer is no JSON : ".len() + 300);
    }

    #[test]
    fn a_text_is_read_in_the_character_set_it_is_written_in() {
        let latin = doc! { "Content-Type": "text/plain; charset=ISO-8859-1" };
        assert_eq!(body_of(Reads::Auto, &latin, bytes(b"caf\xE9 \xA3")).expect("a body"), bson!("café £"));
        assert_eq!(body_of(Reads::Text, &latin, bytes(b"caf\xE9")).expect("a body"), bson!("café"));
        assert_eq!(
            body_of(
                Reads::Auto,
                &doc! { "content-type": "application/json; charset=latin1" },
                bytes(b"{\"a\":\"\xE9\"}")
            )
            .expect("a body"),
            bson!({ "a": "é" })
        );
        // Every character set of the web is read : Arabic, Cyrillic, Japanese.
        assert_eq!(
            body_of(
                Reads::Auto,
                &doc! { "content-type": "text/plain; charset=windows-1256" },
                bytes(b"\xE3\xD1\xCD\xC8\xC7")
            )
            .expect("a body"),
            bson!("مرحبا")
        );
        assert_eq!(
            body_of(
                Reads::Auto,
                &doc! { "content-type": "text/plain; charset=windows-1251" },
                bytes(b"\xCF\xF0\xE8\xE2\xE5\xF2")
            )
            .expect("a body"),
            bson!("Привет")
        );
        assert_eq!(
            body_of(Reads::Auto, &doc! { "content-type": "text/html; charset=Shift_JIS" }, bytes(b"\x93\xFA\x96\x7B"))
                .expect("a body"),
            bson!("日本")
        );
        let windows = doc! { "content-type": "text/xml; charset=\"windows-1252\"" };
        assert_eq!(
            body_of(Reads::Auto, &windows, bytes(b"<p>\x80 5 \x93ok\x94 \x85 \xE9 \x81</p>")).expect("a body"),
            bson!("<p>€ 5 “ok” … é \u{81}</p>")
        );
        let utf16 = |text: &str, big: bool, mark: bool| -> Vec<u8> {
            let mut out = Vec::new();
            if mark {
                out.extend(if big { [0xFE, 0xFF] } else { [0xFF, 0xFE] });
            }
            for unit in text.encode_utf16() {
                out.extend(if big { unit.to_be_bytes() } else { unit.to_le_bytes() });
            }
            out
        };
        for (charset, big, mark) in [
            ("utf-16", false, true),
            ("utf-16", true, true),
            ("utf-16le", false, false),
            ("utf-16be", true, false),
            ("UTF-16", false, false),
        ] {
            let headers = doc! { "content-type": format!("text/plain;charset={charset}") };
            assert_eq!(
                body_of(Reads::Auto, &headers, bytes(&utf16("héllo 😀", big, mark))).expect("a body"),
                bson!("héllo 😀"),
                "{charset} {big} {mark}"
            );
        }
        // A text of UTF-16 whose letters are all of ASCII is UTF-8 byte for byte : the set which is named is believed.
        assert_eq!(
            body_of(Reads::Auto, &doc! { "content-type": "text/plain; charset=utf-16le" }, text("h\0i\0"))
                .expect("a body"),
            bson!("hi")
        );
        assert_eq!(
            body_of(Reads::Auto, &doc! { "content-type": "application/json; charset=UTF-16BE" }, text("\0{\0}"))
                .expect("a body"),
            bson!({})
        );
        // Bytes which are UTF-8 are UTF-8, whatever a set which is kin of ASCII says : many servers name one and send
        // the other.
        assert_eq!(body_of(Reads::Auto, &latin, text("café")).expect("a body"), bson!("café"));
        assert_eq!(
            body_of(Reads::Text, &doc! { "content-type": "text/html; charset=shift_jis" }, text("日本"))
                .expect("a body"),
            bson!("日本")
        );
        // Half a letter at the end, and half a pair, are replaced.
        assert_eq!(
            body_of(
                Reads::Text,
                &doc! { "content-type": "text/plain; charset=utf-16le" },
                bytes(&[b'a', 0, 0x3D, 0xD8, b'b'])
            )
            .expect("a body"),
            bson!("a\u{fffd}")
        );
        // A text whose bytes are not all UTF-8, of a kind which is text : what is no letter is replaced, as before.
        assert_eq!(
            body_of(Reads::Auto, &doc! { "content-type": "text/plain" }, bytes(b"caf\xE9")).expect("a body"),
            bson!("caf\u{fffd}")
        );
        assert_eq!(
            body_of(Reads::Auto, &doc! { "content-type": "application/problem+json" }, bytes(b"{\"a\":\"\xE9\"}"))
                .expect("a body"),
            bson!({ "a": "\u{fffd}" })
        );
        assert_eq!(
            body_of(Reads::Auto, &doc! { "content-type": "text/plain; charset=klingon" }, bytes(b"caf\xE9"))
                .expect("a body"),
            bson!("caf\u{fffd}")
        );
        assert_eq!(body_of(Reads::Text, &doc! {}, bytes(b"caf\xE9")).expect("a body"), bson!("caf\u{fffd}"));
        assert_eq!(
            charset_of(&doc! { "content-type": "text/html; boundary=x; Charset = 'UTF-8' " }),
            Some("utf-8".to_owned())
        );
        assert_eq!(charset_of(&doc! { "content-type": "text/html" }), None);
        assert_eq!(content_type_of(&doc! { "Content-Type": " Application/PDF ; q=1" }), "application/pdf");
        assert_eq!(content_type_of(&doc! {}), "");
    }

    #[test]
    fn what_is_no_text_is_the_bytes_it_is() {
        // A kind which is no text, whatever its bytes are.
        let pdf = b"%PDF-1.7\n\xE2\xE3\xCF\xD3 binary";
        for kind in ["application/pdf", "image/png", "audio/mpeg", "video/mp4", "font/woff2", "application/zip"] {
            let headers = doc! { "content-type": kind };
            assert_eq!(body_of(Reads::Auto, &headers, bytes(pdf)).expect("a body"), binary(pdf), "{kind}");
        }
        // A kind which says nothing : what its bytes say. An archive, a document of an office, a picture.
        let archive = b"PK\x03\x04\x14\x00\x00\x00\x08\x00\xB5\x7A";
        let picture = b"\x89PNG\r\n\x1A\n\x00\x00\x00\rIHDR";
        let packed = b"\x1F\x8B\x08\x08\xFF\xFE\x01\x02\x03\x04\x05\x06";
        for headers in [
            doc! { "content-type": "application/octet-stream" },
            doc! { "content-type": "application/x-unknown" },
            doc! {},
        ] {
            for what in [archive.as_slice(), picture.as_slice(), packed.as_slice()] {
                assert_eq!(body_of(Reads::Auto, &headers, bytes(what)).expect("a body"), binary(what), "{headers}");
            }
            // A text of Latin-1 which names no character set was a text before, and is one still.
            assert_eq!(
                body_of(Reads::Auto, &headers, bytes(b"name;city\nJos\xE9;M\xE1laga\n")).expect("a body"),
                bson!("name;city\nJos\u{fffd};M\u{fffd}laga\n"),
                "{headers}"
            );
        }
        assert!(looks_like_text(b"caf\xE9\tau lait\r\n") && looks_like_text(b""));
        assert!(!looks_like_text(b"caf\xE9\x00") && !looks_like_text(b"\x01\x02\xE9") && !looks_like_text(archive));
        // One control character in a long text does not make it bytes.
        let mut long = vec![0xE9_u8; 500];
        long.push(0x07);
        assert!(looks_like_text(&long));
        assert!(
            is_no_text("image/svg")
                && is_no_text("application/pdf")
                && !is_no_text("application/octet-stream")
                && !is_no_text("")
        );
        // The bytes, whatever they are.
        assert_eq!(body_of(Reads::Buffer, &doc! {}, bytes(pdf)).expect("a body"), binary(pdf));
        assert_eq!(
            body_of(Reads::Buffer, &doc! { "content-type": "application/json" }, text("{\"a\":1}")).expect("a body"),
            binary(b"{\"a\":1}")
        );
        assert_eq!(body_of(Reads::Buffer, &doc! {}, text("")).expect("a body"), binary(b""));
        assert_eq!(body_of(Reads::Base64, &doc! {}, bytes(&[1, 2, 255])).expect("a body"), bson!("AQL/"));
        assert_eq!(body_of(Reads::Base64, &doc! {}, text("héllo")).expect("a body"), bson!("aMOpbGxv"));
        assert_eq!(body_of(Reads::Base64, &doc! {}, text("")).expect("a body"), bson!(""));
        // A file which happens to be a text is a text, as it always was.
        assert_eq!(
            body_of(Reads::Auto, &doc! { "content-type": "application/octet-stream" }, text("a,b\n1,2\n"))
                .expect("a body"),
            bson!("a,b\n1,2\n")
        );
        assert!(
            is_textual("text/csv")
                && is_textual("application/json")
                && is_textual("application/soap+xml")
                && is_textual("application/javascript")
        );
        assert!(!is_textual("application/pdf") && !is_textual("image/svg") && !is_textual(""));
    }

    #[test]
    fn the_name_of_a_file_is_the_one_the_server_gives_it() {
        let named =
            |disposition: &str| name_of(&doc! { "Content-Disposition": disposition }, "https://files.test/get?id=5");
        assert_eq!(named("attachment; filename=\"invoice 42.pdf\""), "invoice 42.pdf");
        assert_eq!(named("attachment; filename=report.csv"), "report.csv");
        assert_eq!(named("inline; filename=\"a \\\"b\\\".txt\""), "a b.txt");
        assert_eq!(
            named("attachment; filename=\"fallback.txt\"; filename*=UTF-8''na%C3%AFve%20file.txt"),
            "naïve file.txt"
        );
        assert_eq!(
            named("attachment; filename*=utf-8'en'%E2%82%AC%20rates.xlsx; filename=\"rates.xlsx\""),
            "€ rates.xlsx"
        );
        // A name is the name of a file, wherever it says it is.
        assert_eq!(named("attachment; filename=\"../../etc/passwd\""), "passwd");
        assert_eq!(named("attachment; filename=\"C:\\\\Users\\\\x\\\\a.txt\""), "a.txt");
        assert_eq!(named("attachment; filename=\"a\u{7}b<c>.txt\""), "abc.txt");
        // A name which says nothing : the address, then `download`.
        assert_eq!(named("attachment"), "get");
        assert_eq!(named("attachment; filename=\"\""), "get");
        assert_eq!(named("attachment; filename=\"..\""), "get");
        let by_address = |url: &str, content_type: &str| name_of(&doc! { "content-type": content_type }, url);
        assert_eq!(
            by_address("https://files.test/a/b/report%202026.pdf?token=x#page=2", "application/pdf"),
            "report 2026.pdf"
        );
        assert_eq!(by_address("https://files.test/exports/latest", "text/csv; charset=utf-8"), "latest.csv");
        assert_eq!(by_address("https://files.test/exports/latest", "application/x-unknown"), "latest");
        assert_eq!(by_address("https://files.test/", "application/pdf"), "download.pdf");
        assert_eq!(by_address("https://files.test", ""), "download");
        assert_eq!(by_address("https://files.test/a/", "image/png"), "download.png");
        assert_eq!(by_address("no address", "image/png"), "no address.png");
        assert_eq!(
            (
                ending_in("a.pdf"),
                ending_in("a.tar.gz"),
                ending_in("noending"),
                ending_in(".hidden"),
                ending_in("a.b c"),
                ending_in("a.")
            ),
            (".pdf", ".gz", "", "", "", "")
        );
        assert_eq!(percent_decoded("a%20b%2Fc%zz%4"), "a b/c%zz%4");
    }

    #[tokio::test]
    async fn a_file_which_is_downloaded_is_put_in_the_folder_of_the_uploads() {
        let folder = tempfile::tempdir().expect("a folder");
        let uploads = folder.path().join("uploads");
        let headers = doc! { "content-type": "application/pdf", "content-disposition": "attachment; filename=\"invoice 42.pdf\"" };
        let url = "https://files.test/get?id=5";
        let files_of = |folder: &Path| -> Vec<String> {
            let mut names: Vec<String> = std::fs::read_dir(folder)
                .expect("a folder")
                .flatten()
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .collect();
            names.sort();
            names
        };

        // A place of its own : a name nobody has, with the ending of the file.
        let saving = Saving::begin(&uploads, &Download::default()).await.expect("ready");
        assert!(saving.written.starts_with(uploads.canonicalize().expect("the folder")), "{:?}", saving.written);
        let file =
            saving.finish(&uploads, &Download::default(), &headers, url, Some(b"%PDF".to_vec())).await.expect("a file");
        let path = file.get_str("path").expect("a place").to_owned();
        assert!(path.len() == 36 && path.ends_with(".pdf") && !path.contains('/'), "{path}");
        assert_eq!(
            file,
            doc! { "path": path.clone(), "name": "invoice 42.pdf", "size": 4_i64, "contentType": "application/pdf" }
        );
        assert_eq!(std::fs::read(uploads.join(&path)).expect("the file"), b"%PDF");
        assert_eq!(files_of(&uploads), [path.as_str()], "nothing is left of the way there");

        // Where the call says, with the name the call gives it ; a file which is there already gives way.
        let asked = Download { path: Some("reports/2026/q3.pdf".to_owned()), name: Some("Q3 report.pdf".to_owned()) };
        for content in [b"first".as_slice(), b"second, longer"] {
            let saving = Saving::begin(&uploads, &Download::default()).await.expect("ready");
            let file = saving.finish(&uploads, &asked, &headers, url, Some(content.to_vec())).await.expect("a file");
            assert_eq!(
                file,
                doc! { "path": "reports/2026/q3.pdf", "name": "Q3 report.pdf", "size": i64::try_from(content.len()).expect("a length"), "contentType": "application/pdf" }
            );
            assert_eq!(std::fs::read(uploads.join("reports/2026/q3.pdf")).expect("the file"), content);
        }
        // A folder the call names takes the file under its own name.
        let saving = Saving::begin(&uploads, &Download::default()).await.expect("ready");
        let into_folder = Download { path: Some("uploads/invoices/".to_owned()), name: None };
        let file = saving
            .finish(&uploads, &into_folder, &doc! {}, "https://files.test/a/scan.png", Some(vec![1, 2, 3]))
            .await
            .expect("a file");
        assert_eq!(
            file,
            doc! { "path": "invoices/scan.png", "name": "scan.png", "size": 3_i64, "contentType": "image/png" }
        );
        // A place which wrote the file itself hands over no bytes : the file is what it wrote.
        let saving = Saving::begin(&uploads, &Download::default()).await.expect("ready");
        std::fs::write(&saving.written, b"written by the place").expect("written");
        let file = saving
            .finish(&uploads, &Download { path: Some("streamed.bin".to_owned()), name: None }, &doc! {}, url, None)
            .await
            .expect("a file");
        assert_eq!(
            file,
            doc! { "path": "streamed.bin", "name": "get", "size": 20_i64, "contentType": "application/octet-stream" }
        );
        assert_eq!(std::fs::read(uploads.join("streamed.bin")).expect("the file"), b"written by the place");

        // Nothing is written outside the folder of the uploads, and nothing is left of what was on its way.
        let before = files_of(&uploads);
        for place in
            ["../outside.pdf", "/etc/outside.pdf", "uploads/../../outside.pdf", "reports/../../outside.pdf", "../"]
        {
            let asked = Download { path: Some(place.to_owned()), name: None };
            // Before anything is asked of another server.
            let Err(Thrown::Errors(errors)) = Saving::begin(&uploads, &asked).await else { panic!("{place} is taken") };
            assert_eq!(
                errors[0].get_str("message").ok(),
                Some(format!("'{place}' is not in the folder of the uploads.").as_str())
            );
            assert_eq!(errors[0].get("code"), Some(&Bson::Int32(400)));
            // And when the file is put in its place.
            let saving = Saving::begin(&uploads, &Download::default()).await.expect("ready");
            let refused = saving.finish(&uploads, &asked, &headers, url, Some(b"x".to_vec())).await;
            let Err(Thrown::Errors(errors)) = refused else { panic!("{place} is written") };
            assert_eq!(
                errors[0].get_str("message").ok(),
                Some(
                    format!(
                        "'{place}{}' is not in the folder of the uploads.",
                        if place.ends_with('/') { "invoice 42.pdf" } else { "" }
                    )
                    .as_str()
                )
            );
        }
        assert!(!folder.path().join("outside.pdf").exists());
        // A folder is no file.
        let saving = Saving::begin(&uploads, &Download::default()).await.expect("ready");
        let refused = saving
            .finish(
                &uploads,
                &Download { path: Some("reports".to_owned()), name: None },
                &headers,
                url,
                Some(b"x".to_vec()),
            )
            .await;
        assert!(
            matches!(&refused, Err(Thrown::Errors(errors)) if errors[0].get_str("message").ok() == Some("'reports' is no file.")),
            "{refused:?}"
        );
        assert_eq!(files_of(&uploads), before);
        // A call which gives no file leaves none.
        let saving = Saving::begin(&uploads, &Download::default()).await.expect("ready");
        std::fs::write(&saving.written, b"half").expect("written");
        saving.discard().await;
        assert_eq!(files_of(&uploads), before);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_download_does_not_follow_a_link_out_of_the_folder_of_the_uploads() {
        let folder = tempfile::tempdir().expect("a folder");
        let uploads = folder.path().join("uploads");
        let outside = folder.path().join("outside");
        std::fs::create_dir_all(&uploads).expect("a folder");
        std::fs::create_dir_all(&outside).expect("a folder");
        std::fs::write(outside.join("kept.txt"), b"kept").expect("a file");
        std::os::unix::fs::symlink(&outside, uploads.join("out")).expect("a link");
        std::os::unix::fs::symlink(outside.join("kept.txt"), uploads.join("link.txt")).expect("a link");
        for place in ["out/new.txt", "link.txt"] {
            let saving = Saving::begin(&uploads, &Download::default()).await.expect("ready");
            let refused = saving
                .finish(
                    &uploads,
                    &Download { path: Some(place.to_owned()), name: None },
                    &doc! {},
                    "http://h/x",
                    Some(b"x".to_vec()),
                )
                .await;
            assert!(refused.is_err(), "{place} is written");
        }
        assert!(!outside.join("new.txt").exists());
        assert_eq!(std::fs::read(outside.join("kept.txt")).expect("the file"), b"kept");
    }
}
