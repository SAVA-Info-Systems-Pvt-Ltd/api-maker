//! Values as XML, the way the Node.js backend writes an answer as XML.
//!
//! It hands the answer to `js2xmlparser` (on `xmlcreate`) with these options : the document has a declaration,
//! characters XML does not allow are replaced, and the items of a list are elements named `_el` inside an
//! element named after the list. What the two libraries do with that is written here : how a value becomes
//! elements, attributes and text, how names and text are repaired and escaped, and how the document is laid out.
//!
//! The values are the ones JavaScript holds when the answer is written, not their JSON : a date prints as
//! `String(date)` does, an `ObjectId` is an object with the bytes of its `buffer`.

use bson::{Bson, Document};

use crate::js::date;
use crate::js::value::to_text;
use crate::json::array_index;

/// A value this writer does not print yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unsupported;

/// What stops a document.
enum Failure {
    /// See [`Unsupported`].
    Unsupported,
    /// `xmlcreate` refuses the document : a name is empty, an attribute is there twice.
    Refused,
}

/// The character a character XML does not allow is replaced with.
const REPLACEMENT: char = '\u{FFFD}';
/// What one step of indentation is.
const INDENT: &str = "    ";
/// The name of the items of a list.
const ITEM: &str = "_el";

#[derive(Debug, Default)]
struct Element {
    name: String,
    /// The attributes : the name as it was given, the name as it is written, and the text.
    attributes: Vec<(String, String, String)>,
    children: Vec<Node>,
}

#[derive(Debug)]
enum Node {
    Element(Element),
    Text(String),
}

/// The document `js2xmlparser.parse('root', value, options)` gives with the options of the Node.js backend.
/// A document `xmlcreate` refuses becomes the answer the backend writes then : an error saying so.
///
/// # Errors
///
/// [`Unsupported`] for a value of a kind which is not printed here yet.
pub fn write(value: &Bson) -> Result<String, Unsupported> {
    write_with(value, &date::to_string)
}

/// [`write`], with what prints a date : `String(date)` of JavaScript for a time in milliseconds since the
/// epoch, or nothing when it can not be said.
///
/// # Errors
///
/// See [`write`].
pub fn write_with(value: &Bson, date: Dates<'_>) -> Result<String, Unsupported> {
    match document(value, date) {
        Ok(text) => Ok(text),
        Err(Failure::Unsupported) => Err(Unsupported),
        Err(Failure::Refused) => {
            let error = bson::doc! {
                "success": false,
                "data": Bson::Null,
                "errors": [{ "message": "Error while generating xml." }],
            };
            document(&Bson::Document(error), date).map_err(|_| Unsupported)
        }
    }
}

/// What prints a date.
pub type Dates<'a> = &'a dyn Fn(i64) -> Option<String>;

fn document(value: &Bson, date: Dates<'_>) -> Result<String, Failure> {
    let mut root = Element { name: "root".to_owned(), ..Element::default() };
    parse_value("root", value, &mut root, date)?;
    let mut out = String::from("<?xml version='1.0'?>\n");
    print(&root, "", &mut out);
    Ok(out)
}

/// What JavaScript takes a value for when it is written.
enum Kind<'a> {
    Object(Vec<(&'a str, Shape<'a>)>),
    List(&'a [Bson]),
    Text(String),
}

/// A value of an object : one of the document, or one made here (the bytes of an `ObjectId`).
enum Shape<'a> {
    Value(&'a Bson),
    Text(String),
}

fn kind<'a>(value: &'a Bson, date: Dates<'_>) -> Result<Kind<'a>, Failure> {
    Ok(match value {
        Bson::Document(object) => {
            if is_buffer(object) {
                return Err(Failure::Unsupported);
            }
            Kind::Object(pairs(object))
        }
        Bson::Array(items) => Kind::List(items),
        // An `ObjectId` is an object with one property : its twelve bytes, which print as the text they are
        // when they are read as UTF-8.
        Bson::ObjectId(id) => {
            Kind::Object(vec![("buffer", Shape::Text(String::from_utf8_lossy(&id.bytes()).into_owned()))])
        }
        Bson::DateTime(moment) => Kind::Text(date(moment.timestamp_millis()).ok_or(Failure::Unsupported)?),
        Bson::String(_)
        | Bson::Int32(_)
        | Bson::Int64(_)
        | Bson::Double(_)
        | Bson::Boolean(_)
        | Bson::Null
        | Bson::Undefined => Kind::Text(to_text(value)),
        _ => return Err(Failure::Unsupported),
    })
}

