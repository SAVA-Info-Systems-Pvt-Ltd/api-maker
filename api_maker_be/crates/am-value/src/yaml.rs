//! Values as YAML, the way the Node.js backend writes an answer as YAML : `stringify` of the `yaml` package
//! (2.8) with its defaults. Maps and lists are written in block style, two spaces deep; a text is written
//! plain when nothing else could be read from it, else in quotes, and a text of several lines as a block;
//! lines are folded at 80 columns.
//!
//! The values are the ones JavaScript holds when the answer is written : a date is its ISO text and an
//! `ObjectId` its 24 letters (what `toJSON` gives), and a property which is `undefined` is left out.
//!
//! The package counts in UTF-16 units where it measures and cuts lines, so the texts are handled as such
//! units here.

use std::sync::LazyLock;

use bson::Bson;
use regress::Regex;

use crate::js::date::iso_string;
use crate::js::number::number_to_string;
use crate::js::value::as_number;
use crate::json::array_index;

/// A value this writer does not print yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unsupported;

const LINE_WIDTH: isize = 80;
const MIN_CONTENT_WIDTH: isize = 20;
/// A double quoted text shorter than this stays on one line.
const MIN_MULTI_LINE_LENGTH: usize = 40;
/// A key longer than this is written as an explicit key (`? key`).
const LONGEST_SIMPLE_KEY: usize = 1024;
const STEP: &str = "  ";

/// What a value is when it is written (`createNode`).
enum Node {
    Null,
    Flag(bool),
    Number(String),
    Text(String),
    Map(Vec<(String, Node)>),
    List(Vec<Node>),
    /// The first of the places of an object which is in the value more than once : it is named (`&a1`).
    Anchored(String, Box<Node>),
    /// Another place of that object (`*a1`).
    Alias(String),
}

/// A step of the way from the value written to a value in it : the key of an object, or the position of a list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step<'a> {
    /// The key of an object.
    Key(&'a str),
    /// The position of a list.
    Position(usize),
}

