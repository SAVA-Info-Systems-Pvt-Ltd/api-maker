//! XML, as much of it as SAML needs : elements, attributes, namespaces, text, CDATA, processing instructions ; the
//! comments are dropped. A document type declaration is refused : no entity of its own, no external one, nothing a
//! document could make the parser fetch or grow.
//!
//! And its canonical forms (Canonical XML 1.0 and Exclusive XML Canonicalization 1.0, both without comments), which
//! XML signatures sign.

use std::collections::BTreeMap;
use std::sync::Arc;

/// The namespace of the `xml` prefix.
pub const XML_NAMESPACE: &str = "http://www.w3.org/XML/1998/namespace";
/// The most levels of elements in a document.
const MOST_DEPTH: usize = 128;

/// An element.
#[derive(Debug, Clone, PartialEq)]
pub struct Element {
    /// Its prefix (`saml`), empty for none.
    pub prefix: String,
    /// Its local name (`Assertion`).
    pub local: String,
    /// Its namespace, empty for none.
    pub namespace: String,
    /// Its attributes (namespace declarations aside), in the order they were written.
    pub attributes: Vec<Attribute>,
    /// The namespaces in scope here : prefix (empty for the default) to namespace.
    pub scope: Arc<BTreeMap<String, String>>,
    /// What it holds.
    pub children: Vec<Node>,
}

/// An attribute.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attribute {
    /// Its prefix, empty for none.
    pub prefix: String,
    /// Its local name.
    pub local: String,
    /// Its namespace, empty for none.
    pub namespace: String,
    /// Its value, its references replaced.
    pub value: String,
}

/// What an element holds.
#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    /// An element.
    Element(Element),
    /// Text (and CDATA).
    Text(String),
    /// A processing instruction : its target and its data.
    Instruction(String, String),
}

/// Why a document was refused.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("XML is malformed: {0}")]
pub struct Malformed(pub String);

fn malformed(why: impl Into<String>) -> Malformed {
    Malformed(why.into())
}

impl Element {
    /// The name as written (`saml:Assertion`).
    #[must_use]
    pub fn qualified(&self) -> String {
        if self.prefix.is_empty() { self.local.clone() } else { format!("{}:{}", self.prefix, self.local) }
    }

    /// Whether it is this element of this namespace.
    #[must_use]
    pub fn is(&self, namespace: &str, local: &str) -> bool {
        self.namespace == namespace && self.local == local
    }

    /// The value of an attribute without a namespace.
    #[must_use]
    pub fn attribute(&self, local: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|attribute| attribute.namespace.is_empty() && attribute.local == local)
            .map(|attribute| attribute.value.as_str())
    }

    /// The elements it holds.
    pub fn elements(&self) -> impl Iterator<Item = &Self> {
        self.children.iter().filter_map(|node| match node {
            Node::Element(element) => Some(element),
            _ => None,
        })
    }

    /// The elements it holds of a name.
    pub fn children_named<'a>(&'a self, namespace: &'a str, local: &'a str) -> impl Iterator<Item = &'a Self> {
        self.elements().filter(move |element| element.is(namespace, local))
    }

    /// The first element it holds of a name.
    #[must_use]
    pub fn child(&self, namespace: &str, local: &str) -> Option<&Self> {
        self.elements().find(|element| element.is(namespace, local))
    }

    /// Its text : the text it holds, and the text of what it holds.
    #[must_use]
    pub fn text(&self) -> String {
        let mut out = String::new();
        for node in &self.children {
            match node {
                Node::Text(text) => out.push_str(text),
                Node::Element(element) => out.push_str(&element.text()),
                Node::Instruction(..) => {}
            }
        }
        out
    }

    /// Every element it holds, at any depth, itself first.
    #[must_use]
    pub fn descendants(&self) -> Vec<&Self> {
        let mut found = vec![self];
        let mut at = 0;
        while at < found.len() {
            let current = found[at];
            found.extend(current.elements());
            at += 1;
        }
        found
    }
}