/// The properties of an object in the order JavaScript lists them : the ones which are positions of a list
/// first, in ascending order, then the others as they were added.
fn pairs(object: &Document) -> Vec<(&str, Shape<'_>)> {
    let mut positions: Vec<(u32, &str, &Bson)> = Vec::new();
    let mut others: Vec<(&str, Shape<'_>)> = Vec::with_capacity(object.len());
    for (key, value) in object {
        match array_index(key) {
            Some(position) => positions.push((position, key.as_str(), value)),
            None => others.push((key.as_str(), Shape::Value(value))),
        }
    }
    positions.sort_by_key(|(position, _, _)| *position);
    let mut ordered: Vec<(&str, Shape<'_>)> =
        positions.into_iter().map(|(_, key, value)| (key, Shape::Value(value))).collect();
    ordered.extend(others);
    ordered
}

/// A `Buffer` as the readers of the SQL databases hand it over : `{ type: 'Buffer', data: [...] }`. JavaScript
/// holds the bytes themselves at this point, which print differently.
fn is_buffer(object: &Document) -> bool {
    object.len() == 2
        && object.get_str("type").ok() == Some("Buffer")
        && matches!(object.get("data"), Some(Bson::Array(_)))
}

/// `String(value)` for a value which is written as a text : the value of an attribute, the name an element is
/// renamed to.
fn stringify(shape: &Shape<'_>, date: Dates<'_>) -> Result<String, Failure> {
    match shape {
        Shape::Text(text) => Ok(text.clone()),
        Shape::Value(value) => text_of(value, date),
    }
}

/// `String(value)` : a date prints as a date does, a list prints its items between commas (nothing for `null`
/// and `undefined`), an object prints as `[object Object]`.
fn text_of(value: &Bson, date: Dates<'_>) -> Result<String, Failure> {
    match value {
        Bson::DateTime(moment) => date(moment.timestamp_millis()).ok_or(Failure::Unsupported),
        Bson::Document(object) if is_buffer(object) => Err(Failure::Unsupported),
        Bson::Binary(_) | Bson::RegularExpression(_) | Bson::Decimal128(_) | Bson::Timestamp(_) => {
            Err(Failure::Unsupported)
        }
        Bson::Array(items) => {
            let mut texts = Vec::with_capacity(items.len());
            for item in items {
                texts.push(match item {
                    Bson::Null | Bson::Undefined => String::new(),
                    item => text_of(item, date)?,
                });
            }
            Ok(texts.join(","))
        }
        value => Ok(to_text(value)),
    }
}

/// `[object Object]` : a plain object, or an instance of a class such as an `ObjectId`.
fn is_object(shape: &Shape<'_>) -> bool {
    matches!(shape, Shape::Value(Bson::Document(_) | Bson::ObjectId(_)))
}

fn parse_value(key: &str, value: &Bson, element: &mut Element, date: Dates<'_>) -> Result<(), Failure> {
    match kind(value, date)? {
        Kind::Object(entries) => {
            for (name, shape) in &entries {
                parse_entry(name, shape, element, date)?;
            }
        }
        Kind::List(items) => parse_list(key, items, element, date)?,
        Kind::Text(text) => element.children.push(Node::Text(fix_text(&text))),
    }
    Ok(())
}

fn parse_shape(key: &str, shape: &Shape<'_>, element: &mut Element, date: Dates<'_>) -> Result<(), Failure> {
    match shape {
        Shape::Value(value) => parse_value(key, value, element, date),
        Shape::Text(text) => {
            element.children.push(Node::Text(fix_text(text)));
            Ok(())
        }
    }
}

/// One property of an object : an element of its name, unless the name says something else (`=` renames the
/// element it is in, `@...` holds attributes, `#...` is text of the element it is in).
fn parse_entry(key: &str, shape: &Shape<'_>, parent: &mut Element, date: Dates<'_>) -> Result<(), Failure> {
    if key == "=" {
        parent.name = fix_name(&stringify(shape, date)?)?;
        return Ok(());
    }
    if key.starts_with('@') && is_object(shape) {
        let attributes = match shape {
            Shape::Value(value) => match kind(value, date)? {
                Kind::Object(entries) => entries,
                _ => Vec::new(),
            },
            Shape::Text(_) => Vec::new(),
        };
        for (name, value) in &attributes {
            if parent.attributes.iter().any(|(given, _, _)| given == name) {
                return Err(Failure::Refused);
            }
            let written = fix_name(name)?;
            parent.attributes.push(((*name).to_owned(), written, fix_text(&stringify(value, date)?)));
        }
        return Ok(());
    }
    if key.starts_with('#') || matches!(shape, Shape::Value(Bson::Array(_))) {
        return parse_shape(key, shape, parent, date);
    }
    let mut element = Element { name: fix_name(key)?, ..Element::default() };
    parse_shape(key, shape, &mut element, date)?;
    parent.children.push(Node::Element(element));
    Ok(())
}

/// A list : an element of its name, with one element `_el` for every item. A list in a list is an element
/// `_el` with its own items.
fn parse_list(key: &str, items: &[Bson], parent: &mut Element, date: Dates<'_>) -> Result<(), Failure> {
    let mut list = Element { name: fix_name(key)?, ..Element::default() };
    for item in items {
        if matches!(item, Bson::Array(_)) {
            parse_value(ITEM, item, &mut list, date)?;
        } else {
            let mut element = Element { name: ITEM.to_owned(), ..Element::default() };
            parse_value(ITEM, item, &mut element, date)?;
            list.children.push(Node::Element(element));
        }
    }
    parent.children.push(Node::Element(list));
    Ok(())
}

/// A text with the characters XML does not allow replaced (`fixChar`).
fn fix_text(text: &str) -> String {
    text.chars()
        .map(|letter| match letter {
            '\t' | '\n' | '\r' | '\u{20}'..='\u{D7FF}' | '\u{E000}'..='\u{FFFD}' | '\u{10000}'..='\u{10FFFF}' => letter,
            _ => REPLACEMENT,
        })
        .collect()
}

fn starts_a_name(letter: char) -> bool {
    matches!(letter,
        ':' | '_' | 'A'..='Z' | 'a'..='z'
        | '\u{C0}'..='\u{D6}' | '\u{D8}'..='\u{F6}' | '\u{F8}'..='\u{2FF}' | '\u{370}'..='\u{37D}'
        | '\u{37F}'..='\u{1FFF}' | '\u{200C}'..='\u{200D}' | '\u{2070}'..='\u{218F}' | '\u{2C00}'..='\u{2FEF}'
        | '\u{3001}'..='\u{D7FF}' | '\u{F900}'..='\u{FDCF}' | '\u{FDF0}'..='\u{FFFD}' | '\u{10000}'..='\u{EFFFF}')
}

fn continues_a_name(letter: char) -> bool {
    starts_a_name(letter)
        || matches!(letter, '-' | '.' | '\u{B7}' | '0'..='9' | '\u{300}'..='\u{36F}' | '\u{203F}'..='\u{2040}')
}

/// A name with the characters a name of XML does not allow replaced (`fixName`). A name of nothing is refused.
fn fix_name(name: &str) -> Result<String, Failure> {
    if name.is_empty() {
        return Err(Failure::Refused);
    }
    let mut fixed = String::with_capacity(name.len());
    for (position, letter) in name.chars().enumerate() {
        let allowed = if position == 0 { starts_a_name(letter) } else { continues_a_name(letter) };
        if allowed {
            fixed.push(letter);
        } else {
            fixed.push(REPLACEMENT);
            // A character beyond the planes names may use is two units for JavaScript : two replacements.
            if letter > '\u{FFFF}' {
                fixed.push(REPLACEMENT);
            }
        }
    }
    Ok(fixed)
}

fn escape_text(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace("]]>", "]]&gt;")
}

fn escape_attribute(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('\'', "&apos;")
}

/// Writes an element (`toStringWithIndent`) : text stays on the line of its element, elements get lines of
/// their own.
fn print(element: &Element, indent: &str, out: &mut String) {
    out.push('<');
    out.push_str(&element.name);
    for (_, name, text) in &element.attributes {
        out.push(' ');
        out.push_str(name);
        out.push_str("='");
        out.push_str(&escape_attribute(text));
        out.push('\'');
    }
    if element.children.is_empty() {
        out.push_str("/>");
        return;
    }
    let only_text = element.children.iter().all(|node| matches!(node, Node::Text(_)));
    let deeper = format!("{indent}{INDENT}");
    let mut inside = String::new();
    for (position, node) in element.children.iter().enumerate() {
        let mut written = String::new();
        match node {
            Node::Element(child) => print(child, &deeper, &mut written),
            Node::Text(text) => {
                written = escape_text(text);
                if written.is_empty() {
                    continue;
                }
            }
        }
        let after_text =
            position > 0 && matches!(node, Node::Text(_)) && matches!(element.children[position - 1], Node::Text(_));
        if !only_text && !after_text {
            inside.push('\n');
            inside.push_str(&deeper);
        }
        inside.push_str(&written);
    }
    if !only_text {
        inside.push('\n');
        inside.push_str(indent);
    }
    if inside.is_empty() {
        out.push_str("/>");
    } else {
        out.push('>');
        out.push_str(&inside);
        out.push_str("</");
        out.push_str(&element.name);
        out.push('>');
    }
}

#[cfg(test)]
mod tests {
    use bson::{bson, oid::ObjectId};

    use super::*;

    fn xml(value: &Bson) -> String {
        write(value).unwrap_or_else(|_| panic!("a document"))
    }

    #[test]
    fn an_answer_becomes_a_document() {
        let answer = bson!({
            "success": true,
            "statusCode": 200,
            "data": [{ "id": 1, "name": "a <b> & c", "tags": ["x", "y"], "none": null, "empty": "" }],
        });
        assert_eq!(
            xml(&answer),
            "<?xml version='1.0'?>\n<root>\n    <success>true</success>\n    <statusCode>200</statusCode>\n    <data>\n        <_el>\n            <id>1</id>\n            <name>a &lt;b> &amp; c</name>\n            <tags>\n                <_el>x</_el>\n                <_el>y</_el>\n            </tags>\n            <none>null</none>\n            <empty/>\n        </_el>\n    </data>\n</root>"
        );
    }

    #[test]
    fn lists_in_lists_and_empty_things() {
        assert_eq!(xml(&bson!({})), "<?xml version='1.0'?>\n<root/>");
        assert_eq!(xml(&bson!({ "a": [] })), "<?xml version='1.0'?>\n<root>\n    <a/>\n</root>");
        assert_eq!(xml(&bson!({ "a": {} })), "<?xml version='1.0'?>\n<root>\n    <a/>\n</root>");
        assert_eq!(
            xml(&bson!({ "a": [[1, 2], 3] })),
            "<?xml version='1.0'?>\n<root>\n    <a>\n        <_el>\n            <_el>1</_el>\n            <_el>2</_el>\n        </_el>\n        <_el>3</_el>\n    </a>\n</root>"
        );
    }

    #[test]
    fn names_and_text_are_repaired() {
        assert_eq!(
            xml(&bson!({ "first name": "a\u{1}b", "1st": true, "x-y.z": 1.5 })),
            "<?xml version='1.0'?>\n<root>\n    <first\u{FFFD}name>a\u{FFFD}b</first\u{FFFD}name>\n    <\u{FFFD}st>true</\u{FFFD}st>\n    <x-y.z>1.5</x-y.z>\n</root>"
        );
        // A name of nothing can not be written : the answer says so.
        assert!(xml(&bson!({ "": 1 })).contains("<message>Error while generating xml.</message>"));
    }

    #[test]
    fn keys_with_a_meaning() {
        assert_eq!(
            xml(&bson!({ "row": { "@": { "id": 5, "note": "it's" }, "#": "text", "=": "item" } })),
            "<?xml version='1.0'?>\n<root>\n    <item id='5' note='it&apos;s'>text</item>\n</root>"
        );
        assert_eq!(xml(&bson!({ "@x": 5 })), "<?xml version='1.0'?>\n<root>\n    <\u{FFFD}x>5</\u{FFFD}x>\n</root>");
    }

    #[test]
    fn positions_come_first_and_ids_are_their_bytes() {
        assert_eq!(
            xml(&bson!({ "b": 1, "10": 2, "2": 3 })),
            "<?xml version='1.0'?>\n<root>\n    <\u{FFFD}>3</\u{FFFD}>\n    <\u{FFFD}0>2</\u{FFFD}0>\n    <b>1</b>\n</root>"
        );
        let id = ObjectId::from_bytes(*b"abcdefghijkl");
        assert_eq!(
            xml(&bson!({ "_id": id })),
            "<?xml version='1.0'?>\n<root>\n    <_id>\n        <buffer>abcdefghijkl</buffer>\n    </_id>\n</root>"
        );
        assert_eq!(write(&bson!({ "bytes": { "type": "Buffer", "data": [1, 2] } })), Err(Unsupported));
    }
}
