//! A form of several parts (`multipart/form-data`), read as Supabase's Storage reads one : its reader (`@fastify/busboy`, with
//! the limits of `@fastify/multipart`) is carried over, with what is odd about it. A line without a colon ends the head of a
//! part, a part which does not say `form-data` is passed over, a type loses its parameters, a text ends after 1 MiB.

use base64::Engine as _;
use bytes::Bytes;
use memchr::memmem;
use serde_json::Value;

/// The most bytes of the head of a part : what follows is not read.
const LONGEST_HEAD: usize = 80 * 1024;
/// The most lines of a head.
const MOST_LINES: usize = 2000;
/// The most parts of a form.
const MOST_PARTS: usize = 1000;
/// The most bytes of the text of a field : what follows is cut.
const LONGEST_TEXT: usize = 1024 * 1024;

/// What every object of JavaScript has : no field may be named so.
const OF_EVERY_OBJECT: [&str; 12] = [
    "constructor",
    "hasOwnProperty",
    "isPrototypeOf",
    "propertyIsEnumerable",
    "toLocaleString",
    "toString",
    "valueOf",
    "__proto__",
    "__defineGetter__",
    "__defineSetter__",
    "__lookupGetter__",
    "__lookupSetter__",
];

/// What a field says : a text, or a value where its type says JSON.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Said {
    /// A text.
    Text(String),
    /// JSON.
    Json(Value),
}

/// A field of a form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Field {
    /// Its name.
    pub name: String,
    /// What it says.
    pub said: Said,
    /// Whether it stands before the file.
    pub is_before: bool,
}

/// The file of a form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct FormFile {
    /// The name of its part.
    pub name: String,
    /// Its type, without parameters and in small letters.
    pub kind: String,
    /// Its bytes.
    pub bytes: Bytes,
}

/// A form : its fields, and its first file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Form {
    /// The fields.
    pub fields: Vec<Field>,
    /// The file.
    pub file: Option<FormFile>,
    /// Whether the form was written to its end.
    pub is_whole: bool,
    /// What is wrong with it, in the words of the reader.
    pub fault: Option<&'static str>,
}

impl Form {
    /// The texts of the fields, with their names.
    pub(super) fn texts(&self) -> impl Iterator<Item = (&String, &String)> {
        self.fields.iter().filter_map(|field| match &field.said {
            Said::Text(text) => Some((&field.name, text)),
            Said::Json(_) => None,
        })
    }

    /// The text of a field, whose name is in small letters here and in any there.
    pub(super) fn text(&self, name: &str) -> Option<String> {
        self.texts().find(|(found, _)| found.eq_ignore_ascii_case(name)).map(|(_, text)| text.clone())
    }

    /// What the field of a name says : nothing when there are two of them.
    pub(super) fn only(&self, name: &str) -> Option<&Said> {
        let mut named = self.fields.iter().filter(|field| field.name == name);
        named.next().filter(|_| named.next().is_none()).map(|field| &field.said)
    }
}

/// A piece of the value of a header : a word, or a name with its value.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Piece {
    Word(String),
    Named(String, String),
}

