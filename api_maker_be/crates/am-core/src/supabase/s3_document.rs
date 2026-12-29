//! The documents of the S3 protocol : one element with others in it. What is answered is written as XML, or as JSON for who asks for
//! that and takes no XML ; what is sent is read of either.

use bytes::Bytes;
use serde_json::{Map, Value};

use super::Reply;
use super::storage::{Result, StorageError};
use crate::saml::xml::{Element, Node, parse};

/// The namespace of S3's answers.
const NAMESPACE: &str = "http://s3.amazonaws.com/doc/2006-03-01/";
/// The types of XML an answer goes out as.
const TYPES_OF_XML: [&str; 3] = ["application/xml", "text/xml", "text/html"];

/// What S3 answers.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Answer {
    /// The status.
    pub(super) status: u16,
    /// The headers.
    pub(super) headers: Vec<(String, String)>,
    /// The body.
    pub(super) body: Body,
}

/// The body of an answer.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) enum Body {
    /// None.
    #[default]
    Nothing,
    /// The bytes of a file.
    Bytes(Bytes),
    /// A document : the name of its element, and what is in it.
    Document(&'static str, Value),
}

impl Answer {
    /// An answer without a body.
    pub(super) fn empty(status: u16) -> Self {
        Self { status, ..Self::default() }
    }

    /// `200` with a document.
    pub(super) fn document(root: &'static str, inside: Value) -> Self {
        Self { status: 200, headers: Vec::new(), body: Body::Document(root, inside) }
    }

    /// The same with one more header ; one without a value is none.
    pub(super) fn with(mut self, name: &str, value: impl Into<String>) -> Self {
        let value = value.into();
        if !value.is_empty() {
            self.headers.push((name.to_owned(), value));
        }
        self
    }

    /// As it goes out to whoever asked with this method and this `Accept`.
    pub(super) fn reply(self, method: &str, accept: Option<&str>) -> Reply {
        let mut headers = self.headers;
        let body = match self.body {
            Body::Nothing => Bytes::new(),
            Body::Bytes(bytes) => bytes,
            Body::Document(root, inside) => {
                let (kind, text) = if takes_xml(accept) {
                    ("application/xml; charset=utf-8", xml_of(root, &inside))
                } else {
                    let whole = Value::Object(Map::from_iter([(root.to_owned(), inside)]));
                    ("application/json; charset=utf-8", whole.to_string())
                };
                headers.push(("content-type".to_owned(), kind.to_owned()));
                if method == "HEAD" {
                    headers.push(("content-length".to_owned(), text.len().to_string()));
                }
                Bytes::from(text)
            }
        };
        headers.push(("x-amz-request-id".to_owned(), uuid::Uuid::new_v4().simple().to_string()));
        Reply { status: self.status, headers, body: if method == "HEAD" { Bytes::new() } else { body } }
    }
}

/// Whether somebody takes XML : who says nothing does.
fn takes_xml(accept: Option<&str>) -> bool {
    let Some(accept) = accept else { return true };
    let ranges: Vec<(String, f32)> = accept
        .split(',')
        .map(|range| {
            let mut parts = range.split(';').map(str::trim);
            let kind = parts.next().unwrap_or_default().to_ascii_lowercase();
            let weight = parts.find_map(|part| part.strip_prefix("q=")).and_then(|weight| weight.parse().ok());
            (kind, weight.unwrap_or(1.0))
        })
        .collect();
    TYPES_OF_XML.iter().any(|kind| {
        let family = kind.split('/').next().unwrap_or_default();
        // The range which says it closest counts.
        [(*kind).to_owned(), format!("{family}/*"), "*/*".to_owned()]
            .iter()
            .find_map(|wanted| ranges.iter().find(|(range, _)| range == wanted))
            .is_some_and(|(_, weight)| *weight > 0.0)
    })
}

/// A document as XML. (An error has no namespace.)
fn xml_of(root: &str, inside: &Value) -> String {
    let namespace = if root == "Error" { String::new() } else { format!(" xmlns=\"{NAMESPACE}\"") };
    let mut out = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>".to_owned();
    write(&mut out, root, &namespace, inside);
    out
}

fn write(out: &mut String, name: &str, attributes: &str, value: &Value) {
    let mut inside = String::new();
    match value {
        // A list is its element again and again.
        Value::Array(items) => return items.iter().for_each(|item| write(out, name, attributes, item)),
        Value::Null => {}
        Value::Object(fields) => fields.iter().for_each(|(name, value)| write(&mut inside, name, "", value)),
        Value::String(text) => escape(&mut inside, text),
        other => inside = other.to_string(),
    }
    if inside.is_empty() {
        out.push_str(&format!("<{name}{attributes}/>"));
    } else {
        out.push_str(&format!("<{name}{attributes}>{inside}</{name}>"));
    }
}

/// A text of a document : what is a mark of XML is escaped, what XML has no letter for is `U+FFFD`.
fn escape(out: &mut String, text: &str) {
    for letter in text.chars() {
        match letter {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\r' => out.push_str("&#xD;"),
            '\t' | '\n' => out.push(letter),
            '\0'..='\u{1f}' | '\u{fffe}' | '\u{ffff}' => out.push('\u{fffd}'),
            _ => out.push(letter),
        }
    }
}

