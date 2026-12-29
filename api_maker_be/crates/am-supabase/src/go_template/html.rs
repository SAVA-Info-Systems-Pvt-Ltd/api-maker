//! The place of a value in a page of HTML, and how it is written there (`html/template`) : in a text its signs are entities, in a
//! query of an address they are percent-encoded, in a style only plain values stay, in a script it is JSON.

use serde_json::Value;

/// Where a page is.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
enum Place {
    /// Between tags.
    #[default]
    Text,
    /// In a comment.
    Comment,
    /// In a tag, between attributes.
    Tag,
    /// In the name of an attribute.
    Name,
    /// After the name of an attribute, its value to come.
    Equals,
    /// In the value of an attribute : what stands around it.
    Value(Option<char>),
    /// In the content of a `script`, and the quote of the text it is in there.
    Script(Option<char>),
    /// In the content of a `style`.
    Style,
}

/// What the value of an attribute is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Attribute {
    #[default]
    Plain,
    Address,
    Style,
    Script,
}

/// A page, as far as it was written.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(super) struct Page {
    place: Place,
    /// The tag which is open.
    tag: String,
    /// The name of the attribute.
    name: String,
    attribute: Attribute,
    /// What of the value of an attribute, or of a `style`, was written.
    value: String,
    /// The last letters of a text, for what is told by several (`<!--`, `</style`).
    tail: String,
}

/// The attributes which hold an address.
const ADDRESSES: [&str; 14] = [
    "action",
    "archive",
    "background",
    "cite",
    "classid",
    "codebase",
    "data",
    "formaction",
    "href",
    "icon",
    "longdesc",
    "poster",
    "src",
    "usemap",
];

/// What an attribute of a name holds.
fn attribute_of(name: &str) -> Attribute {
    let name = name.to_ascii_lowercase();
    // (`data-href` and `xlink:href` are read as `href`.)
    let name = name.strip_prefix("data-").unwrap_or(&name);
    let name = name.split_once(':').map_or(name, |(space, local)| if space == "xmlns" { "href" } else { local });
    if name.starts_with("on") {
        Attribute::Script
    } else if name == "style" {
        Attribute::Style
    } else if ADDRESSES.contains(&name) || ["src", "uri", "url"].iter().any(|part| name.contains(part)) {
        Attribute::Address
    } else {
        Attribute::Plain
    }
}

impl Page {
    /// Goes on through what a template says itself.
    pub(super) fn pass(&mut self, text: &str) {
        for letter in text.chars() {
            self.step(letter);
        }
    }

    fn step(&mut self, letter: char) {
        let is_space = letter.is_ascii_whitespace();
        match self.place.clone() {
            Place::Text => {
                self.keep(letter);
                if self.tail.ends_with("<!--") {
                    self.go(Place::Comment);
                } else if letter.is_ascii_alphabetic() && matches!(self.opened(), Some("" | "/")) {
                    self.tag = self.tail.rsplit('<').next().unwrap_or_default().to_ascii_lowercase();
                    self.go(Place::Name);
                }
            }
            Place::Comment => {
                self.keep(letter);
                if self.tail.ends_with("-->") {
                    self.go(Place::Text);
                }
            }
            // (The name of the tag is read as the first name of all.)
            Place::Name if self.name.is_empty() && !self.tag.is_empty() && !self.tag.ends_with(' ') => match letter {
                '>' => self.close(),
                _ if is_space || letter == '/' => {
                    self.tag.push(' ');
                    self.place = Place::Tag;
                }
                _ => self.tag.push(letter.to_ascii_lowercase()),
            },
            Place::Tag => match letter {
                '>' => self.close(),
                _ if is_space || letter == '/' => {}
                '=' if !self.name.is_empty() => self.place = Place::Equals,
                _ => {
                    self.name = letter.to_string();
                    self.place = Place::Name;
                }
            },
            Place::Name => match letter {
                '>' => self.close(),
                '=' => self.place = Place::Equals,
                _ if is_space => self.place = Place::Tag,
                _ => self.name.push(letter),
            },
            Place::Equals => match letter {
                _ if is_space => {}
                '>' => self.close(),
                '"' | '\'' => self.open_value(Some(letter)),
                _ => {
                    self.open_value(None);
                    self.value.push(letter);
                }
            },
            Place::Value(quote) => match (quote, letter) {
                (Some(quote), letter) if quote == letter => self.end_value(),
                (None, '>') => self.close(),
                (None, letter) if letter.is_ascii_whitespace() => self.end_value(),
                _ => self.value.push(letter),
            },
            Place::Script(quote) => {
                let is_escaped = self.tail.ends_with('\\') && !self.tail.ends_with("\\\\");
                self.keep(letter);
                match (quote, letter) {
                    (Some(open), letter) if open == letter && !is_escaped => self.place = Place::Script(None),
                    (None, '"' | '\'' | '`') => self.place = Place::Script(Some(letter)),
                    _ => {}
                }
                self.end_of("</script");
            }
            Place::Style => {
                self.keep(letter);
                self.value.push(letter);
                self.end_of("</style");
            }
        }
    }