/// Reads a document : its element.
///
/// # Errors
///
/// What is not well-formed XML, a document type declaration, a prefix nobody declared.
pub fn parse(text: &str) -> Result<Element, Malformed> {
    let normalized = text.trim_start_matches('\u{feff}').replace("\r\n", "\n").replace('\r', "\n");
    let mut parser = Parser { text: &normalized, at: 0 };
    parser.misc()?;
    if !parser.rest().starts_with('<') {
        return Err(malformed("no element"));
    }
    let mut scope = BTreeMap::new();
    scope.insert("xml".to_owned(), XML_NAMESPACE.to_owned());
    let root = parser.element(&Arc::new(scope), 0)?;
    parser.misc()?;
    if parser.at != parser.text.len() {
        return Err(malformed("content after the element"));
    }
    Ok(root)
}

struct Parser<'a> {
    text: &'a str,
    at: usize,
}

fn is_name_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_' || c == ':' || !c.is_ascii()
}

fn is_name_char(c: char) -> bool {
    is_name_start(c) || c.is_ascii_digit() || c == '-' || c == '.'
}

impl Parser<'_> {
    fn rest(&self) -> &str {
        &self.text[self.at..]
    }

    fn skip_spaces(&mut self) -> bool {
        let before = self.at;
        let rest = self.rest();
        let trimmed = rest.trim_start_matches([' ', '\t', '\n']);
        self.at += rest.len() - trimmed.len();
        self.at > before
    }

    fn expect(&mut self, what: &str) -> Result<(), Malformed> {
        if self.rest().starts_with(what) {
            self.at += what.len();
            Ok(())
        } else {
            Err(malformed(format!("{what} expected at {}", self.at)))
        }
    }

    fn until(&mut self, end: &str) -> Result<&str, Malformed> {
        let rest = &self.text[self.at..];
        let found = rest.find(end).ok_or_else(|| malformed(format!("{end} not found")))?;
        self.at += found + end.len();
        Ok(&rest[..found])
    }

    /// What may come before and after the element : spaces, comments, instructions. A DTD is refused.
    fn misc(&mut self) -> Result<(), Malformed> {
        loop {
            self.skip_spaces();
            let rest = self.rest();
            if rest.starts_with("<?") {
                self.at += 2;
                self.until("?>")?;
            } else if rest.starts_with("<!--") {
                self.at += 4;
                self.until("-->")?;
            } else if rest.starts_with("<!") {
                return Err(malformed("a document type declaration is not allowed"));
            } else {
                return Ok(());
            }
        }
    }

    fn name(&mut self) -> Result<String, Malformed> {
        let rest = self.rest();
        let mut chars = rest.char_indices();
        match chars.next() {
            Some((_, first)) if is_name_start(first) => {}
            _ => return Err(malformed(format!("a name expected at {}", self.at))),
        }
        let end = chars.find(|(_, c)| !is_name_char(*c)).map_or(rest.len(), |(index, _)| index);
        let name = rest[..end].to_owned();
        self.at += end;
        Ok(name)
    }

    /// Text with its references replaced (`&lt;`, `&#10;`…).
    fn references(raw: &str) -> Result<String, Malformed> {
        if !raw.contains('&') {
            return Ok(raw.to_owned());
        }
        let mut out = String::with_capacity(raw.len());
        let mut rest = raw;
        while let Some(start) = rest.find('&') {
            out.push_str(&rest[..start]);
            let after = &rest[start + 1..];
            let end = after.find(';').ok_or_else(|| malformed("a reference without ;"))?;
            let name = &after[..end];
            let replaced = match name {
                "lt" => '<',
                "gt" => '>',
                "amp" => '&',
                "apos" => '\'',
                "quot" => '"',
                _ => {
                    let number = if let Some(hex) = name.strip_prefix("#x") {
                        u32::from_str_radix(hex, 16).ok()
                    } else if let Some(decimal) = name.strip_prefix('#') {
                        decimal.parse::<u32>().ok()
                    } else {
                        return Err(malformed(format!("the entity {name} is not known")));
                    };
                    number
                        .and_then(char::from_u32)
                        .filter(|c| *c != '\0')
                        .ok_or_else(|| malformed(format!("the reference {name} is no character")))?
                }
            };
            out.push(replaced);
            rest = &after[end + 1..];
        }
        out.push_str(rest);
        Ok(out)
    }

    fn element(&mut self, parent_scope: &Arc<BTreeMap<String, String>>, depth: usize) -> Result<Element, Malformed> {
        if depth > MOST_DEPTH {
            return Err(malformed("too deep"));
        }
        self.expect("<")?;
        let qualified = self.name()?;
        let mut raw: Vec<(String, String)> = Vec::new();
        let empty = loop {
            let spaced = self.skip_spaces();
            let rest = self.rest();
            if rest.starts_with("/>") {
                self.at += 2;
                break true;
            }
            if rest.starts_with('>') {
                self.at += 1;
                break false;
            }
            if !spaced {
                return Err(malformed(format!("a space expected before an attribute at {}", self.at)));
            }
            let name = self.name()?;
            self.skip_spaces();
            self.expect("=")?;
            self.skip_spaces();
            let quote = self
                .rest()
                .chars()
                .next()
                .filter(|c| *c == '"' || *c == '\'')
                .ok_or_else(|| malformed(format!("a quoted value expected at {}", self.at)))?;
            self.at += 1;
            let value = self.until(&quote.to_string())?;
            if value.contains('<') {
                return Err(malformed("< in an attribute value"));
            }
            // Attribute values are normalized : the white space characters written as they are become spaces.
            let value = Self::references(&value.replace(['\t', '\n'], " "))?;
            if raw.iter().any(|(found, _)| *found == name) {
                return Err(malformed(format!("the attribute {name} is written twice")));
            }
            raw.push((name, value));
        };
        // The namespaces it declares.
        let mut scope: Option<BTreeMap<String, String>> = None;
        for (name, value) in &raw {
            let prefix = if name == "xmlns" {
                String::new()
            } else if let Some(prefix) = name.strip_prefix("xmlns:") {
                if value.is_empty() {
                    return Err(malformed(format!("the prefix {prefix} is undeclared to nothing")));
                }
                if prefix == "xml" || prefix == "xmlns" {
                    continue;
                }
                prefix.to_owned()
            } else {
                continue;
            };
            scope.get_or_insert_with(|| (**parent_scope).clone()).insert(prefix, value.clone());
        }
        let scope = scope.map_or_else(|| Arc::clone(parent_scope), Arc::new);
        let (prefix, local) = split(&qualified);
        let namespace = scope.get(prefix).cloned().unwrap_or_default();
        if !prefix.is_empty() && namespace.is_empty() {
            return Err(malformed(format!("the prefix {prefix} is not declared")));
        }
        let mut attributes = Vec::new();
        for (name, value) in raw {
            if name == "xmlns" || name.starts_with("xmlns:") {
                continue;
            }
            let (prefix, local) = split(&name);
            let namespace = if prefix.is_empty() {
                String::new()
            } else {
                scope.get(prefix).cloned().ok_or_else(|| malformed(format!("the prefix {prefix} is not declared")))?
            };
            if attributes.iter().any(|found: &Attribute| found.namespace == namespace && found.local == local) {
                return Err(malformed(format!("the attribute {local} is written twice")));
            }
            attributes.push(Attribute { prefix: prefix.to_owned(), local: local.to_owned(), namespace, value });
        }
        let mut element = Element {
            prefix: prefix.to_owned(),
            local: local.to_owned(),
            namespace,
            attributes,
            scope: Arc::clone(&scope),
            children: Vec::new(),
        };
        if empty {
            return Ok(element);
        }
        loop {
            let rest = self.rest();
            if rest.is_empty() {
                return Err(malformed(format!("{qualified} is not closed")));
            }
            if rest.starts_with("</") {
                self.at += 2;
                let closing = self.name()?;
                if closing != qualified {
                    return Err(malformed(format!("{qualified} is closed by {closing}")));
                }
                self.skip_spaces();
                self.expect(">")?;
                return Ok(element);
            }
            if rest.starts_with("<!--") {
                self.at += 4;
                self.until("-->")?;
            } else if rest.starts_with("<![CDATA[") {
                self.at += 9;
                let text = self.until("]]>")?.to_owned();
                push_text(&mut element.children, &text);
            } else if rest.starts_with("<?") {
                self.at += 2;
                let body = self.until("?>")?;
                let (target, data) = body.split_once([' ', '\t', '\n']).unwrap_or((body, ""));
                element.children.push(Node::Instruction(target.to_owned(), data.trim_start().to_owned()));
            } else if rest.starts_with("<!") {
                return Err(malformed("a declaration inside an element"));
            } else if rest.starts_with('<') {
                let child = self.element(&scope, depth + 1)?;
                element.children.push(Node::Element(child));
            } else {
                let end = rest.find('<').unwrap_or(rest.len());
                let text = Self::references(&rest[..end])?;
                self.at += end;
                push_text(&mut element.children, &text);
            }
        }
    }
}