/// The document of a request as the object it describes, `lists` the names of elements which are lists. None : there is no
/// document. (XML which does not say that it is XML is read all the same, as boto3 sends it.)
///
/// # Errors
///
/// XML or JSON which is none.
pub(super) fn read(body: &[u8], kind: Option<&str>, lists: &[&str]) -> Result<Option<Value>> {
    let media = kind.map(|kind| kind.split(';').next().unwrap_or_default().trim().to_ascii_lowercase());
    let text = String::from_utf8_lossy(body);
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    match media.as_deref() {
        Some("application/json") if text.is_empty() => {
            let said = "Body cannot be empty when content-type is set to 'application/json'";
            Err(StorageError::new(400, "InvalidRequest", said, "InvalidRequest"))
        }
        Some("application/json") => serde_json::from_str(text).map(Some).map_err(|_| {
            let said = "Body is not valid JSON but content-type is set to 'application/json'";
            StorageError::new(400, "InvalidRequest", said, "InvalidRequest")
        }),
        Some("text/xml" | "application/xml") if text.is_empty() => Ok(Some(Value::Null)),
        Some("text/xml" | "application/xml") => read_xml(text, lists).map(Some),
        _ if text.trim_start().starts_with('<') => read_xml(text, lists).map(Some),
        _ => Ok(None),
    }
}

fn read_xml(text: &str, lists: &[&str]) -> Result<Value> {
    let root = parse(text).map_err(|error| {
        let said = format!("Invalid XML payload: {}", error.0);
        StorageError::new(400, "MalformedXML", said, "MalformedXML")
    })?;
    Ok(Value::Object(Map::from_iter([(root.qualified(), value_of(&root, lists))])))
}

/// An element as a value : its text, or an object of the elements in it.
fn value_of(element: &Element, lists: &[&str]) -> Value {
    let mut fields = Map::new();
    let mut text = String::new();
    for node in &element.children {
        match node {
            Node::Element(child) => {
                let (name, value) = (child.qualified(), value_of(child, lists));
                match fields.get_mut(&name) {
                    Some(Value::Array(values)) => values.push(value),
                    Some(one) => *one = Value::Array(vec![one.take(), value]),
                    None if lists.contains(&name.as_str()) => {
                        fields.insert(name, Value::Array(vec![value]));
                    }
                    None => {
                        fields.insert(name, value);
                    }
                }
            }
            Node::Text(piece) => text.push_str(piece),
            Node::Instruction(..) => {}
        }
    }
    if fields.is_empty() {
        return Value::String(text);
    }
    if !text.trim().is_empty() {
        fields.insert("_".to_owned(), Value::String(text));
    }
    Value::Object(fields)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_document_is_written_as_storage_writes_it() {
        let inside = json!({ "Name": "b", "Prefix": "", "Contents": [{ "Key": "a & \"b\" <c>\r" }, { "Key": "d" }], "IsTruncated": false, "MaxKeys": 2 });
        let head = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>";
        assert_eq!(
            xml_of("ListBucketResult", &inside),
            format!(
                "{head}<ListBucketResult xmlns=\"{NAMESPACE}\"><Name>b</Name><Prefix/><Contents><Key>a &amp; \"b\" &lt;c&gt;&#xD;</Key></Contents>\
                 <Contents><Key>d</Key></Contents><IsTruncated>false</IsTruncated><MaxKeys>2</MaxKeys></ListBucketResult>"
            )
        );
        assert_eq!(
            xml_of("Tagging", &json!({ "TagSet": null })),
            format!("{head}<Tagging xmlns=\"{NAMESPACE}\"><TagSet/></Tagging>")
        );
        assert_eq!(
            xml_of("VersioningConfiguration", &json!("")),
            format!("{head}<VersioningConfiguration xmlns=\"{NAMESPACE}\"/>")
        );
        assert_eq!(xml_of("Error", &json!({ "Code": "x" })), format!("{head}<Error><Code>x</Code></Error>"));
    }

    #[test]
    fn who_takes_no_xml_gets_json() {
        for (accept, xml) in [
            (None, true),
            (Some("*/*"), true),
            (Some("application/xml"), true),
            (Some("text/html, */*;q=0.1"), true),
            (Some("application/json"), false),
            (Some("application/json, text/*;q=0"), false),
            (Some("application/*"), true),
        ] {
            assert_eq!(takes_xml(accept), xml, "{accept:?}");
        }
        let answer = Answer::document("Tagging", json!({ "TagSet": null }));
        let reply = answer.clone().reply("GET", Some("application/json"));
        assert_eq!(&reply.body[..], b"{\"Tagging\":{\"TagSet\":null}}");
        let reply = answer.reply("HEAD", None);
        assert!(
            reply.body.is_empty() && reply.headers.contains(&("content-length".to_owned(), "131".to_owned())),
            "{reply:?}"
        );
    }

    #[test]
    fn a_document_which_is_sent_is_an_object() {
        let lists = ["Object"];
        let one = read(
            b"<Delete xmlns=\"x\">\n <Object><Key>a &amp; b</Key></Object>\n</Delete>",
            Some("application/xml"),
            &lists,
        );
        assert_eq!(one, Ok(Some(json!({ "Delete": { "Object": [{ "Key": "a & b" }] } }))));
        let two = read(b"<Delete><Quiet>true</Quiet><Object/><Object><Key>b</Key></Object></Delete>", None, &lists);
        assert_eq!(two, Ok(Some(json!({ "Delete": { "Quiet": "true", "Object": ["", { "Key": "b" }] } }))));
        assert_eq!(read(b"{\"a\":1}", Some("application/json"), &lists), Ok(Some(json!({ "a": 1 }))));
        assert_eq!(read(b"", Some("text/xml"), &lists), Ok(Some(Value::Null)));
        assert_eq!(read(b"", None, &lists), Ok(None));
        for (body, kind) in [("<a><b></a>", "text/xml"), ("<!DOCTYPE a><a/>", "text/xml"), ("", "application/json")] {
            assert!(read(body.as_bytes(), Some(kind), &lists).is_err(), "{body}");
        }
    }
}
