//! Go's templates (`text/template`, `html/template`), as the mails and the SMS of Supabase's Auth are written with : `{{ .Token
//! }}`, `{{ if eq .Data.language "de" }} … {{ else }} … {{ end }}`, `range`, `with`, `define`, variables, pipelines, and Go's
//! own functions. A page of HTML escapes each value by its place : a text, an attribute, a part of an address.
//!
//! What is written another way than Go writes it, on purpose : a large number is written with its digits (Go : `1.5e+06`), a
//! link may have a scheme of its own (`myapp://…`, which Go replaces by `#ZgotmplZ`), and the comments of a page stay (Outlook
//! reads some of them).

use std::collections::BTreeMap;

use serde_json::{Map, Value};

mod html;

use html::Page;

/// What a template writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A page of HTML : every value is escaped by its place.
    Html,
    /// A line of text : a subject, an SMS.
    Text,
}

/// A template, read.
#[derive(Debug, Clone, PartialEq)]
pub struct Template {
    nodes: Vec<Node>,
    defined: BTreeMap<String, Vec<Node>>,
}

#[derive(Debug, Clone, PartialEq)]
enum Node {
    Text(String),
    Action(Pipeline),
    If(Vec<(Pipeline, Vec<Node>)>, Vec<Node>),
    With(Vec<(Pipeline, Vec<Node>)>, Vec<Node>),
    Range(Pipeline, Vec<Node>, Vec<Node>),
    Template(String, Option<Pipeline>),
    Break,
    Continue,
}

/// Commands, each given what the one before it made ; the variables it is kept in.
#[derive(Debug, Clone, PartialEq, Default)]
struct Pipeline {
    variables: Vec<String>,
    /// `=` : the variables are there already.
    assigns: bool,
    commands: Vec<Vec<Operand>>,
}

#[derive(Debug, Clone, PartialEq)]
enum Operand {
    Value(Value),
    Function(String),
    /// A variable (`$` : what the template was given, empty : the dot), and the fields after it.
    Named(Option<String>, Vec<String>),
    Inside(Box<Pipeline>, Vec<String>),
}