    /// Whether the content of an element ends with what was written last.
    fn end_of(&mut self, end: &str) {
        if self.tail.to_ascii_lowercase().ends_with(end) {
            self.tag = format!("{} ", &end[1..]);
            self.go(Place::Tag);
        }
    }

    /// What follows the last `<` of a text, before the letter which came now.
    fn opened(&self) -> Option<&str> {
        let (_, after) = self.tail.rsplit_once('<')?;
        after.char_indices().last().map(|(at, _)| &after[..at])
    }

    fn keep(&mut self, letter: char) {
        self.tail.push(letter);
        if self.tail.len() > 64 {
            let from = self.tail.char_indices().rev().nth(15).map_or(0, |(at, _)| at);
            self.tail.drain(..from);
        }
    }

    fn go(&mut self, place: Place) {
        self.place = place;
        self.tail.clear();
        self.name.clear();
    }

    fn open_value(&mut self, quote: Option<char>) {
        self.attribute = attribute_of(&self.name);
        self.value.clear();
        self.place = Place::Value(quote);
    }

    fn end_value(&mut self) {
        self.name.clear();
        self.place = Place::Tag;
    }

    /// A tag ends : its content is a text, a script or a style.
    fn close(&mut self) {
        let place = match self.tag.trim_end() {
            "script" => Place::Script(None),
            "style" => Place::Style,
            _ => Place::Text,
        };
        self.tag.clear();
        self.value.clear();
        self.go(place);
    }

    /// A value, as it is written where the page is ; `shown` : as a text.
    pub(super) fn escape(&self, value: &Value, shown: &str) -> String {
        match (&self.place, self.attribute) {
            (Place::Text | Place::Comment, _) => escaped(shown, false),
            (Place::Script(None), _) => js_value(value),
            (Place::Script(Some(_)), _) => in_js_text(shown),
            (Place::Style, _) => in_css(&self.value, shown),
            (Place::Value(quote), kind) => in_attribute(kind, &self.value, (value, shown), quote.is_none()),
            // (The first of a value without quotes.)
            (Place::Equals, _) => in_attribute(attribute_of(&self.name), "", (value, shown), true),
            (Place::Tag | Place::Name, _) => escaped(shown, true),
        }
    }
}

/// A value in the one of an attribute, after what of it was written ; `bare` : without quotes.
fn in_attribute(kind: Attribute, before: &str, (value, shown): (&Value, &str), bare: bool) -> String {
    let written = match kind {
        Attribute::Plain => shown.to_owned(),
        Attribute::Address => address(before, shown),
        Attribute::Style => in_css(before, shown),
        Attribute::Script => js_value(value),
    };
    // (Nothing at all would make the next word the value.)
    if bare && written.is_empty() { "ZgotmplZ".to_owned() } else { escaped(&written, bare) }
}

/// A value in an address, after what of it was written : a part of its query is written whole, before that its own signs stay.
fn address(before: &str, value: &str) -> String {
    if before.contains(['?', '#']) {
        return query_escaped(value, false);
    }
    let scheme = value.split_once(':').map(|(scheme, _)| scheme.trim().to_ascii_lowercase());
    let runs = scheme.is_some_and(|scheme| matches!(scheme.as_str(), "javascript" | "vbscript" | "data"));
    if before.trim().is_empty() && runs { "#ZgotmplZ".to_owned() } else { normal_address(value) }
}

/// A value of a script : JSON, with a space around what could run into the word beside it.
fn js_value(value: &Value) -> String {
    let mut text = String::new();
    for letter in value.to_string().chars() {
        match letter {
            '<' | '>' | '&' | '\u{2028}' | '\u{2029}' => text.push_str(&format!("\\u{:04x}", u32::from(letter))),
            letter => text.push(letter),
        }
    }
    if text.starts_with(['"', '[', '{']) { text } else { format!(" {text} ") }
}