/// The pieces of the value of a header, which are parted by `;`. A name with a star (`filename*=UTF-8''%e2%82%ac`) says how
/// its value is written.
fn pieces_of(value: &[u8]) -> Vec<Piece> {
    #[derive(PartialEq, Eq, Clone, Copy)]
    enum At {
        Name,
        Value,
        Charset,
        Language,
    }
    let utf8 = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    if !value.contains(&b';') {
        return vec![Piece::Word(utf8(value))];
    }
    let mut pieces = Vec::new();
    let (mut at, mut charset) = (At::Name, Vec::new());
    let (mut name, mut text): (Option<String>, Vec<u8>) = (None, Vec::new());
    let (mut in_quotes, mut is_escaped) = (false, false);
    let ended = |name: Option<String>, text: &[u8], charset: &[u8]| {
        let text = if charset.is_empty() {
            utf8(text)
        } else {
            let read: Vec<u8> = percent_encoding::percent_decode(text).collect();
            decoded(&read, &String::from_utf8_lossy(charset))
        };
        match name {
            Some(name) => Piece::Named(name, text),
            None => Piece::Word(text),
        }
    };
    let mut place = 0;
    while place < value.len() {
        let letter = value[place];
        place += 1;
        if letter == b'\\' && in_quotes {
            is_escaped = !is_escaped;
            if is_escaped {
                continue;
            }
        } else if letter == b'"' {
            if !is_escaped {
                if in_quotes {
                    at = At::Name;
                    // (What stands between the quote and the next piece is nothing.)
                    while place < value.len() && value[place] != b';' {
                        place += 1;
                    }
                }
                in_quotes = !in_quotes;
                continue;
            }
            is_escaped = false;
        } else {
            if is_escaped && in_quotes {
                text.push(b'\\');
            }
            is_escaped = false;
            if letter == b'\'' && at == At::Charset {
                // (The text begins with the `=` of the name.)
                charset = text.get(1..).unwrap_or_default().to_vec();
                at = At::Language;
                text.clear();
                continue;
            } else if letter == b'\'' && at == At::Language {
                at = At::Value;
                text.clear();
                continue;
            } else if at == At::Name && (letter == b'*' || letter == b'=') && !pieces.is_empty() {
                at = if letter == b'*' { At::Charset } else { At::Value };
                name = Some(utf8(&std::mem::take(&mut text)));
                continue;
            } else if !in_quotes && letter == b';' {
                at = At::Name;
                pieces.push(ended(name.take(), &std::mem::take(&mut text), &std::mem::take(&mut charset)));
                continue;
            } else if !in_quotes && (letter == b' ' || letter == b'\t') {
                continue;
            }
        }
        text.push(letter);
    }
    if name.is_some() || !text.is_empty() {
        pieces.push(ended(name, &text, &charset));
    }
    pieces
}

/// The value of a name among pieces, whose letters may be small or large.
fn named<'a>(pieces: &'a [Piece], wanted: &str) -> impl DoubleEndedIterator<Item = &'a String> {
    pieces.iter().filter_map(move |piece| match piece {
        Piece::Named(name, value) if name.eq_ignore_ascii_case(wanted) => Some(value),
        _ => None,
    })
}

/// A text, from bytes which are written in a charset : one the reader does not know is UTF-8.
fn decoded(bytes: &[u8], charset: &str) -> String {
    match charset.to_ascii_lowercase().as_str() {
        "latin1" | "ascii" | "us-ascii" | "iso-8859-1" | "iso8859-1" | "iso88591" | "iso_8859-1" | "windows-1252"
        | "iso_8859-1:1987" | "cp1252" | "x-cp1252" => bytes.iter().map(|byte| char::from(*byte)).collect(),
        "utf16le" | "utf-16le" | "ucs2" | "ucs-2" => {
            let units: Vec<u16> = bytes.as_chunks().0.iter().map(|two| u16::from_le_bytes(*two)).collect();
            String::from_utf16_lossy(&units)
        }
        "base64" => base64::engine::general_purpose::STANDARD.encode(bytes),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    }
}