/// A part of an action.
#[derive(Debug, Clone, PartialEq)]
enum Token {
    Word(String),
    Variable(String),
    /// `.name`, `true` when nothing stands before it.
    Field(String, bool),
    Dot,
    Value(Value),
    Sign(&'static str),
}

/// The words which stand for no function.
const KEYWORDS: [&str; 10] = ["if", "else", "end", "range", "with", "template", "block", "define", "break", "continue"];
/// Go's functions.
const FUNCTIONS: [&str; 19] = [
    "and", "or", "not", "len", "index", "slice", "print", "printf", "println", "html", "js", "urlquery", "eq", "ne",
    "lt", "le", "gt", "ge", "call",
];

fn is_name(letter: char) -> bool {
    letter == '_' || letter.is_alphanumeric()
}

/// The parts of what stands between the braces.
fn tokens(text: &str) -> Result<Vec<Token>, String> {
    let mut found = Vec::new();
    let mut rest = text;
    let mut after_space = true;
    while let Some(first) = rest.chars().next() {
        let name = |from: usize| rest[from..].find(|letter| !is_name(letter)).map_or(rest.len(), |end| from + end);
        let (token, length) = match first {
            letter if letter.is_whitespace() => {
                (rest, after_space) = (&rest[letter.len_utf8()..], true);
                continue;
            }
            '"' | '\'' => {
                let (value, length) = quoted(rest)?;
                (Token::Value(value), length)
            }
            '`' => {
                let end = rest[1..].find('`').ok_or("unterminated raw quoted string")?;
                (Token::Value(Value::String(rest[1..=end].to_owned())), end + 2)
            }
            '$' => (Token::Variable(rest[1..name(1)].to_owned()), name(1)),
            '.' if rest[1..].starts_with(|letter: char| letter == '_' || letter.is_alphabetic()) => {
                (Token::Field(rest[1..name(1)].to_owned(), after_space), name(1))
            }
            '.' if !rest[1..].starts_with(|letter: char| letter.is_ascii_digit()) => (Token::Dot, 1),
            '(' => (Token::Sign("("), 1),
            ')' => (Token::Sign(")"), 1),
            '|' => (Token::Sign("|"), 1),
            ',' => (Token::Sign(","), 1),
            ':' if rest.starts_with(":=") => (Token::Sign(":="), 2),
            '=' => (Token::Sign("="), 1),
            '0'..='9' | '.' | '-' | '+' => {
                let is_part = |letter: char| is_name(letter) || matches!(letter, '.' | '+' | '-');
                let end = rest[1..].find(|letter| !is_part(letter)).map_or(rest.len(), |end| end + 1);
                (Token::Value(number(&rest[..end])?), end)
            }
            letter if letter == '_' || letter.is_alphabetic() => {
                let word = &rest[..name(0)];
                let token = match word {
                    "true" => Token::Value(Value::Bool(true)),
                    "false" => Token::Value(Value::Bool(false)),
                    "nil" => Token::Value(Value::Null),
                    word => Token::Word(word.to_owned()),
                };
                (token, word.len())
            }
            letter => return Err(format!("unexpected {letter:?} in an action")),
        };
        after_space = false;
        found.push(token);
        rest = &rest[length..];
    }
    Ok(found)
}

/// A number as Go writes one.
fn number(text: &str) -> Result<Value, String> {
    let bad = || format!("bad number syntax: {text:?}");
    let (sign, digits) = match text.strip_prefix('-') {
        Some(rest) => (-1, rest),
        None => (1, text.strip_prefix('+').unwrap_or(text)),
    };
    let plain = digits.replace('_', "");
    let of_base = |start: &str, base: u32| {
        let lower = plain.to_ascii_lowercase();
        lower.strip_prefix(start).map(|digits| i64::from_str_radix(digits, base).map_err(|_| bad()))
    };
    let whole = match of_base("0x", 16).or_else(|| of_base("0b", 2)).or_else(|| of_base("0o", 8)) {
        Some(number) => Some(number?),
        None => plain.parse::<i64>().ok(),
    };
    match whole {
        Some(number) => Ok(Value::from(sign * number)),
        None => {
            let number = plain.parse::<f64>().map_err(|_| bad())?;
            Ok(Value::from(if sign < 0 { -number } else { number }))
        }
    }
}

/// A text in quotes, or a letter in single ones (its number) ; and how long it is written.
fn quoted(text: &str) -> Result<(Value, usize), String> {
    let quote = text.chars().next().unwrap_or('"');
    let mut out = String::new();
    let mut letters = text.char_indices().skip(1);
    while let Some((at, letter)) = letters.next() {
        match letter {
            found if found == quote => {
                let value = if quote == '"' {
                    Value::String(out)
                } else {
                    let mut letters = out.chars();
                    match (letters.next(), letters.next()) {
                        (Some(letter), None) => Value::from(u32::from(letter)),
                        _ => return Err("malformed character constant".to_owned()),
                    }
                };
                return Ok((value, at + 1));
            }
            '\n' => break,
            '\\' => {
                let escaped = letters.next().map(|(_, letter)| letter).ok_or("unterminated quoted string")?;
                let mut coded = |length: usize| -> Result<char, String> {
                    let digits: String = letters.by_ref().take(length).map(|(_, letter)| letter).collect();
                    let code = u32::from_str_radix(&digits, 16).ok().filter(|_| digits.len() == length);
                    code.and_then(char::from_u32).ok_or_else(|| "a wrong escape in a quoted string".to_owned())
                };
                out.push(match escaped {
                    'n' => '\n',
                    't' => '\t',
                    'r' => '\r',
                    'x' => coded(2)?,
                    'u' => coded(4)?,
                    'U' => coded(8)?,
                    '\\' | '"' | '\'' => escaped,
                    _ => return Err("a wrong escape in a quoted string".to_owned()),
                });
            }
            other => out.push(other),
        }
    }
    Err("unterminated quoted string".to_owned())
}

/// A piece of a template : its text, or the parts of an action.
enum Piece {
    Text(String),
    Action(Vec<Token>),
}

/// The spaces a trim marker takes away.
const SPACES: [char; 4] = [' ', '\t', '\r', '\n'];

fn pieces(template: &str) -> Result<Vec<Piece>, String> {
    let mut found = Vec::new();
    let mut rest = template;
    let mut trims = false;
    while let Some(open) = rest.find("{{") {
        let (before, after) = (&rest[..open], &rest[open + 2..]);
        let (after, trims_before) = match after.strip_prefix('-') {
            Some(inside) if inside.starts_with(SPACES) => (inside, true),
            _ => (after, false),
        };
        let before = if trims { before.trim_start_matches(SPACES) } else { before };
        let before = if trims_before { before.trim_end_matches(SPACES) } else { before };
        if !before.is_empty() {
            found.push(Piece::Text(before.to_owned()));
        }
        let start = after.trim_start_matches(SPACES);
        if start.starts_with("/*") {
            let end = start.find("*/").ok_or("unclosed comment")?;
            let closing = &start[end + 2..];
            let inside = closing.trim_start_matches(SPACES);
            (rest, trims) = match (closing.strip_prefix("}}"), inside.strip_prefix("-}}")) {
                (Some(rest), _) => (rest, false),
                (None, Some(rest)) if inside.len() < closing.len() => (rest, true),
                _ => return Err("comment ends before closing delimiter".to_owned()),
            };
            continue;
        }
        let close = end_of_action(after).ok_or("unclosed action")?;
        let inside = &after[..close];
        let trimmed = inside.strip_suffix('-').filter(|inside| inside.ends_with(SPACES));
        trims = trimmed.is_some();
        found.push(Piece::Action(tokens(trimmed.unwrap_or(inside))?));
        rest = &after[close + 2..];
    }
    let rest = if trims { rest.trim_start_matches(SPACES) } else { rest };
    if !rest.is_empty() {
        found.push(Piece::Text(rest.to_owned()));
    }
    Ok(found)
}

/// Where the braces close which an action is in : not inside a text of it.
fn end_of_action(text: &str) -> Option<usize> {
    let mut quote = None;
    let mut letters = text.char_indices();
    while let Some((at, letter)) = letters.next() {
        match (quote, letter) {
            (None, '}') if text[at..].starts_with("}}") => return Some(at),
            (None, '"' | '\'' | '`') => quote = Some(letter),
            (Some('"' | '\''), '\\') => {
                letters.next();
            }
            (Some(open), letter) if open == letter => quote = None,
            _ => {}
        }
    }
    None
}

/// Reads the parts of one action.
struct Parts<'a> {
    tokens: &'a [Token],
}