/// Text after text is one text.
fn push_text(children: &mut Vec<Node>, text: &str) {
    if text.is_empty() {
        return;
    }
    if let Some(Node::Text(last)) = children.last_mut() {
        last.push_str(text);
    } else {
        children.push(Node::Text(text.to_owned()));
    }
}

fn split(qualified: &str) -> (&str, &str) {
    qualified.split_once(':').unwrap_or(("", qualified))
}

/// How a document is made canonical.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Canonical {
    /// Canonical XML 1.0 : every namespace in scope is written where it starts.
    Inclusive,
    /// Exclusive XML Canonicalization 1.0 : a namespace is written where it is used, and the prefixes listed where
    /// they are in scope (`InclusiveNamespaces PrefixList`, `#default` for the default one).
    Exclusive(Vec<String>),
}

fn escape_text(text: &str, out: &mut String) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\r' => out.push_str("&#xD;"),
            other => out.push(other),
        }
    }
}

fn escape_attribute(value: &str, out: &mut String) {
    for c in value.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '"' => out.push_str("&quot;"),
            '\t' => out.push_str("&#x9;"),
            '\n' => out.push_str("&#xA;"),
            '\r' => out.push_str("&#xD;"),
            other => out.push(other),
        }
    }
}

/// The canonical form of an element and what it holds, `skipped` left out (the signature an enveloped signature
/// transform takes away).
#[must_use]
pub fn canonical(element: &Element, method: &Canonical, skipped: Option<&Element>) -> String {
    let mut out = String::new();
    let rendered = BTreeMap::new();
    write(element, method, skipped, &rendered, None, &mut out);
    out
}