/// The lines of the head of a part : their names in small letters, and what they say. A line which is none ends it.
fn head_of(head: &[u8]) -> Vec<(String, Vec<u8>)> {
    let head = &head[..head.len().min(LONGEST_HEAD)];
    let mut lines: Vec<(String, Vec<u8>)> = Vec::new();
    let mut from = 0;
    while from < head.len() && lines.len() < MOST_LINES {
        let end = memmem::find(&head[from..], b"\r\n").map_or(head.len(), |at| from + at);
        let line = &head[from..end];
        from = end + 2;
        if line.is_empty() {
            continue;
        }
        if line.iter().any(|byte| matches!(byte, b'\r' | b'\n')) {
            break;
        }
        // (A line which begins with a blank goes on with the one before it.)
        if let (b' ' | b'\t', Some((_, before))) = (line[0], lines.last_mut()) {
            before.extend_from_slice(line);
            continue;
        }
        let Some(colon) = line.iter().position(|byte| *byte == b':').filter(|colon| *colon > 0) else { break };
        let value = &line[colon + 1..];
        let value = if let [b' ' | b'\t', value @ ..] = value { value } else { value };
        lines.push((String::from_utf8_lossy(&line[..colon]).to_ascii_lowercase(), value.to_vec()));
    }
    lines
}

/// The parts between the boundaries, and whether the last boundary was there. What stands before the first one and after the
/// last one is nothing.
fn parts_of(body: &Bytes, boundary: &str) -> (Vec<Bytes>, bool) {
    let marker = format!("\r\n--{boundary}");
    let finder = memmem::Finder::new(marker.as_bytes());
    let mut parts = Vec::new();
    // (The first boundary needs no new line before it.)
    let mut at = if body.starts_with(&marker.as_bytes()[2..]) {
        marker.len() - 2
    } else if let Some(first) = finder.find(body) {
        first + marker.len()
    } else {
        return (parts, false);
    };
    loop {
        if body[at..].starts_with(b"--") {
            return (parts, true);
        }
        let Some(length) = finder.find(&body[at..]) else {
            parts.push(body.slice(at..));
            return (parts, false);
        };
        parts.push(body.slice(at..at + length));
        at += length + marker.len();
    }
}

/// The boundary a type names (`multipart/form-data; boundary=…`).
pub(super) fn boundary_of(kind: &str) -> Option<String> {
    named(&pieces_of(kind.as_bytes()), "boundary").next().cloned()
}

/// Reads a form. `most_fields` : how many fields it may have, more of them are passed over.
pub(super) fn read(body: &Bytes, kind: &str, most_fields: usize) -> Form {
    let mut form = Form { is_whole: true, ..Form::default() };
    let media = kind.split(';').next().unwrap_or_default().trim();
    if !media.eq_ignore_ascii_case("multipart/form-data") {
        form.fault = Some("the request is not multipart");
        return form;
    }
    let Some(boundary) = boundary_of(kind) else {
        form.fault = Some("Multipart: Boundary not found");
        return form;
    };
    if body.is_empty() {
        return form;
    }
    let (parts, is_whole) = parts_of(body, &boundary);
    form.is_whole = is_whole;
    for (nr, part) in parts.iter().enumerate() {
        if nr == MOST_PARTS {
            form.fault = Some("reach parts limit");
            break;
        }
        // (A head without the empty line at its end : Supabase's Storage waits for it until its gateway gives up.)
        let Some(end) = memmem::find(part, b"\r\n\r\n") else { continue };
        add(&mut form, &head_of(&part[..end]), part.slice(end + 4..), most_fields);
    }
    if !is_whole {
        form.fault = Some("Unexpected end of multipart data");
    }
    form
}