impl Parts<'_> {
    fn next(&mut self) -> Option<Token> {
        let (first, rest) = self.tokens.split_first()?;
        self.tokens = rest;
        Some(first.clone())
    }

    fn take(&mut self, sign: &str) -> bool {
        let is_it = self.tokens.first()
            == Some(&Token::Sign(match sign {
                "(" => "(",
                ")" => ")",
                "|" => "|",
                "," => ",",
                ":=" => ":=",
                _ => "=",
            }));
        if is_it {
            self.next();
        }
        is_it
    }

    /// The fields which follow at once.
    fn fields(&mut self) -> Vec<String> {
        let mut fields = Vec::new();
        while let Some(Token::Field(name, false)) = self.tokens.first() {
            fields.push(name.clone());
            self.next();
        }
        fields
    }

    fn operand(&mut self) -> Result<Operand, String> {
        Ok(match self.next().ok_or("missing value for command")? {
            Token::Value(value) => Operand::Value(value),
            Token::Word(word) if FUNCTIONS.contains(&word.as_str()) => Operand::Function(word),
            Token::Word(word) => return Err(format!("function {word:?} not defined")),
            Token::Dot => Operand::Named(None, self.fields()),
            Token::Variable(name) => Operand::Named(Some(name), self.fields()),
            Token::Field(name, _) => {
                let mut fields = vec![name];
                fields.extend(self.fields());
                Operand::Named(None, fields)
            }
            Token::Sign("(") => {
                let inside = self.pipeline()?;
                if !self.take(")") {
                    return Err("unclosed left paren".to_owned());
                }
                Operand::Inside(Box::new(inside), self.fields())
            }
            Token::Sign(sign) => return Err(format!("unexpected {sign:?} in operand")),
        })
    }

    /// A pipeline up to its end, or to the parenthesis which closes it.
    fn pipeline(&mut self) -> Result<Pipeline, String> {
        let mut pipeline = Pipeline::default();
        let one = matches!(self.tokens, [Token::Variable(_), Token::Sign(":=" | "="), ..]);
        let two = matches!(
            self.tokens,
            [Token::Variable(_), Token::Sign(","), Token::Variable(_), Token::Sign(":=" | "="), ..]
        );
        if one || two {
            while let Some(Token::Variable(name)) = self.next() {
                pipeline.variables.push(name);
                if !self.take(",") {
                    break;
                }
            }
            pipeline.assigns = !self.take(":=") && self.take("=");
        }
        loop {
            let mut command = vec![self.operand()?];
            while !matches!(self.tokens.first(), None | Some(Token::Sign(")" | "|"))) {
                command.push(self.operand()?);
            }
            pipeline.commands.push(command);
            if !self.take("|") {
                return Ok(pipeline);
            }
        }
    }

    /// A pipeline which is all there is.
    fn whole(mut self) -> Result<Pipeline, String> {
        let pipeline = self.pipeline()?;
        if self.tokens.is_empty() { Ok(pipeline) } else { Err("unexpected right paren".to_owned()) }
    }
}

/// How a list of nodes ended.
enum End {
    /// `end`, or the end of the template.
    Closed,
    /// `else`, with what follows it.
    Else(Vec<Token>),
    Whole,
}

struct Reader {
    pieces: std::vec::IntoIter<Piece>,
    defined: BTreeMap<String, Vec<Node>>,
    /// How many `range` are open.
    ranges: usize,
}