fn write(
    element: &Element,
    method: &Canonical,
    skipped: Option<&Element>,
    rendered: &BTreeMap<String, String>,
    parent_scope: Option<&BTreeMap<String, String>>,
    out: &mut String,
) {
    // The namespaces to write here.
    let mut declared: BTreeMap<String, String> = BTreeMap::new();
    match method {
        Canonical::Inclusive => {
            for (prefix, namespace) in element.scope.iter() {
                if prefix == "xml" {
                    continue;
                }
                let before = parent_scope.and_then(|scope| scope.get(prefix));
                if before != Some(namespace) && !(prefix.is_empty() && namespace.is_empty() && before.is_none()) {
                    declared.insert(prefix.clone(), namespace.clone());
                }
            }
        }
        Canonical::Exclusive(listed) => {
            let mut used: BTreeMap<String, String> = BTreeMap::new();
            used.insert(element.prefix.clone(), element.namespace.clone());
            for attribute in &element.attributes {
                if !attribute.prefix.is_empty() && attribute.prefix != "xml" {
                    used.insert(attribute.prefix.clone(), attribute.namespace.clone());
                }
            }
            for prefix in listed {
                let prefix = if prefix == "#default" { "" } else { prefix.as_str() };
                if let Some(namespace) = element.scope.get(prefix)
                    && prefix != "xml"
                {
                    used.insert(prefix.to_owned(), namespace.clone());
                }
            }
            for (prefix, namespace) in used {
                if prefix.is_empty() && namespace.is_empty() {
                    // `xmlns=""` only undoes a default namespace an ancestor wrote.
                    if rendered.get("").is_some_and(|before| !before.is_empty()) {
                        declared.insert(prefix, namespace);
                    }
                } else if rendered.get(&prefix) != Some(&namespace) {
                    declared.insert(prefix, namespace);
                }
            }
        }
    }
    let qualified = element.qualified();
    out.push('<');
    out.push_str(&qualified);
    // The default namespace first, then by prefix (the map's order).
    for (prefix, namespace) in &declared {
        if prefix.is_empty() {
            out.push_str(" xmlns=\"");
        } else {
            out.push_str(" xmlns:");
            out.push_str(prefix);
            out.push_str("=\"");
        }
        escape_attribute(namespace, out);
        out.push('"');
    }
    let mut attributes: Vec<&Attribute> = element.attributes.iter().collect();
    attributes.sort_by(|one, other| (&one.namespace, &one.local).cmp(&(&other.namespace, &other.local)));
    for attribute in attributes {
        out.push(' ');
        if !attribute.prefix.is_empty() {
            out.push_str(&attribute.prefix);
            out.push(':');
        }
        out.push_str(&attribute.local);
        out.push_str("=\"");
        escape_attribute(&attribute.value, out);
        out.push('"');
    }
    out.push('>');
    let mut now_rendered = rendered.clone();
    now_rendered.extend(declared);
    for node in &element.children {
        match node {
            Node::Text(text) => escape_text(text, out),
            Node::Instruction(target, data) => {
                out.push_str("<?");
                out.push_str(target);
                if !data.is_empty() {
                    out.push(' ');
                    out.push_str(data);
                }
                out.push_str("?>");
            }
            Node::Element(child) => {
                if skipped.is_some_and(|skipped| std::ptr::eq(skipped, child)) {
                    continue;
                }
                write(child, method, skipped, &now_rendered, Some(&element.scope), out);
            }
        }
    }
    out.push_str("</");
    out.push_str(&qualified);
    out.push('>');
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_document_is_read_with_its_namespaces() {
        let root = parse(
            "<?xml version=\"1.0\"?>\r\n<!-- a comment -->\n<a:Root xmlns:a=\"urn:a\" xmlns=\"urn:d\" id='1'>\
             <Child a:x=\"1 &amp; 2\" y=\"&#x41;&#66;\tz\">te<!-- gone -->xt<![CDATA[<raw>]]></Child><a:Empty/></a:Root>",
        )
        .unwrap();
        assert!(root.is("urn:a", "Root"));
        assert_eq!(root.attribute("id"), Some("1"));
        let child = root.child("urn:d", "Child").unwrap();
        assert_eq!(child.attributes[0].namespace, "urn:a");
        assert_eq!(child.attributes[0].value, "1 & 2");
        assert_eq!(child.attribute("y"), Some("AB z"), "a tab written as it is becomes a space");
        assert_eq!(child.text(), "text<raw>");
        assert_eq!(root.descendants().len(), 3);
    }

    #[test]
    fn what_is_not_well_formed_or_dangerous_is_refused() {
        for (text, why) in [
            ("<!DOCTYPE r [<!ENTITY x \"y\">]><r>&x;</r>", "document type"),
            ("<r>&x;</r>", "not known"),
            ("<r><a></r>", "closed by"),
            ("<r a='1' a='2'/>", "twice"),
            ("<p:r/>", "not declared"),
            ("<r>", "not closed"),
            ("<r/><r/>", "content after"),
            ("<r a='<'/>", "< in an attribute"),
            ("<r xmlns:p=''/>", "undeclared"),
            ("<r><![CDATA[x</r>", "not found"),
        ] {
            let error = parse(text).unwrap_err();
            assert!(error.0.contains(why), "{text}: {error}");
        }
        let deep = format!("{}{}", "<a>".repeat(200), "</a>".repeat(200));
        assert!(parse(&deep).unwrap_err().0.contains("too deep"));
    }

    /// The examples of Canonical XML 1.0 (section 3) which a SAML document may meet.
    #[test]
    fn the_canonical_form_is_the_one_of_the_recommendation() {
        // 3.2 : white space in content is kept ; empty elements are written with their end tag.
        let doc = parse("<doc>\n   <clean>   </clean>\n   <dirty>   A   B   </dirty>\n   <mixed>\n      A\n      <clean>   </clean>\n      B\n      <dirty>   A   B   </dirty>\n      C\n   </mixed>\n</doc>").unwrap();
        assert_eq!(
            canonical(&doc, &Canonical::Inclusive, None),
            "<doc>\n   <clean>   </clean>\n   <dirty>   A   B   </dirty>\n   <mixed>\n      A\n      <clean>   </clean>\n      B\n      <dirty>   A   B   </dirty>\n      C\n   </mixed>\n</doc>"
        );
        // 3.3 : attributes sorted, namespaces first, values with double quotes, empty elements ended.
        let doc = parse(
            "<doc>\n   <e1   />\n   <e2   ></e2>\n   <e3   name = \"elem3\"   id=\"elem3\"   />\n   <e4   name=\"elem4\"   id=\"elem4\"   ></e4>\n   <e5 a:attr=\"out\" b:attr=\"sorted\" attr2=\"all\" attr=\"I'm\"\n      xmlns:b=\"http://www.ietf.org\"\n      xmlns:a=\"http://www.w3.org\"\n      xmlns=\"http://example.org\"/>\n   <e6 xmlns=\"\" xmlns:a=\"http://www.w3.org\">\n      <e7 xmlns=\"http://www.ietf.org\">\n         <e8 xmlns=\"\" xmlns:a=\"http://www.w3.org\">\n            <e9 xmlns=\"\" xmlns:a=\"http://www.ietf.org\"/>\n         </e8>\n      </e7>\n   </e6>\n</doc>",
        )
        .unwrap();
        assert_eq!(
            canonical(&doc, &Canonical::Inclusive, None),
            "<doc>\n   <e1></e1>\n   <e2></e2>\n   <e3 id=\"elem3\" name=\"elem3\"></e3>\n   <e4 id=\"elem4\" name=\"elem4\"></e4>\n   <e5 xmlns=\"http://example.org\" xmlns:a=\"http://www.w3.org\" xmlns:b=\"http://www.ietf.org\" attr=\"I'm\" attr2=\"all\" b:attr=\"sorted\" a:attr=\"out\"></e5>\n   <e6 xmlns:a=\"http://www.w3.org\">\n      <e7 xmlns=\"http://www.ietf.org\">\n         <e8 xmlns=\"\">\n            <e9 xmlns:a=\"http://www.ietf.org\"></e9>\n         </e8>\n      </e7>\n   </e6>\n</doc>"
        );
        // 3.4 : character modifications.
        let doc = parse("<doc>\n   <text>First line&#x0d;&#10;Second line</text>\n   <value>&#x32;</value>\n   <compute><![CDATA[value>\"0\" && value<\"10\" ?\"valid\":\"error\"]]></compute>\n   <compute expr='value>\"0\" &amp;&amp; value&lt;\"10\" ?\"valid\":\"error\"'>valid</compute>\n   <norm attr=' &apos;   &#x20;&#13;&#xa;&#9;   &apos; '/>\n</doc>").unwrap();
        assert_eq!(
            canonical(&doc, &Canonical::Inclusive, None),
            "<doc>\n   <text>First line&#xD;\nSecond line</text>\n   <value>2</value>\n   <compute>value&gt;\"0\" &amp;&amp; value&lt;\"10\" ?\"valid\":\"error\"</compute>\n   <compute expr=\"value>&quot;0&quot; &amp;&amp; value&lt;&quot;10&quot; ?&quot;valid&quot;:&quot;error&quot;\">valid</compute>\n   <norm attr=\" '    &#xD;&#xA;&#x9;   ' \"></norm>\n</doc>"
        );
    }

    /// The example of Exclusive XML Canonicalization (section 2.2) : an apex takes the namespaces it uses, and only
    /// those.
    #[test]
    fn the_exclusive_form_writes_only_the_namespaces_used() {
        let doc = parse(
            "<n0:local xmlns:n0=\"foo:bar\" xmlns:n3=\"ftp://example.org\"><n1:elem2 xmlns:n1=\"http://example.net\" xml:lang=\"en\"><n3:stuff xmlns:n3=\"ftp://example.org\"/></n1:elem2></n0:local>",
        )
        .unwrap();
        let elem2 = doc.elements().next().unwrap();
        assert_eq!(
            canonical(elem2, &Canonical::Exclusive(Vec::new()), None),
            "<n1:elem2 xmlns:n1=\"http://example.net\" xml:lang=\"en\"><n3:stuff xmlns:n3=\"ftp://example.org\"></n3:stuff></n1:elem2>"
        );
        assert_eq!(
            canonical(elem2, &Canonical::Inclusive, None),
            "<n1:elem2 xmlns:n0=\"foo:bar\" xmlns:n1=\"http://example.net\" xmlns:n3=\"ftp://example.org\" xml:lang=\"en\"><n3:stuff></n3:stuff></n1:elem2>"
        );
        // A prefix listed is written where it is in scope, used or not.
        assert_eq!(
            canonical(elem2, &Canonical::Exclusive(vec!["n0".to_owned()]), None),
            "<n1:elem2 xmlns:n0=\"foo:bar\" xmlns:n1=\"http://example.net\" xml:lang=\"en\"><n3:stuff xmlns:n3=\"ftp://example.org\"></n3:stuff></n1:elem2>"
        );
        // What is skipped is not written.
        let stuff = elem2.elements().next().unwrap();
        assert_eq!(
            canonical(elem2, &Canonical::Exclusive(Vec::new()), Some(stuff)),
            "<n1:elem2 xmlns:n1=\"http://example.net\" xml:lang=\"en\"></n1:elem2>"
        );
    }
}