/// A value inside a text of a script.
fn in_js_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for letter in text.chars() {
        match letter {
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\u{c}' => out.push_str("\\f"),
            '\r' => out.push_str("\\r"),
            '/' => out.push_str("\\/"),
            '\\' => out.push_str("\\\\"),
            '\0' | '\u{b}' | '"' | '`' | '&' | '\'' | '+' | '<' | '>' | '\u{2028}' | '\u{2029}' => {
                out.push_str(&format!("\\u{:04x}", u32::from(letter)));
            }
            letter => out.push(letter),
        }
    }
    out
}

/// A value of a style, after what of it was written : an address in `url(…)`, a part of a text in quotes, else a plain value.
fn in_css(before: &str, value: &str) -> String {
    if let Some((_, inside)) = before.rsplit_once("url(").filter(|(_, inside)| !inside.contains(')')) {
        let address = address(inside.trim_start_matches([' ', '"', '\'']), value);
        return address.replace('\'', "%27").replace('(', "%28").replace(')', "%29");
    }
    let mut quote = None;
    for letter in before.chars() {
        match (quote, letter) {
            (None, '"' | '\'') => quote = Some(letter),
            (Some(open), letter) if open == letter => quote = None,
            _ => {}
        }
    }
    if quote.is_some() { css_escaped(value) } else { css_value(value) }
}

/// A text inside the quotes of a style.
fn css_escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut letters = text.chars().peekable();
    while let Some(letter) = letters.next() {
        match letter {
            '\\' => out.push_str("\\\\"),
            '\0' | '\t' | '\n' | '\u{c}' | '\r' | '"' | '&' | '\'' | '(' | ')' | '+' | '/' | ':' | ';' | '<' | '>'
            | '{' | '}' => {
                out.push_str(&format!("\\{:x}", u32::from(letter)));
                // (What follows would be read as a part of the number.)
                if letters.peek().is_some_and(|next| next.is_ascii_hexdigit() || next.is_ascii_whitespace()) {
                    out.push(' ');
                }
            }
            letter => out.push(letter),
        }
    }
    out
}

/// A text as HTML shows it ; `bare` : in an attribute without quotes.
pub(super) fn escaped(text: &str, bare: bool) -> String {
    let mut out = String::with_capacity(text.len());
    for letter in text.chars() {
        match letter {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&#34;"),
            '\'' => out.push_str("&#39;"),
            '+' => out.push_str("&#43;"),
            '\0' => out.push('\u{fffd}'),
            '\t' | '\n' | '\r' | ' ' | '=' | '`' if bare => out.push_str(&format!("&#{};", u32::from(letter))),
            other => out.push(other),
        }
    }
    out
}

/// A text as a part of a query ; `of_go` : as `url.QueryEscape` writes it (a space is `+`, its digits large).
pub(super) fn query_escaped(text: &str, of_go: bool) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => out.push(char::from(byte)),
            b' ' if of_go => out.push('+'),
            byte if of_go => out.push_str(&format!("%{byte:02X}")),
            byte => out.push_str(&format!("%{byte:02x}")),
        }
    }
    out
}

/// An address whose signs stay, everything else percent-encoded.
fn normal_address(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    for (at, byte) in bytes.iter().enumerate() {
        let is_written = |at: usize| bytes.get(at).is_some_and(u8::is_ascii_hexdigit);
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' => out.push(char::from(*byte)),
            byte if b"!#$&*+,/:;=?@[]-._~".contains(byte) => out.push(char::from(*byte)),
            b'%' if is_written(at + 1) && is_written(at + 2) => out.push('%'),
            byte => out.push_str(&format!("%{byte:02x}")),
        }
    }
    out
}

/// A text inside the quotes of a script.
pub(super) fn js_escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for letter in text.chars() {
        match letter {
            '\\' => out.push_str("\\\\"),
            '\'' => out.push_str("\\'"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '<' | '>' | '&' | '=' | '\u{2028}' | '\u{2029}' => out.push_str(&format!("\\u{:04X}", u32::from(letter))),
            letter if letter.is_control() => out.push_str(&format!("\\u{:04X}", u32::from(letter))),
            letter => out.push(letter),
        }
    }
    out
}

/// A value of a style which can be nothing else.
fn css_value(text: &str) -> String {
    let lower = text.to_ascii_lowercase();
    let runs = lower.contains("expression") || lower.contains("mozbinding") || text.contains("--");
    if runs || text.contains(['\0', '"', '\'', '(', ')', '/', ';', '@', '[', '\\', ']', '`', '{', '}', '<', '>']) {
        "ZgotmplZ".to_owned()
    } else {
        text.to_owned()
    }
}