impl Reader {
    fn nodes(&mut self) -> Result<(Vec<Node>, End), String> {
        let mut nodes = Vec::new();
        while let Some(piece) = self.pieces.next() {
            let tokens = match piece {
                Piece::Text(text) => {
                    nodes.push(Node::Text(text));
                    continue;
                }
                Piece::Action(tokens) => tokens,
            };
            let word = match tokens.first() {
                Some(Token::Word(word)) if KEYWORDS.contains(&word.as_str()) => word.clone(),
                None => return Err("missing value for command".to_owned()),
                Some(_) => {
                    nodes.push(Node::Action(Parts { tokens: &tokens }.whole()?));
                    continue;
                }
            };
            let rest = &tokens[1..];
            match word.as_str() {
                "end" => return Ok((nodes, End::Closed)),
                "else" => return Ok((nodes, End::Else(rest.to_vec()))),
                "if" | "with" => {
                    let is_if = word == "if";
                    let (branches, other) = self.branches(rest, is_if)?;
                    nodes.push(if is_if { Node::If(branches, other) } else { Node::With(branches, other) });
                }
                "range" => {
                    let over = Parts { tokens: rest }.whole()?;
                    self.ranges += 1;
                    let (body, end) = self.nodes()?;
                    self.ranges -= 1;
                    let other = match end {
                        End::Else(rest) if rest.is_empty() => self.until_the_end()?,
                        End::Closed => Vec::new(),
                        _ => return Err("unexpected EOF".to_owned()),
                    };
                    nodes.push(Node::Range(over, body, other));
                }
                "break" | "continue" if self.ranges == 0 => {
                    return Err(format!("{{{{{word}}}}} outside {{{{range}}}}"));
                }
                "break" => nodes.push(Node::Break),
                "continue" => nodes.push(Node::Continue),
                word => {
                    let Some(Token::Value(Value::String(name))) = rest.first() else {
                        return Err(format!("missing name of {word}"));
                    };
                    let given = &rest[1..];
                    let given = if given.is_empty() { None } else { Some(Parts { tokens: given }.whole()?) };
                    if word != "template" {
                        let body = self.until_the_end()?;
                        self.defined.insert(name.clone(), body);
                    }
                    if word != "define" {
                        nodes.push(Node::Template(name.clone(), given));
                    }
                }
            }
        }
        Ok((nodes, End::Whole))
    }

    fn until_the_end(&mut self) -> Result<Vec<Node>, String> {
        match self.nodes()? {
            (nodes, End::Closed) => Ok(nodes),
            (_, End::Else(_)) => Err("unexpected {{else}}".to_owned()),
            (_, End::Whole) => Err("unexpected EOF".to_owned()),
        }
    }

    /// The branches of an `if` or a `with` : each with its condition, and what is left when none holds.
    #[expect(clippy::type_complexity, reason = "the parts of a node")]
    fn branches(&mut self, first: &[Token], is_if: bool) -> Result<(Vec<(Pipeline, Vec<Node>)>, Vec<Node>), String> {
        let mut branches = Vec::new();
        let mut condition = Parts { tokens: first }.whole()?;
        loop {
            let (nodes, end) = self.nodes()?;
            branches.push((condition, nodes));
            match end {
                End::Closed => return Ok((branches, Vec::new())),
                End::Whole => return Err("unexpected EOF".to_owned()),
                End::Else(rest) if rest.is_empty() => return Ok((branches, self.until_the_end()?)),
                End::Else(rest) => match rest.first() {
                    Some(Token::Word(word)) if word == if is_if { "if" } else { "with" } => {
                        condition = Parts { tokens: &rest[1..] }.whole()?;
                    }
                    _ => return Err("unexpected words after {{else}}".to_owned()),
                },
            }
        }
    }
}

/// What a value is while a template is filled : `None` for what is not there.
type Found = Option<Value>;

/// How a part of a template ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Flow {
    On,
    Break,
    Continue,
}

/// The deepest a template calls others.
const DEEPEST: usize = 100;
/// The longest a mail becomes.
const LONGEST: usize = 4 * 1024 * 1024;

struct Writer<'a> {
    template: &'a Template,
    out: String,
    /// The place in the page ; none for a text.
    page: Option<Page>,
    variables: Vec<(String, Found)>,
    depth: usize,
}

impl Template {
    /// Reads a template.
    ///
    /// # Errors
    ///
    /// What is wrong with it, near the words of Go.
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut reader = Reader { pieces: pieces(text)?.into_iter(), defined: BTreeMap::new(), ranges: 0 };
        match reader.nodes()? {
            (nodes, End::Whole) => Ok(Self { nodes, defined: reader.defined }),
            (_, End::Closed) => Err("unexpected {{end}}".to_owned()),
            (_, End::Else(_)) => Err("unexpected {{else}}".to_owned()),
        }
    }

    /// Fills it with `data` : an object, whose fields are asked for by their names.
    ///
    /// # Errors
    ///
    /// What could not be done : two values which can not be compared, a field of what has none.
    pub fn render(&self, kind: Kind, data: &Map<String, Value>) -> Result<String, String> {
        let root = Some(Value::Object(data.clone()));
        let mut writer = Writer {
            template: self,
            out: String::new(),
            page: (kind == Kind::Html).then(Page::default),
            variables: vec![(String::new(), root.clone())],
            depth: 0,
        };
        writer.write(&self.nodes, &root)?;
        Ok(writer.out)
    }
}