/// What tells which objects of a value are one object for JavaScript : for an object or a list at a place, the
/// name of the object it is when it may be at other places too, `None` when it is an object of its own.
pub type Identity<'f> = &'f dyn Fn(&[Step<'_>], &Bson) -> Option<String>;

/// The objects which are in a value more than once, as `yaml` finds them (`aliasDuplicateObjects`) : one is
/// named when it is met the second time, in the order of the nodes, `a1`, `a2`… An object met again is not
/// gone into again.
struct Anchors<'f, 'v> {
    identity: Identity<'f>,
    /// The way to the value being met.
    steps: Vec<Step<'v>>,
    /// What every object and list met is, in the order they are met; the nodes are made in that order too.
    met_in_order: Vec<Option<String>>,
    /// How many of them the nodes made so far went past.
    passed: usize,
    /// The objects met, with their names once they have one.
    met: std::collections::HashMap<String, Option<String>>,
    /// How many names were given.
    named: usize,
    /// The names which were written already.
    written: std::collections::HashSet<String>,
}

impl<'v> Anchors<'_, 'v> {
    /// The first walk : the objects are met in the order `createNode` makes their nodes.
    fn meet(&mut self, value: &'v Bson) {
        if matches!(value, Bson::Document(_) | Bson::Array(_)) {
            let identity = (self.identity)(&self.steps, value);
            self.met_in_order.push(identity.clone());
            if let Some(identity) = identity {
                if let Some(name) = self.met.get_mut(&identity) {
                    if name.is_none() {
                        self.named += 1;
                        *name = Some(format!("a{}", self.named));
                    }
                    return;
                }
                self.met.insert(identity, None);
            }
        }
        match value {
            Bson::Array(items) => {
                for (position, item) in items.iter().enumerate() {
                    self.steps.push(Step::Position(position));
                    self.meet(item);
                    self.steps.pop();
                }
            }
            Bson::Document(object) => {
                for (key, item) in in_js_order(object) {
                    self.steps.push(Step::Key(key));
                    self.meet(item);
                    self.steps.pop();
                }
            }
            _ => {}
        }
    }

    /// The name of the object or list the next node is made for, and whether it was written already.
    fn next_name(&mut self) -> Option<(String, bool)> {
        let identity = self.met_in_order.get(self.passed).cloned().flatten();
        self.passed += 1;
        let name = self.met.get(&identity?).cloned().flatten()?;
        let first = self.written.insert(name.clone());
        Some((name, !first))
    }
}

/// The values of an object in the order JavaScript lists its keys : positions of a list first, and no value
/// which is `undefined`.
fn in_js_order(object: &bson::Document) -> impl Iterator<Item = (&str, &Bson)> {
    let mut positions: Vec<(u32, &str, &Bson)> = Vec::new();
    let mut others: Vec<(&str, &Bson)> = Vec::with_capacity(object.len());
    for (key, value) in object {
        if matches!(value, Bson::Undefined) {
            continue;
        }
        match array_index(key) {
            Some(position) => positions.push((position, key.as_str(), value)),
            None => others.push((key.as_str(), value)),
        }
    }
    positions.sort_by_key(|(position, _, _)| *position);
    positions.into_iter().map(|(_, key, value)| (key, value)).chain(others)
}

/// Where a value is written.
#[derive(Clone, Default)]
struct Context {
    indent: String,
    /// The columns already taken on the line a value starts on.
    indent_at_start: Option<isize>,
    /// The value is a key of a map : it stays on one line.
    implicit_key: bool,
    force_block_indent: bool,
}

/// `YAML.stringify(value)`.
///
/// # Errors
///
/// [`Unsupported`] for a value of a kind which is not printed here yet.
pub fn write(value: &Bson) -> Result<String, Unsupported> {
    write_nodes(value, None)
}

/// `YAML.stringify(value)` of a value some of whose objects JavaScript holds once for all their places (the
/// rows `deep` fills in) : such an object which is there more than once is named where it is first and referred
/// to elsewhere (`&a1`, `*a1`). `identity` tells which objects are one.
///
/// # Errors
///
/// [`Unsupported`] for a value of a kind which is not printed here yet.
pub fn write_with_shared(value: &Bson, identity: Identity<'_>) -> Result<String, Unsupported> {
    let mut anchors = Anchors {
        identity,
        steps: Vec::new(),
        met_in_order: Vec::new(),
        passed: 0,
        met: std::collections::HashMap::new(),
        named: 0,
        written: std::collections::HashSet::new(),
    };
    anchors.meet(value);
    write_nodes(value, Some(&mut anchors))
}

fn write_nodes(value: &Bson, mut anchors: Option<&mut Anchors<'_, '_>>) -> Result<String, Unsupported> {
    let node = node_with(value, &mut anchors)?;
    let mut context = Context::default();
    let mut body = stringify(&node, &mut context);
    body.push('\n');
    Ok(body)
}

fn node_with(value: &Bson, anchors: &mut Option<&mut Anchors<'_, '_>>) -> Result<Node, Unsupported> {
    if let Some(anchors) = anchors.as_deref_mut()
        && matches!(value, Bson::Document(_) | Bson::Array(_))
        && let Some((name, written)) = anchors.next_name()
    {
        if written {
            return Ok(Node::Alias(name));
        }
        return Ok(Node::Anchored(name, Box::new(node_of(value, &mut Some(anchors))?)));
    }
    node_of(value, anchors)
}

fn node_of(value: &Bson, anchors: &mut Option<&mut Anchors<'_, '_>>) -> Result<Node, Unsupported> {
    Ok(match value {
        Bson::Null | Bson::Undefined => Node::Null,
        Bson::Boolean(flag) => Node::Flag(*flag),
        Bson::String(text) => Node::Text(text.clone()),
        // `toJSON` of a date : its ISO text, and `null` for a date which is none.
        Bson::DateTime(moment) => iso_string(moment.timestamp_millis()).map_or(Node::Null, Node::Text),
        Bson::ObjectId(id) => Node::Text(id.to_hex()),
        Bson::Array(items) => Node::List(items.iter().map(|item| node_with(item, anchors)).collect::<Result<_, _>>()?),
        Bson::Document(object) => {
            let mut pairs = Vec::with_capacity(object.len());
            for (key, value) in in_js_order(object) {
                pairs.push((key.to_owned(), node_with(value, anchors)?));
            }
            Node::Map(pairs)
        }
        other => match as_number(other) {
            Some(number) => Node::Number(number_text(number)),
            None => return Err(Unsupported),
        },
    })
}

/// `stringifyNumber`.
fn number_text(number: f64) -> String {
    if number.is_nan() {
        ".nan".to_owned()
    } else if number.is_infinite() {
        if number < 0.0 { "-.inf".to_owned() } else { ".inf".to_owned() }
    } else if number == 0.0 && number.is_sign_negative() {
        "-0".to_owned()
    } else {
        number_to_string(number)
    }
}

fn stringify(node: &Node, context: &mut Context) -> String {
    match node {
        Node::Alias(name) => format!("*{name}"),
        Node::Anchored(name, inner) => {
            let written = stringify(inner, context);
            // `props` before the value : on a line of their own before a collection in block style.
            if written.starts_with('{')
                || written.starts_with('[')
                || !matches!(inner.as_ref(), Node::Map(_) | Node::List(_))
            {
                format!("&{name} {written}")
            } else {
                format!("&{name}\n{}{written}", context.indent)
            }
        }
        Node::Null => "null".to_owned(),
        Node::Flag(flag) => flag.to_string(),
        Node::Number(text) => text.clone(),
        Node::Text(text) => stringify_string(text, context),
        Node::Map(pairs) => {
            if pairs.is_empty() {
                return "{}".to_owned();
            }
            let item_indent = context.indent.clone();
            let lines: Vec<String> = pairs.iter().map(|(key, value)| stringify_pair(key, value, context)).collect();
            lines.join(&format!("\n{item_indent}"))
        }
        Node::List(items) => {
            if items.is_empty() {
                return "[]".to_owned();
            }
            let mut item_context = Context { indent: format!("{}{STEP}", context.indent), ..context.clone() };
            let lines: Vec<String> =
                items.iter().map(|item| format!("- {}", stringify(item, &mut item_context))).collect();
            lines.join(&format!("\n{}", context.indent))
        }
    }
}

/// `stringifyPair` for a key which is a text : `key: value`, a map or a list below its key.
fn stringify_pair(key: &str, value: &Node, parent: &Context) -> String {
    let mut context = Context {
        indent: format!("{}{STEP}", parent.indent),
        implicit_key: true,
        indent_at_start: parent.indent_at_start,
        force_block_indent: parent.force_block_indent,
    };
    let mut text = stringify_string(key, &mut context);
    let explicit_key = units(&text).len() > LONGEST_SIMPLE_KEY;
    if explicit_key {
        text = format!("? {text}\n{}:", parent.indent);
    } else {
        text.push(':');
    }
    context.implicit_key = false;
    // A named collection is written as the collection, after its name.
    let collection = match value {
        Node::Anchored(_, inner) => inner.as_ref(),
        other => other,
    };
    let is_scalar = !matches!(collection, Node::Map(_) | Node::List(_));
    if !explicit_key && is_scalar {
        context.indent_at_start = Some(to_isize(units(&text).len()) + 1);
    }
    let written = stringify(value, &mut context);
    let space = match value {
        // `&a1` on the line of its key, the collection on the next lines.
        Node::Anchored(..) => " ".to_owned(),
        Node::Map(pairs) if !explicit_key && (!pairs.is_empty() || written.contains('\n')) => {
            format!("\n{}", context.indent)
        }
        Node::List(items) if !explicit_key && (!items.is_empty() || written.contains('\n')) => {
            format!("\n{}", context.indent)
        }
        Node::Map(_) | Node::List(_) => " ".to_owned(),
        _ if written.is_empty() || written.starts_with('\n') => String::new(),
        _ => " ".to_owned(),
    };
    text.push_str(&space);
    text.push_str(&written);
    text
}

fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn text_of(units: &[u16]) -> String {
    String::from_utf16_lossy(units)
}

fn to_isize(length: usize) -> isize {
    isize::try_from(length).unwrap_or(isize::MAX)
}

/// One of the patterns of the package, which are written below.
fn regex(pattern: &str, flags: &str) -> Regex {
    Regex::with_flags(pattern, flags).unwrap_or_else(|error| panic!("the pattern {pattern} : {error}"))
}

/// A text which starts a line with what ends or starts a document.
static DOCUMENT_MARKER: LazyLock<Regex> = LazyLock::new(|| regex(r"^(%|---|\.\.\.)", "m"));
/// What a plain text can not start with, hold or end with.
static NOT_PLAIN: LazyLock<Regex> =
    LazyLock::new(|| regex(r#"^[\n\t ,[\]{}#&*!|>'"%@`]|^[?-]$|^[?-][ \t]|[\n:][ \t]|[ \t]\n|[\n\t ]#|[\n\t :]$"#, ""));
/// The texts another kind of value is read from : `null`, booleans, numbers.
static OTHER_KINDS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    [
        r"^(?:~|[Nn]ull|NULL)?$",
        r"^(?:[Tt]rue|TRUE|[Ff]alse|FALSE)$",
        r"^0o[0-7]+$",
        r"^[-+]?[0-9]+$",
        r"^0x[0-9a-fA-F]+$",
        r"^(?:[-+]?\.(?:inf|Inf|INF)|\.nan|\.NaN|\.NAN)$",
        r"^[-+]?(?:\.[0-9]+|[0-9]+(?:\.[0-9]*)?)[eE][-+]?[0-9]+$",
        r"^[-+]?(?:\.[0-9]+|[0-9]+\.[0-9]*)$",
    ]
    .into_iter()
    .map(|pattern| regex(pattern, ""))
    .collect()
});
/// Lines which are indented more are not folded.
static MORE_INDENTED: LazyLock<Regex> = LazyLock::new(|| regex(r"(?:^|\n)([\t ].*)(?:([\n\t ]*)\n(?![\n\t ]))?", ""));

fn contains_document_marker(text: &str) -> bool {
    DOCUMENT_MARKER.find(text).is_some()
}

/// `text.replace(/\n+/g, replacement)`, where the replacement is the run of line ends with something before
/// and after it.
fn around_line_ends(text: &str, before: &str, after: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    let mut letters = text.chars().peekable();
    while let Some(letter) = letters.next() {
        if letter != '\n' {
            out.push(letter);
            continue;
        }
        out.push_str(before);
        out.push('\n');
        while letters.peek() == Some(&'\n') {
            out.push('\n');
            letters.next();
        }
        out.push_str(after);
    }
    out
}

/// `stringifyString` : a text with control characters goes in double quotes, any other is written plain
/// where that is possible.
fn stringify_string(value: &str, context: &mut Context) -> String {
    let has_control =
        value.chars().any(|letter| matches!(letter, '\u{0}'..='\u{8}' | '\u{b}'..='\u{1f}' | '\u{7f}'..='\u{9f}'));
    if has_control { double_quoted(value, context) } else { plain(value, context) }
}

fn plain(value: &str, context: &mut Context) -> String {
    if context.implicit_key && value.contains('\n') {
        return quoted(value, context);
    }
    if NOT_PLAIN.find(value).is_some() {
        return if context.implicit_key || !value.contains('\n') {
            quoted(value, context)
        } else {
            block(value, context)
        };
    }
    if !context.implicit_key && value.contains('\n') {
        return block(value, context);
    }
    if contains_document_marker(value) {
        if context.indent.is_empty() {
            context.force_block_indent = true;
            return block(value, context);
        } else if context.implicit_key && context.indent == STEP {
            return quoted(value, context);
        }
    }
    let text = around_line_ends(value, "", &format!("\n{}", context.indent));
    if OTHER_KINDS.iter().any(|test| test.find(&text).is_some()) {
        return quoted(value, context);
    }
    if context.implicit_key { text } else { fold(&text, &context.indent, Fold::Flow, context.indent_at_start, None) }
}

fn quoted(value: &str, context: &Context) -> String {
    let has_double = value.contains('"');
    let has_single = value.contains('\'');
    if has_double && !has_single { single_quoted(value, context) } else { double_quoted(value, context) }
}

fn single_quoted(value: &str, context: &Context) -> String {
    let around_line_end =
        value.contains(" \n") || value.contains("\t\n") || value.contains("\n ") || value.contains("\n\t");
    if (context.implicit_key && value.contains('\n')) || around_line_end {
        return double_quoted(value, context);
    }
    let indent = quote_indent(value, context);
    let text = format!("'{}'", around_line_ends(&value.replace('\'', "''"), "", &format!("\n{indent}")));
    if context.implicit_key { text } else { fold(&text, &indent, Fold::Flow, context.indent_at_start, None) }
}

/// The indentation of the further lines of a quoted text.
fn quote_indent(value: &str, context: &Context) -> String {
    if !context.indent.is_empty() {
        context.indent.clone()
    } else if contains_document_marker(value) {
        STEP.to_owned()
    } else {
        String::new()
    }
}

fn double_quoted(value: &str, context: &Context) -> String {
    let mut json_text = Vec::with_capacity(value.len() + 2);
    crate::json::write_string(&mut json_text, value);
    let json = units(&String::from_utf8_lossy(&json_text));
    let indent = quote_indent(value, context);
    let at = |index: usize| json.get(index).copied();
    let is = |index: usize, letter: char| at(index) == Some(letter as u16);
    let mut out: Vec<u16> = Vec::with_capacity(json.len());
    let push = |out: &mut Vec<u16>, text: &str| out.extend(text.encode_utf16());
    let mut start = 0;
    let mut index = 0;
    while index < json.len() {
        let mut letter = json[index];
        if letter == u16::from(b' ') && is(index + 1, '\\') && is(index + 2, 'n') {
            out.extend_from_slice(&json[start..index]);
            push(&mut out, "\\ ");
            index += 1;
            start = index;
            letter = u16::from(b'\\');
        }
        if letter == u16::from(b'\\') {
            if is(index + 1, 'u') {
                out.extend_from_slice(&json[start..index]);
                let code = text_of(json.get(index + 2..index + 6).unwrap_or_default());
                match code.as_str() {
                    "0000" => push(&mut out, "\\0"),
                    "0007" => push(&mut out, "\\a"),
                    "000b" => push(&mut out, "\\v"),
                    "001b" => push(&mut out, "\\e"),
                    "0085" => push(&mut out, "\\N"),
                    "00a0" => push(&mut out, "\\_"),
                    "2028" => push(&mut out, "\\L"),
                    "2029" => push(&mut out, "\\P"),
                    code if code.starts_with("00") => push(&mut out, &format!("\\x{}", &code[2..])),
                    _ => out.extend_from_slice(json.get(index..index + 6).unwrap_or_default()),
                }
                index += 5;
                start = index + 1;
            } else if is(index + 1, 'n') {
                if context.implicit_key || is(index + 2, '"') || json.len() < MIN_MULTI_LINE_LENGTH {
                    index += 1;
                } else {
                    out.extend_from_slice(&json[start..index]);
                    push(&mut out, "\n\n");
                    while is(index + 2, '\\') && is(index + 3, 'n') && !is(index + 4, '"') {
                        push(&mut out, "\n");
                        index += 2;
                    }
                    push(&mut out, &indent);
                    if is(index + 2, ' ') {
                        push(&mut out, "\\");
                    }
                    index += 1;
                    start = index + 1;
                }
            } else {
                index += 1;
            }
        }
        index += 1;
    }
    let text = if start == 0 {
        text_of(&json)
    } else {
        out.extend_from_slice(json.get(start..).unwrap_or_default());
        text_of(&out)
    };
    if context.implicit_key { text } else { fold(&text, &indent, Fold::Quoted, context.indent_at_start, None) }
}

/// Whether a line of the text is longer than the line may be (`lineLengthOverLimit`).
fn line_over_limit(value: &[u16], indent_length: usize) -> bool {
    let limit = LINE_WIDTH - to_isize(indent_length);
    let length = to_isize(value.len());
    if length <= limit {
        return false;
    }
    let mut start: isize = 0;
    for (index, unit) in value.iter().enumerate() {
        if *unit == u16::from(b'\n') {
            let index = to_isize(index);
            if index - start > limit {
                return true;
            }
            start = index + 1;
            if length - start <= limit {
                return false;
            }
        }
    }
    true
}

/// A text of several lines as a block : literal (`|`) when its lines fit, else folded (`>`).
fn block(value: &str, context: &Context) -> String {
    // A text which ends with a line of only blanks can not be a block.
    let without_blanks = value.trim_end_matches(['\t', ' ']);
    if without_blanks.len() < value.len() && without_blanks.ends_with('\n') {
        return quoted(value, context);
    }
    let indent = if !context.indent.is_empty() {
        context.indent.clone()
    } else if context.force_block_indent || contains_document_marker(value) {
        STEP.to_owned()
    } else {
        String::new()
    };
    let literal = !line_over_limit(&units(value), units(&indent).len());
    if value.is_empty() {
        return if literal { "|\n".to_owned() } else { ">\n".to_owned() };
    }

    // The blank end of the text decides how its last line ends are kept.
    let end_start = value.trim_end_matches(['\n', '\t', ' ']).len();
    let mut end = value[end_start..].to_owned();
    let mut value = value.to_owned();
    let chomp = match end.find('\n') {
        None => "-",
        Some(position) if value == end || position != end.len() - 1 => "+",
        Some(_) => "",
    };
    if !end.is_empty() {
        value.truncate(end_start);
        if end.ends_with('\n') {
            end.pop();
        }
        end = indent_after_line_ends_before_text(&end, &indent);
    }

    // The blank start of the text.
    let mut starts_with_space = false;
    let mut last_line_end: Option<usize> = None;
    for (position, letter) in value.char_indices() {
        match letter {
            ' ' => starts_with_space = true,
            '\n' => last_line_end = Some(position),
            _ => break,
        }
    }
    // Up to the last line end of the blank start : blanks before the first word stay with the text.
    let start_length = last_line_end.map_or(0, |position| position + 1);
    let mut start = value[..start_length].to_owned();
    if !start.is_empty() {
        value = value[start_length..].to_owned();
        start = around_line_ends(&start, "", &indent);
    }

    let indent_size = if indent.is_empty() { "1" } else { "2" };
    let header = format!("{}{chomp}", if starts_with_space { indent_size } else { "" });
    if !literal {
        let doubled = around_line_ends(&value, "\n", "");
        let folded = around_line_ends(&keep_more_indented(&doubled), "", &indent);
        let mut overflow = false;
        let body = fold(
            &format!("{start}{folded}{end}"),
            &indent,
            Fold::Block,
            Some(to_isize(units(&context.indent).len())),
            Some(&mut overflow),
        );
        if !overflow {
            return format!(">{header}\n{indent}{body}");
        }
    }
    let value = around_line_ends(&value, "", &indent);
    format!("|{header}\n{indent}{start}{value}{end}")
}

/// The indentation after every run of line ends which is followed by something : the blank end of a block.
fn indent_after_line_ends_before_text(end: &str, indent: &str) -> String {
    let letters: Vec<char> = end.chars().collect();
    let mut out = String::with_capacity(end.len() + indent.len());
    let mut index = 0;
    while index < letters.len() {
        out.push(letters[index]);
        if letters[index] == '\n' {
            while letters.get(index + 1) == Some(&'\n') {
                index += 1;
                out.push('\n');
            }
            if index + 1 < letters.len() {
                out.push_str(indent);
            }
        }
        index += 1;
    }
    out
}

/// `.replace(/(?:^|\n)([\t ].*)(?:([\n\t ]*)\n(?![\n\t ]))?/g, '$1$2')` : the line ends which were doubled
/// around a line which is indented more are single again.
fn keep_more_indented(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    for found in MORE_INDENTED.find_iter(text) {
        out.push_str(&text[from..found.start()]);
        for group in [1, 2] {
            if let Some(range) = found.group(group) {
                out.push_str(&text[range]);
            }
        }
        from = found.end();
    }
    out.push_str(&text[from..]);
    out
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Fold {
    Flow,
    Block,
    Quoted,
}

/// `foldFlowLines` : breaks the lines of a text at blanks so that they fit the width of a line. `overflow`
/// hears of a line which could not be broken.
fn fold(text: &str, indent: &str, mode: Fold, indent_at_start: Option<isize>, overflow: Option<&mut bool>) -> String {
    let text_units = units(text);
    let indent_length = to_isize(units(indent).len());
    let length = to_isize(text_units.len());
    let end_step = (1 + MIN_CONTENT_WIDTH).max(1 + LINE_WIDTH - indent_length);
    if length <= end_step {
        return text.to_owned();
    }
    let at = |index: isize| usize::try_from(index).ok().and_then(|index| text_units.get(index)).copied();
    let is = |index: isize, letter: u8| at(index) == Some(u16::from(letter));
    let is_blank = |unit: Option<u16>| matches!(unit, Some(32 | 10 | 9));

    let mut folds: Vec<isize> = Vec::new();
    let mut escaped_folds: Vec<isize> = Vec::new();
    let mut end = LINE_WIDTH - indent_length;
    if let Some(taken) = indent_at_start {
        if taken > LINE_WIDTH - MIN_CONTENT_WIDTH.max(2) {
            folds.push(0);
        } else {
            end = LINE_WIDTH - taken;
        }
    }
    let mut split: Option<isize> = None;
    let mut previous: Option<u16> = None;
    let mut overflowed = false;
    let mut index: isize = -1;
    let mut escape_start: isize = -1;
    let mut escape_end: isize = -1;
    if mode == Fold::Block {
        index = consume_more_indented_lines(&text_units, index, indent_length);
        if index != -1 {
            end = index + end_step;
        }
    }
    loop {
        index += 1;
        let Some(first) = at(index) else { break };
        // Folding a quoted text can run past its end : then there is no unit any more.
        let mut current = Some(first);
        let unit = first;
        if mode == Fold::Quoted && unit == u16::from(b'\\') {
            escape_start = index;
            index += if is(index + 1, b'x') {
                3
            } else if is(index + 1, b'u') {
                5
            } else if is(index + 1, b'U') {
                9
            } else {
                1
            };
            escape_end = index;
        }
        if unit == u16::from(b'\n') {
            if mode == Fold::Block {
                index = consume_more_indented_lines(&text_units, index, indent_length);
            }
            end = index + indent_length + end_step;
            split = None;
        } else {
            if unit == u16::from(b' ') && previous.is_some() && !is_blank(previous) {
                let next = at(index + 1);
                if next.is_some() && !is_blank(next) {
                    split = Some(index);
                }
            }
            if index >= end {
                if let Some(place) = split.filter(|place| *place != 0) {
                    folds.push(place);
                    end = place + end_step;
                    split = None;
                } else if mode == Fold::Quoted {
                    while matches!(previous, Some(32 | 9)) {
                        previous = current;
                        index += 1;
                        current = at(index);
                        overflowed = true;
                    }
                    let place = if index > escape_end + 1 { index - 2 } else { escape_start - 1 };
                    if escaped_folds.contains(&place) {
                        return text.to_owned();
                    }
                    folds.push(place);
                    escaped_folds.push(place);
                    end = place + end_step;
                    split = None;
                } else {
                    overflowed = true;
                }
            }
        }
        previous = current;
    }
    if overflowed && let Some(overflow) = overflow {
        *overflow = true;
    }
    if folds.is_empty() {
        return text.to_owned();
    }
    let slice = |from: isize, to: isize| -> &[u16] {
        let from = usize::try_from(from).unwrap_or(0).min(text_units.len());
        let to = usize::try_from(to).unwrap_or(0).clamp(from, text_units.len());
        &text_units[from..to]
    };
    let indent_units = units(indent);
    let mut out: Vec<u16> = slice(0, folds[0]).to_vec();
    for (position, place) in folds.iter().enumerate() {
        let until = folds.get(position + 1).copied().filter(|next| *next != 0).unwrap_or(length);
        if *place == 0 {
            out = vec![u16::from(b'\n')];
            out.extend_from_slice(&indent_units);
            out.extend_from_slice(slice(0, until));
        } else {
            if mode == Fold::Quoted && escaped_folds.contains(place) {
                out.extend(at(*place));
                out.push(u16::from(b'\\'));
            }
            out.push(u16::from(b'\n'));
            out.extend_from_slice(&indent_units);
            out.extend_from_slice(slice(place + 1, until));
        }
    }
    text_of(&out)
}

/// The end of the lines after `index` which are indented more than the block (`consumeMoreIndentedLines`).
fn consume_more_indented_lines(text: &[u16], index: isize, indent: isize) -> isize {
    let at = |index: isize| usize::try_from(index).ok().and_then(|index| text.get(index)).copied();
    let mut index = index;
    let mut end = index;
    let mut start = index + 1;
    let mut unit = at(start);
    while matches!(unit, Some(32 | 9)) {
        if index < start + indent {
            index += 1;
            unit = at(index);
        } else {
            loop {
                index += 1;
                unit = at(index);
                if unit.is_none() || unit == Some(10) {
                    break;
                }
            }
            end = index;
            start = index + 1;
            unit = at(start);
        }
    }
    end
}

#[cfg(test)]
mod anchor_tests {
    use bson::bson;

    use super::*;

    /// The objects which are there more than once are named in the order they are met again, as `yaml` names
    /// them (checked against `yaml` 2.8.3).
    #[test]
    fn shared_objects_are_named_where_they_are_first() {
        let first = bson!({ "id": 1, "name": "a" });
        let second = bson!({ "id": 2 });
        let list = bson!([1, 2]);
        let value = bson!({ "rows": [
            { "a": first.clone(), "b": second.clone() },
            { "a": second, "b": first.clone() },
            first,
            { "l": list.clone(), "m": list.clone() },
            list,
            { "n": { "x": 1 } },
        ] });
        // One object for JavaScript : the same JSON, except the object at `n`.
        let identity = |steps: &[Step<'_>], value: &Bson| {
            let json = crate::json::to_string(value);
            (steps.last() != Some(&Step::Key("n"))).then_some(json)
        };
        let written = write_with_shared(&value, &identity).expect("written");
        assert_eq!(
            written,
            "rows:\n  - a: &a2\n      id: 1\n      name: a\n    b: &a1\n      id: 2\n  - a: *a1\n    b: *a2\n  - *a2\n  - l: &a3\n      - 1\n      - 2\n    m: *a3\n  - *a3\n  - n:\n      x: 1\n"
        );
        // Without shared objects nothing is named.
        assert!(!write(&value).expect("written").contains('&'));
    }
}

#[cfg(test)]
mod tests {
    use bson::{bson, oid::ObjectId};

    use super::*;

    fn yaml(value: &Bson) -> String {
        write(value).unwrap_or_else(|_| panic!("a document"))
    }

    #[test]
    fn an_answer_becomes_a_document() {
        let answer = bson!({
            "success": true,
            "statusCode": 200,
            "data": [{ "id": 1, "name": "PENELOPE", "tags": ["x", "y"], "none": null, "empty": "", "nothing": [], "bare": {} }],
        });
        assert_eq!(
            yaml(&answer),
            "success: true\nstatusCode: 200\ndata:\n  - id: 1\n    name: PENELOPE\n    tags:\n      - x\n      - y\n    none: null\n    empty: \"\"\n    nothing: []\n    bare: {}\n"
        );
    }

    #[test]
    fn texts_are_plain_only_when_nothing_else_is_read_from_them() {
        assert_eq!(
            yaml(&bson!({ "a": "123", "b": "true", "c": "null", "d": "1e3", "e": "~", "f": "0x1f" })),
            "a: \"123\"\nb: \"true\"\nc: \"null\"\nd: \"1e3\"\ne: \"~\"\nf: \"0x1f\"\n"
        );
        assert_eq!(
            yaml(&bson!({ "a": "it's", "b": "say \"hi\"", "c": "- x", "d": "a: b", "e": "#no", "f": " lead" })),
            "a: it's\nb: say \"hi\"\nc: \"- x\"\nd: \"a: b\"\ne: \"#no\"\nf: \" lead\"\n"
        );
        assert_eq!(
            yaml(&bson!({ "a": "\"quoted\"", "b": "'single'", "c": "tab\there", "d": "bell\u{7}" })),
            "a: '\"quoted\"'\nb: \"'single'\"\nc: tab\there\nd: \"bell\\a\"\n"
        );
        assert_eq!(
            yaml(&bson!({ "10": 1, "a b": 2, "": 3, "x:y": 4, "null": 5 })),
            "\"10\": 1\na b: 2\n\"\": 3\nx:y: 4\n\"null\": 5\n"
        );
    }

    #[test]
    fn numbers_dates_and_ids() {
        let id = ObjectId::parse_str("60ae24c8c37cd955cc144162").unwrap_or_default();
        let date = Bson::DateTime(bson::DateTime::from_millis(1_139_978_073_827));
        assert_eq!(
            yaml(
                &bson!({ "_id": id, "at": date, "n": 1.5, "big": 1e21, "minus": -0.0, "nan": f64::NAN, "inf": f64::NEG_INFINITY })
            ),
            "_id: 60ae24c8c37cd955cc144162\nat: 2006-02-15T04:34:33.827Z\nn: 1.5\nbig: 1e+21\nminus: -0\nnan: .nan\ninf: -.inf\n"
        );
        assert_eq!(yaml(&bson!(null)), "null\n");
        assert_eq!(yaml(&bson!([1, [2, 3], Bson::Undefined])), "- 1\n- - 2\n  - 3\n- null\n");
    }

    #[test]
    fn texts_of_several_lines_are_blocks() {
        assert_eq!(yaml(&bson!({ "a": "line one\nline two" })), "a: |-\n  line one\n  line two\n");
        assert_eq!(yaml(&bson!({ "a": "line one\nline two\n" })), "a: |\n  line one\n  line two\n");
        assert_eq!(yaml(&bson!({ "a": "one\n\n" })), "a: |+\n  one\n\n");
    }

    #[test]
    fn long_lines_are_folded() {
        let words = "word ".repeat(30);
        let written = yaml(&bson!({ "a": words.trim_end() }));
        assert!(written.lines().all(|line| line.len() <= 80), "{written}");
        assert!(written.starts_with("a: word word"));
        assert!(written.contains("\n  word"));
    }
}