/// Adds a part to its form.
fn add(form: &mut Form, head: &[(String, Vec<u8>)], bytes: Bytes, most_fields: usize) {
    let line = |name: &str| head.iter().find(|(found, _)| found == name).map(|(_, value)| value.as_slice());
    let (mut kind, mut charset) = (None, String::new());
    if let Some(value) = line("content-type") {
        if !value.is_empty() && !value.iter().any(|byte| matches!(byte, b';' | b' ' | b'\t')) {
            kind = Some(decoded(value, "latin1").to_lowercase());
        } else {
            let pieces = pieces_of(value);
            if let Some(Piece::Word(word)) = pieces.first()
                && !word.is_empty()
            {
                kind = Some(word.to_lowercase());
                charset = named(&pieces, "charset").next().cloned().unwrap_or_default();
            }
        }
    }
    let kind = kind.unwrap_or_else(|| "text/plain".to_owned());
    let pieces = line("content-disposition").map(pieces_of).unwrap_or_default();
    if !matches!(pieces.first(), Some(Piece::Word(word)) if word.eq_ignore_ascii_case("form-data")) {
        return;
    }
    let (name, file) = (named(&pieces, "name").next_back(), named(&pieces, "filename").next_back());
    if [name, file].into_iter().flatten().any(|text| text.contains(['\r', '\n'])) {
        return;
    }
    let name = name.cloned().unwrap_or_default();
    if file.is_some() || kind == "application/octet-stream" {
        if OF_EVERY_OBJECT.contains(&name.as_str()) {
            form.fault = Some("prototype property is not allowed as field name");
        } else if form.file.is_none() {
            form.file = Some(FormFile { name, kind, bytes });
        }
        return;
    }
    if form.fields.len() == most_fields {
        form.fault = Some("reach fields limit");
        return;
    }
    if OF_EVERY_OBJECT.contains(&name.as_str()) {
        form.fault = Some("prototype property is not allowed as field name");
        return;
    }
    let is_cut = bytes.len() > LONGEST_TEXT;
    let text = decoded(&bytes[..bytes.len().min(LONGEST_TEXT)], &charset);
    let said = if kind.starts_with("application/json") {
        match serde_json::from_str(&text) {
            Ok(value) if !is_cut => Said::Json(value),
            _ => {
                form.fault = Some("a request field is not a valid JSON as declared by its Content-Type");
                return;
            }
        }
    } else {
        Said::Text(text)
    };
    let is_before = form.file.is_none();
    form.fields.push(Field { name, said, is_before });
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const HEAD: &str = "Content-Disposition: form-data; name=\"\"; filename=\"x\"\r\nContent-Type: text/plain\r\n";
    const KIND: &str = "multipart/form-data; boundary=x";

    fn of(text: &str) -> Form {
        read(&Bytes::copy_from_slice(text.as_bytes()), KIND, 10)
    }

    fn file_of(form: &Form) -> Option<(&str, &str, &str)> {
        let file = form.file.as_ref()?;
        Some((file.name.as_str(), file.kind.as_str(), std::str::from_utf8(&file.bytes).unwrap()))
    }

    /// The bytes of a file are what stands between its head and the next boundary on a line of its own.
    #[test]
    fn a_file_holds_what_stands_between_the_boundaries() {
        for (sent, bytes) in [
            (format!("--x\r\n{HEAD}\r\nabc\r\n--x--\r\n"), "abc"),
            (format!("--x\r\n{HEAD}\r\n\r\n--x--"), ""),
            (format!("--x\r\n{HEAD}\r\n\r\nabc\r\n\r\n--x--"), "\r\nabc\r\n"),
            // The letters of the boundary inside a line are the file's own.
            (format!("--x\r\n{HEAD}\r\na --x b\r\n--x--"), "a --x b"),
            (format!("--x\r\n{HEAD}\r\na\r\n--\r\n-x\r\n--\r\n--x--"), "a\r\n--\r\n-x\r\n--"),
            (format!("words before it\r\n--x\r\n{HEAD}\r\nabc\r\n--x--and after it"), "abc"),
            (format!("--x\r\n{HEAD}\r\nabc\r\n--x\r\n{HEAD}\r\nthe second\r\n--x--"), "abc"),
        ] {
            let form = of(&sent);
            assert_eq!(file_of(&form), Some(("", "text/plain", bytes)), "{sent}");
            assert!(form.is_whole && form.fault.is_none(), "{sent}");
        }
    }

    /// What is wrong with a form is said in the words of the reader, a form without its end too.
    #[test]
    fn a_form_which_is_none_says_what_is_wrong_with_it() {
        for (sent, kind, fault) in [
            ("", KIND, None),
            ("--x--", KIND, None),
            ("abc", KIND, Some("Unexpected end of multipart data")),
            ("--x\r\n\r\nabc\r\n--x--", KIND, None),
            ("--x\r\nno end", KIND, Some("Unexpected end of multipart data")),
            // Two boundaries, and no empty line between them.
            ("--x\r\nContent-Disposition: form-data; name=\"a\"\r\nabc\r\n--x--", KIND, None),
            ("--x hello\r\n\r\nabc\r\n--x--", KIND, None),
            ("abc", "multipart/form-data", Some("Multipart: Boundary not found")),
            ("abc", "multipart/form-datax; boundary=x", Some("the request is not multipart")),
            (
                "--x\r\nContent-Disposition: form-data; name=\"__proto__\"\r\n\r\n1\r\n--x--",
                KIND,
                Some("prototype property is not allowed as field name"),
            ),
            (
                "--x\r\nContent-Disposition: form-data; name=\"a\"\r\nContent-Type: application/json\r\n\r\n{\r\n--x--",
                KIND,
                Some("a request field is not a valid JSON as declared by its Content-Type"),
            ),
        ] {
            let form = read(&Bytes::copy_from_slice(sent.as_bytes()), kind, 10);
            assert_eq!((form.fault, &form.file), (fault, &None), "{sent}");
        }
        let open = of(&format!("--x\r\n{HEAD}\r\nabc"));
        assert!(!open.is_whole && open.file.is_some());
        let one_dash = of(&format!("--x\r\n{HEAD}\r\nabc\r\n--x-\r\n"));
        assert!(!one_dash.is_whole);
    }

    /// A part is a file when it has a name of one or says that it is bytes, and nothing when it does not say `form-data`.
    #[test]
    fn a_part_is_a_file_by_its_head() {
        for (head, file) in [
            (
                "Content-Disposition: form-data; name=\"p\"\r\nContent-Type: application/octet-stream",
                Some("application/octet-stream"),
            ),
            ("Content-Disposition: form-data; name=\"p\"\r\nContent-Type: image/png", None),
            ("Content-Disposition: form-data\r\nContent-Type: image/png", None),
            (
                "Content-Disposition: form-data\r\nContent-Type: application/octet-stream",
                Some("application/octet-stream"),
            ),
            ("Content-Disposition: form-data; name=\"p\"; filename=\"\"\r\nContent-Type: image/png", Some("image/png")),
            (
                "Content-Disposition: form-data; filename*=UTF-8''%e2%82%ac.png\r\nContent-Type: image/png",
                Some("image/png"),
            ),
            ("Content-Disposition: form-data; name=p; filename=a.png\r\nContent-Type: IMAGE/PNG", Some("image/png")),
            ("Content-Disposition: attachment; name=\"p\"; filename=\"x\"\r\nContent-Type: image/png", None),
            ("Content-Type: image/png", None),
            ("Content-Disposition: form-data; filename=\"x\"", Some("text/plain")),
            ("Content-Disposition: form-data; filename=\"x\"\r\nContent-Type:", Some("text/plain")),
            ("Content-Disposition: form-data; filename=\"x\"\r\nContent-Type:  ", Some(" ")),
            ("Content-Disposition: form-data; filename=\"x\"\r\nContent-Type: a/b\r\nContent-Type: c/d", Some("a/b")),
            (
                "Content-Disposition: form-data; filename=\"x\"\r\nContent-Type: Video/MP4; codecs=\"avc1, mp4a\"",
                Some("video/mp4"),
            ),
            ("Content-Disposition: form-data;\r\n name=\"\";\r\n filename=\"x\"\r\nContent-Type: a/b", Some("a/b")),
            ("CONTENT-DISPOSITION: FORM-DATA; NAME=\"\"; FILENAME=\"X\"\r\nCONTENT-TYPE: A/B", Some("a/b")),
            // A line without a colon ends the head : what stands before it counts.
            ("hello\r\nContent-Disposition: form-data; filename=\"x\"", None),
            ("Content-Disposition: form-data; filename=\"x\"\r\nhello\r\nContent-Type: a/b", Some("text/plain")),
            ("Content-Disposition: form-data; filename=\"x\"\nContent-Type: a/b", None),
        ] {
            let form = of(&format!("--x\r\n{head}\r\n\r\nabc\r\n--x--"));
            assert_eq!(form.file.map(|file| file.kind).as_deref(), file, "{head}");
        }
    }

    /// A field says a text in the charset of its part, cut after 1 MiB, or JSON where its type says so.
    #[test]
    fn a_field_says_a_text_or_json() {
        let form = of(&format!(
            "--x\r\nContent-Disposition: form-data; name=\"a\"\r\n\r\né€\r\n\
             --x\r\nContent-Disposition: form-data; name=\"b\"\r\nContent-Type: application/json; charset=utf-8\r\n\r\n{{\"c\":1}}\r\n\
             --x\r\n{HEAD}\r\nabc\r\n--x\r\nContent-Disposition: form-data; name=\"later\"\r\n\r\n5\r\n--x--"
        ));
        assert_eq!(form.only("a"), Some(&Said::Text("é€".to_owned())));
        assert_eq!(form.only("b"), Some(&Said::Json(json!({ "c": 1 }))));
        assert_eq!(form.only("later"), Some(&Said::Text("5".to_owned())));
        assert_eq!((form.text("A").as_deref(), form.text("b")), (Some("é€"), None));

        let mut latin =
            b"--x\r\nContent-Disposition: form-data; name=\"a\"\r\nContent-Type: text/plain; charset=latin1\r\n\r\n"
                .to_vec();
        latin.extend_from_slice(b"\xe9\r\n--x--");
        assert_eq!(read(&Bytes::from(latin), KIND, 10).only("a"), Some(&Said::Text("é".to_owned())));

        let long = format!(
            "--x\r\nContent-Disposition: form-data; name=\"a\"\r\n\r\n{}\r\n--x--",
            "y".repeat(LONGEST_TEXT + 5)
        );
        assert!(matches!(of(&long).only("a"), Some(Said::Text(text)) if text.len() == LONGEST_TEXT));
        let one = "--x\r\nContent-Disposition: form-data; name=\"a\"\r\n\r\n1\r\n";
        assert_eq!(of(&format!("{one}{one}--x--")).only("a"), None);
        let many = of(&format!("{}--x--", one.repeat(12)));
        assert_eq!((many.fields.len(), many.fault), (10, Some("reach fields limit")));
    }

    /// A boundary may stand in quotes, with letters which are escaped in them ; the first of two is the one.
    #[test]
    fn a_boundary_is_read_from_the_type() {
        for (kind, boundary) in [
            ("multipart/form-data; boundary=x", Some("x")),
            ("multipart/form-data; charset=utf-8; BOUNDARY=\"a b\"", Some("a b")),
            ("multipart/form-data; boundary=\"a\\\\b\\\"c\"", Some("a\\b\"c")),
            ("multipart/form-data; boundary=x; boundary=y", Some("x")),
            ("multipart/form-data; boundary=", Some("")),
            ("multipart/form-data; boundary", None),
            ("multipart/form-data", None),
        ] {
            assert_eq!(boundary_of(kind).as_deref(), boundary, "{kind}");
        }
        let odd = pieces_of(b"form-data; name*=UTF-8''%e2%82%ac; filename*=ISO-8859-1'en'%e9; x=\"a\\b\"z; y");
        let expected = [("name", "€"), ("filename", "é"), ("x", "a\\b")]
            .map(|(name, value)| Piece::Named(name.into(), value.into()));
        assert_eq!(odd[1..4], expected);
        assert_eq!(odd[4], Piece::Word("y".to_owned()));
    }
}