/// Whether a value counts as true.
fn is_true(value: &Found) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::Bool(flag)) => *flag,
        Some(Value::Number(number)) => number.as_f64() != Some(0.0),
        Some(Value::String(text)) => !text.is_empty(),
        Some(Value::Array(items)) => !items.is_empty(),
        Some(Value::Object(map)) => !map.is_empty(),
    }
}

/// Go's name of the type of a value.
const fn kind_of(value: &Value) -> &'static str {
    match value {
        Value::Null => "nil",
        Value::Bool(_) => "bool",
        Value::Number(_) => "float64",
        Value::String(_) => "string",
        Value::Array(_) => "[]interface {}",
        Value::Object(_) => "map[string]interface {}",
    }
}

/// A number with its digits, no fraction where there is none.
fn written(number: &serde_json::Number) -> String {
    match number.as_f64() {
        Some(whole) if !number.is_i64() && !number.is_u64() && whole.fract() == 0.0 && whole.abs() < 1e21 => {
            format!("{whole:.0}")
        }
        _ => number.to_string(),
    }
}

/// A value as `fmt.Sprint` writes it.
fn shown(value: &Value) -> String {
    match value {
        Value::Null => "<nil>".to_owned(),
        Value::Bool(flag) => flag.to_string(),
        Value::Number(number) => written(number),
        Value::String(text) => text.clone(),
        Value::Array(items) => format!("[{}]", items.iter().map(shown).collect::<Vec<_>>().join(" ")),
        Value::Object(map) => {
            let mut pairs: Vec<String> = map.iter().map(|(key, value)| format!("{key}:{}", shown(value))).collect();
            pairs.sort();
            format!("map[{}]", pairs.join(" "))
        }
    }
}

/// The fields of a value, one after the other.
fn field(mut value: Found, fields: &[String]) -> Result<Found, String> {
    for name in fields {
        value = match value {
            Some(Value::Object(mut map)) => map.remove(name),
            // (Nothing has nothing in it.)
            None | Some(Value::Null) => None,
            Some(other) => return Err(format!("can't evaluate field {name} in type {}", kind_of(&other))),
        };
    }
    Ok(value)
}

impl Writer<'_> {
    fn text(&mut self, text: &str) -> Result<(), String> {
        if let Some(page) = &mut self.page {
            page.pass(text);
        }
        self.push(text)
    }

    fn push(&mut self, text: &str) -> Result<(), String> {
        if self.out.len() + text.len() > LONGEST {
            return Err("the template writes too much".to_owned());
        }
        self.out.push_str(text);
        Ok(())
    }

    fn print(&mut self, value: &Found) -> Result<(), String> {
        // (A page leaves out what is not there ; a line of text does so here too.)
        let value = value.as_ref().unwrap_or(&Value::Null);
        let text = if value.is_null() { String::new() } else { shown(value) };
        let text = match &self.page {
            Some(page) => page.escape(value, &text),
            // (A subject is one line, whatever somebody calls themselves.)
            None => text.chars().filter(|letter| !letter.is_control()).collect(),
        };
        self.push(&text)
    }

    /// Writes nodes, what they declare forgotten after them.
    fn write(&mut self, nodes: &[Node], dot: &Found) -> Result<Flow, String> {
        let known = self.variables.len();
        let mut flow = Flow::On;
        for node in nodes {
            flow = match node {
                Node::Text(text) => self.text(text).map(|()| Flow::On)?,
                Node::Action(pipeline) => {
                    let value = self.value(pipeline, dot)?;
                    if pipeline.variables.is_empty() {
                        self.print(&value)?;
                    }
                    Flow::On
                }
                Node::If(branches, other) => self.branch(branches, other, dot, false)?,
                Node::With(branches, other) => self.branch(branches, other, dot, true)?,
                Node::Range(over, body, other) => self.range(over, body, other, dot)?,
                Node::Template(name, given) => {
                    let given = given.as_ref().map(|given| self.value(given, dot)).transpose()?.flatten();
                    let template = self.template;
                    let nodes = template.defined.get(name).ok_or_else(|| format!("template {name:?} not defined"))?;
                    if self.depth >= DEEPEST {
                        return Err("exceeded maximum template depth".to_owned());
                    }
                    // (It sees its own variables alone.)
                    let outside = std::mem::replace(&mut self.variables, vec![(String::new(), given.clone())]);
                    self.depth += 1;
                    self.write(nodes, &given)?;
                    self.depth -= 1;
                    self.variables = outside;
                    Flow::On
                }
                Node::Break => Flow::Break,
                Node::Continue => Flow::Continue,
            };
            if flow != Flow::On {
                break;
            }
        }
        self.variables.truncate(known);
        Ok(flow)
    }

    fn branch(
        &mut self,
        branches: &[(Pipeline, Vec<Node>)],
        other: &[Node],
        dot: &Found,
        with: bool,
    ) -> Result<Flow, String> {
        let known = self.variables.len();
        let mut chosen = (other, dot.clone());
        for (condition, nodes) in branches {
            let value = self.value(condition, dot)?;
            if is_true(&value) {
                chosen = (nodes, if with { value } else { dot.clone() });
                break;
            }
        }
        let flow = self.write(chosen.0, &chosen.1);
        self.variables.truncate(known);
        flow
    }

    fn range(&mut self, over: &Pipeline, body: &[Node], other: &[Node], dot: &Found) -> Result<Flow, String> {
        let known = self.variables.len();
        let plain = Pipeline { variables: Vec::new(), assigns: false, commands: over.commands.clone() };
        let items: Vec<(Value, Value)> = match self.value(&plain, dot)? {
            None | Some(Value::Null) => Vec::new(),
            Some(Value::Array(items)) => {
                items.into_iter().enumerate().map(|(at, item)| (Value::from(at), item)).collect()
            }
            Some(Value::Object(map)) => {
                let mut pairs: Vec<(String, Value)> = map.into_iter().collect();
                pairs.sort_by(|(one, _), (other, _)| one.cmp(other));
                pairs.into_iter().map(|(key, value)| (Value::String(key), value)).collect()
            }
            Some(Value::Number(count)) if count.as_i64().is_some() => {
                let count = count.as_i64().unwrap_or(0).clamp(0, 100_000);
                (0..count).map(|at| (Value::from(at), Value::from(at))).collect()
            }
            Some(value) => return Err(format!("range can't iterate over {}", shown(&value))),
        };
        if items.is_empty() {
            return self.write(other, dot);
        }
        for (key, item) in items {
            match &over.variables[..] {
                [] => {}
                [name] => self.set(name, Some(item.clone()), over.assigns)?,
                [first, second, ..] => {
                    self.set(first, Some(key), over.assigns)?;
                    self.set(second, Some(item.clone()), over.assigns)?;
                }
            }
            let flow = self.write(body, &Some(item))?;
            if !over.assigns {
                self.variables.truncate(known);
            }
            if flow == Flow::Break {
                break;
            }
        }
        Ok(Flow::On)
    }

    fn set(&mut self, name: &str, value: Found, assigns: bool) -> Result<(), String> {
        if !assigns {
            self.variables.push((name.to_owned(), value));
            return Ok(());
        }
        let known = self.variables.iter_mut().rev().find(|(known, _)| known == name);
        known.ok_or_else(|| format!("undefined variable: ${name}"))?.1 = value;
        Ok(())
    }

    fn value(&mut self, pipeline: &Pipeline, dot: &Found) -> Result<Found, String> {
        let mut value: Option<Found> = None;
        let last = pipeline.commands.len().saturating_sub(1);
        for (at, command) in pipeline.commands.iter().enumerate() {
            let [first, given @ ..] = &command[..] else { continue };
            value = Some(match first {
                Operand::Function(name) => {
                    // (A page escapes by itself what `html` would escape once more.)
                    if name == "html" && at == last && given.is_empty() && self.page.is_some() {
                        Some(value.flatten().filter(|value| !value.is_null()).unwrap_or_else(|| NO_VALUE.into()))
                    } else {
                        self.call(name, given, value, dot)?
                    }
                }
                _ if !given.is_empty() || value.is_some() => {
                    return Err("can't give argument to non-function".to_owned());
                }
                operand => self.operand(operand, dot)?,
            });
        }
        let value = value.unwrap_or_default();
        for name in &pipeline.variables {
            self.set(name, value.clone(), pipeline.assigns)?;
        }
        Ok(value)
    }

    fn operand(&mut self, operand: &Operand, dot: &Found) -> Result<Found, String> {
        match operand {
            Operand::Value(value) => Ok(Some(value.clone())),
            Operand::Named(None, fields) => field(dot.clone(), fields),
            Operand::Named(Some(name), fields) => {
                let known = self.variables.iter().rev().find(|(known, _)| known == name);
                let known = known.ok_or_else(|| format!("undefined variable: ${name}"))?;
                field(known.1.clone(), fields)
            }
            Operand::Inside(inside, fields) => {
                let value = self.value(inside, dot)?;
                field(value, fields)
            }
            Operand::Function(name) => self.call(name, &[], None, dot),
        }
    }

    /// Calls a function of Go's : its operands, then what the pipeline made before.
    fn call(&mut self, name: &str, given: &[Operand], piped: Option<Found>, dot: &Found) -> Result<Found, String> {
        if matches!(name, "and" | "or") {
            // (The operands after the one which decides are not looked at.)
            let mut last = None;
            for operand in given {
                last = Some(self.operand(operand, dot)?);
                if last.as_ref().is_some_and(is_true) == (name == "or") {
                    return Ok(last.flatten());
                }
            }
            return piped.or(last).ok_or_else(|| format!("wrong number of args for {name}: want at least 1 got 0"));
        }
        let mut values = given.iter().map(|operand| self.operand(operand, dot)).collect::<Result<Vec<_>, _>>()?;
        values.extend(piped);
        called(name, &values)
    }
}

/// How two values stand : `None` when either is not there.
fn compared(one: &Found, other: &Found) -> Result<Option<std::cmp::Ordering>, String> {
    let (Some(one), Some(other)) = (one, other) else { return Ok(None) };
    match (one, other) {
        (Value::Null, _) | (_, Value::Null) => Ok(None),
        (Value::String(one), Value::String(other)) => Ok(Some(one.as_bytes().cmp(other.as_bytes()))),
        (Value::Number(one), Value::Number(other)) => Ok(one.as_f64().partial_cmp(&other.as_f64())),
        (Value::Bool(one), Value::Bool(other)) => Ok(Some(one.cmp(other))),
        _ => Err("incompatible types for comparison".to_owned()),
    }
}

/// What a function makes of its values.
fn called(name: &str, values: &[Found]) -> Result<Found, String> {
    use std::cmp::Ordering::{Equal, Greater, Less};
    let count = |least: usize, most: usize| {
        if (least..=most).contains(&values.len()) {
            Ok(())
        } else {
            Err(format!("wrong number of args for {name}: want {least} got {}", values.len()))
        }
    };
    let there: Vec<&Value> = values.iter().map(|value| value.as_ref().unwrap_or(&Value::Null)).collect();
    let text = |text: String| Ok(Some(Value::String(text)));
    let flag = |flag: bool| Ok(Some(Value::Bool(flag)));
    match name {
        "not" => {
            count(1, 1)?;
            flag(!is_true(&values[0]))
        }
        "eq" => {
            count(2, usize::MAX)?;
            for other in &values[1..] {
                let same = match compared(&values[0], other)? {
                    Some(order) => order == Equal,
                    None => {
                        !values[0].as_ref().is_some_and(|value| !value.is_null())
                            == !other.as_ref().is_some_and(|value| !value.is_null())
                    }
                };
                if same {
                    return flag(true);
                }
            }
            flag(false)
        }
        "ne" => {
            count(2, 2)?;
            Ok(called("eq", values)?.map(|same| Value::Bool(same != Value::Bool(true))))
        }
        "lt" | "le" | "gt" | "ge" => {
            count(2, 2)?;
            let order = compared(&values[0], &values[1])?.ok_or("invalid type for comparison")?;
            flag(match name {
                "lt" => order == Less,
                "le" => order != Greater,
                "gt" => order == Greater,
                _ => order != Less,
            })
        }
        "len" => {
            count(1, 1)?;
            let length = match there[0] {
                Value::String(text) => text.len(),
                Value::Array(items) => items.len(),
                Value::Object(map) => map.len(),
                Value::Null => return Err("len of nil pointer".to_owned()),
                other => return Err(format!("len of type {}", kind_of(other))),
            };
            Ok(Some(Value::from(length)))
        }
        "index" => {
            count(1, usize::MAX)?;
            let mut found = values[0].clone();
            for key in &there[1..] {
                found = match (found, key) {
                    (Some(Value::Object(mut map)), Value::String(key)) => map.remove(key),
                    (Some(Value::Array(mut items)), Value::Number(at)) => {
                        let at = at.as_u64().and_then(|at| usize::try_from(at).ok()).filter(|at| *at < items.len());
                        Some(items.swap_remove(at.ok_or_else(|| format!("index out of range: {key}"))?))
                    }
                    (None | Some(Value::Null), _) => return Err("index of untyped nil".to_owned()),
                    (Some(value), _) => return Err(format!("can't index item of type {}", kind_of(&value))),
                };
            }
            Ok(found)
        }
        "slice" => {
            count(1, 3)?;
            let bound = |at: usize, other: usize| match there.get(at) {
                None => Ok(other),
                Some(value) => value
                    .as_u64()
                    .and_then(|at| usize::try_from(at).ok())
                    .filter(|at| *at <= other)
                    .ok_or_else(|| format!("index out of range: {value}")),
            };
            match there[0] {
                Value::String(whole) => {
                    let (from, to) = (bound(1, whole.len())?, bound(2, whole.len())?);
                    let part = whole.as_bytes().get(from..to).ok_or("invalid slice index")?;
                    text(String::from_utf8_lossy(part).into_owned())
                }
                Value::Array(items) => {
                    let (from, to) = (bound(1, items.len())?, bound(2, items.len())?);
                    Ok(Some(Value::Array(items.get(from..to).ok_or("invalid slice index")?.to_vec())))
                }
                other => Err(format!("can't slice item of type {}", kind_of(other))),
            }
        }
        "print" => text(sprint(&there)),
        "println" => text(format!("{}\n", there.iter().map(|value| shown(value)).collect::<Vec<_>>().join(" "))),
        "printf" => match there.split_first() {
            Some((Value::String(format), rest)) => text(printf(format, rest)),
            _ => Err("wrong type for value; expected string".to_owned()),
        },
        "html" => text(html::escaped(&told(&there), false)),
        "urlquery" => text(html::query_escaped(&told(&there), true)),
        "js" => text(html::js_escaped(&told(&there))),
        other => Err(format!("{other} of a value which is no function")),
    }
}

/// What Go's own escapers write for what is not there.
const NO_VALUE: &str = "<no value>";

/// The values one of Go's own escapers is given, as a text.
fn told(values: &[&Value]) -> String {
    let nothing = Value::from(NO_VALUE);
    sprint(&values.iter().map(|value| if value.is_null() { &nothing } else { *value }).collect::<Vec<_>>())
}

/// `fmt.Sprint` : a space between two values which are no texts.
fn sprint(values: &[&Value]) -> String {
    let mut out = String::new();
    for (at, value) in values.iter().enumerate() {
        if at > 0 && !value.is_string() && !values[at - 1].is_string() {
            out.push(' ');
        }
        out.push_str(&shown(value));
    }
    out
}

/// `fmt.Sprintf`, for the verbs of texts, numbers and flags.
fn printf(format: &str, values: &[&Value]) -> String {
    let mut out = String::new();
    let mut rest = format;
    let mut values = values.iter();
    while let Some(at) = rest.find('%') {
        out.push_str(&rest[..at]);
        let spec = &rest[at + 1..];
        let end =
            spec.find(|letter: char| !matches!(letter, '0'..='9' | '.' | '-' | '+' | ' ' | '#')).unwrap_or(spec.len());
        let Some(verb) = spec[end..].chars().next() else {
            out.push_str("%!(NOVERB)");
            return out;
        };
        rest = &spec[end + verb.len_utf8()..];
        if verb == '%' {
            out.push('%');
            continue;
        }
        let Some(value) = values.next() else {
            out.push_str(&format!("%!{verb}(MISSING)"));
            continue;
        };
        let (width, precision) = spec[..end]
            .split_once('.')
            .map_or((&spec[..end], None), |(width, precision)| (width, Some(precision.parse::<usize>().unwrap_or(0))));
        let flags = width.len() - width.trim_start_matches(['-', '+', ' ', '#', '0']).len();
        let (flags, width) = width.split_at(flags);
        let written = match (verb, value) {
            (verb, Value::Null) if verb != 'v' => format!("%!{verb}(<nil>)"),
            ('v' | 's', value) => {
                let whole = shown(value);
                precision.map_or(whole.clone(), |most| whole.chars().take(most).collect())
            }
            ('d', Value::Number(number)) => written(number),
            ('f' | 'F', Value::Number(number)) => {
                format!("{:.*}", precision.unwrap_or(6), number.as_f64().unwrap_or_default())
            }
            ('g', Value::Number(number)) => written(number),
            ('t', Value::Bool(flag)) => flag.to_string(),
            ('q', Value::String(text)) => format!("{text:?}"),
            ('x', Value::Number(number)) => format!("{:x}", number.as_i64().unwrap_or_default()),
            ('X', Value::Number(number)) => format!("{:X}", number.as_i64().unwrap_or_default()),
            ('x', Value::String(text)) => text.bytes().map(|byte| format!("{byte:02x}")).collect(),
            (verb, value) => format!("%!{verb}({}={})", kind_of(value), shown(value)),
        };
        let written = if flags.contains('+') && value.is_number() && !written.starts_with('-') {
            format!("+{written}")
        } else {
            written
        };
        let missing = width.parse::<usize>().unwrap_or(0).min(1000).saturating_sub(written.chars().count());
        if flags.contains('-') {
            out.push_str(&written);
            out.extend(std::iter::repeat_n(' ', missing));
        } else {
            let filling = if flags.contains('0') && value.is_number() { '0' } else { ' ' };
            out.extend(std::iter::repeat_n(filling, missing));
            out.push_str(&written);
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests;
