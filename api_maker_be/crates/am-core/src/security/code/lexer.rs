//! The tokens of a piece of code of an account, in any language API Maker runs ([`Family`]) : what the reader of
//! the code ([`super::reader`]) walks over.
//!
//! Comments are dropped. A string is one token with what it says ; the parts of a string which are code (`${a}` of
//! TypeScript) are tokens of their own, inside it. A line break which ends a statement is a token too : outside round
//! and square brackets. Nothing is parsed : a token knows its place and how many brackets it is in, which is what the rules of
//! the report need. Code which does not lex (a string which never ends, a bracket which closes nothing) still gives
//! its tokens, with the first such error.

use am_sandbox::Family;

/// What a token is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A name : `g`, `req`, `$row`.
    Ident,
    /// A string, a character, a template, a regular expression of TypeScript.
    Str,
    /// A number.
    Num,
    /// An operator or a bracket : `.`, `->`, `?.`, `=`, `(` ...
    Punct,
    /// The end of a line which ends a statement.
    Newline,
}

/// One token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    /// What it is.
    pub kind: Kind,
    /// The name, the operator, or the text as written for a string or a number.
    pub text: String,
    /// What a string says : its escapes read, the code it holds left out.
    pub value: String,
    /// The code a string holds, each part as its tokens.
    pub holes: Vec<Vec<Token>>,
    /// Where it starts in the code, in bytes.
    pub start: usize,
    /// Where it ends in the code, in bytes.
    pub end: usize,
    /// How many brackets it is in : a bracket itself is outside them.
    pub depth: u32,
}

impl Token {
    /// Whether it is this operator or bracket.
    #[must_use]
    pub fn is(&self, punct: &str) -> bool {
        self.kind == Kind::Punct && self.text == punct
    }

    /// Whether it is this name, as written.
    #[must_use]
    pub fn is_name(&self, name: &str) -> bool {
        self.kind == Kind::Ident && self.text == name
    }

    /// Whether it is a string the code puts nothing into : a literal.
    #[must_use]
    pub fn is_literal(&self) -> bool {
        self.kind == Kind::Str && self.holes.is_empty()
    }
}

/// The tokens of a piece of code, and what was wrong with it.
#[derive(Debug, Clone, Default)]
pub struct Lexed {
    /// The tokens, in their order.
    pub tokens: Vec<Token>,
    /// The first thing which did not lex, in words, with its line.
    pub error: Option<String>,
}

/// Where the lines of a piece of code start : to tell the line and the column of a place.
#[derive(Debug, Clone)]
pub struct Lines {
    starts: Vec<usize>,
}

impl Lines {
    /// The lines of a code.
    #[must_use]
    pub fn of(code: &str) -> Self {
        let mut starts = vec![0];
        starts.extend(code.match_indices('\n').map(|(at, _)| at + 1));
        Self { starts }
    }

    /// The line (from 1) of a place, in bytes.
    #[must_use]
    pub fn line(&self, offset: usize) -> usize {
        self.starts.partition_point(|start| *start <= offset).max(1)
    }

    /// The line (from 1) and the column (from 1, in letters) of a place.
    #[must_use]
    pub fn place(&self, code: &str, offset: usize) -> (usize, usize) {
        let line = self.line(offset);
        let start = self.starts[line - 1];
        let offset = offset.min(code.len());
        let column = code.get(start..offset).map_or(1, |before| before.chars().count() + 1);
        (line, column)
    }

    /// Where a line (from 1) starts, in bytes.
    #[must_use]
    pub fn start_of(&self, line: usize) -> Option<usize> {
        self.starts.get(line.checked_sub(1)?).copied()
    }

    /// How many lines there are.
    #[must_use]
    pub fn count(&self) -> usize {
        self.starts.len()
    }
}

/// The operators, the longest first : the first which matches is the one.
const PUNCTS: [&str; 62] = [
    ">>>=", "...", "===", "!==", "**=", "<<=", ">>=", "??=", "?->", "!!.", "||=", "&&=", "<=>", "->", "=>", "::", ":=",
    "==", "!=", "<=", ">=", "&&", "||", "??", "?.", "!!", "++", "--", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=",
    "<<", "**", "..", "(", ")", "[", "]", "{", "}", ",", ";", ".", ":", "=", "+", "-", "*", "/", "%", "<", ">", "!",
    "?", "&", "|", "^",
];

/// The names after which a `/` starts a regular expression of TypeScript, not a division.
const BEFORE_A_REGEX: [&str; 14] = [
    "return",
    "typeof",
    "instanceof",
    "in",
    "of",
    "new",
    "delete",
    "void",
    "throw",
    "case",
    "do",
    "else",
    "yield",
    "await",
];

/// Lexes a piece of code of a language.
#[must_use]
pub fn lex(code: &str, family: Family) -> Lexed {
    let mut lexer = Lexer { code, bytes: code.as_bytes(), at: 0, family, open: Vec::new(), error: None };
    // A first line `#!` is no code.
    if code.starts_with("#!") {
        lexer.at = code.find('\n').unwrap_or(code.len());
    }
    let tokens = lexer.tokens(false);
    if lexer.error.is_none()
        && let Some((bracket, at)) = lexer.open.first()
    {
        let line = Lines::of(code).line(*at);
        lexer.error = Some(format!("a \"{}\" opened on line {line} is never closed", char::from(*bracket)));
    }
    Lexed { tokens, error: lexer.error }
}

/// How a string holds code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Holes {
    /// It holds none.
    None,
    /// `${a}` : templates of TypeScript.
    DollarBrace,
}

/// How a string is written : the quotes it opens with, the text which ends it, what is read inside.
#[derive(Debug, Clone, Copy)]
struct Quote<'s> {
    /// How many letters open it.
    open: usize,
    /// What ends it.
    end: &'s str,
    holes: Holes,
    /// Whether it may go on past a line.
    multiline: bool,
}

impl<'s> Quote<'s> {
    /// A string between two `end`, its escapes read, holding no code.
    fn plain(end: &'s str, multiline: bool) -> Self {
        Self { open: end.len(), end, holes: Holes::None, multiline }
    }
}

struct Lexer<'a> {
    code: &'a str,
    bytes: &'a [u8],
    at: usize,
    family: Family,
    /// The brackets which are open, each with where it was opened.
    open: Vec<(u8, usize)>,
    error: Option<String>,
}

impl<'a> Lexer<'a> {
    fn peek(&self, ahead: usize) -> u8 {
        self.bytes.get(self.at + ahead).copied().unwrap_or(0)
    }

    fn rest(&self) -> &'a str {
        self.code.get(self.at..).unwrap_or_default()
    }

    fn fail(&mut self, at: usize, what: &str) {
        if self.error.is_none() {
            let line = Lines::of(self.code).line(at);
            self.error = Some(format!("{what} on line {line}"));
        }
    }

    fn depth(&self) -> u32 {
        u32::try_from(self.open.len()).unwrap_or(u32::MAX)
    }

    fn token(&self, kind: Kind, start: usize, text: String) -> Token {
        Token { kind, text, value: String::new(), holes: Vec::new(), start, end: self.at, depth: self.depth() }
    }

    /// The tokens up to the end, or up to the `}` which closes what was open when the call started (the code of a
    /// string), which is read.
    fn tokens(&mut self, until_brace: bool) -> Vec<Token> {
        let mut tokens: Vec<Token> = Vec::new();
        let floor = self.open.len();
        let family = self.family;
        while self.at < self.bytes.len() {
            let byte = self.peek(0);
            match byte {
                b'\n' => {
                    let ends_a_statement =
                        self.open.len() == floor || self.open.last().is_some_and(|(bracket, _)| *bracket == b'{');
                    let start = self.at;
                    self.at += 1;
                    if ends_a_statement && tokens.last().is_some_and(|last| last.kind != Kind::Newline) {
                        tokens.push(self.token(Kind::Newline, start, "\n".to_owned()));
                    }
                }
                b' ' | b'\t' | b'\r' | 0x0c => self.at += 1,
                b'/' if self.peek(1) == b'/' => self.skip_line(),
                b'/' if self.peek(1) == b'*' => self.skip_block_comment(),
                b'}' if until_brace && self.open.len() == floor => {
                    self.at += 1;
                    return tokens;
                }
                b'"' | b'\'' | b'`' => {
                    let token = self.string();
                    tokens.push(token);
                }
                b'/' if family == Family::JavaScript && regex_may_start(tokens.last()) => {
                    let token = self.regex();
                    tokens.push(token);
                }
                b'0'..=b'9' => {
                    let token = self.number();
                    tokens.push(token);
                }
                b'.' if self.peek(1).is_ascii_digit() && self.peek(1) != b'.' && !self.rest().starts_with("..") => {
                    let token = self.number();
                    tokens.push(token);
                }
                _ if is_name_start(byte) || byte == b'$' || byte == b'@' => {
                    let token = self.name_or_prefixed_string();
                    tokens.push(token);
                }
                _ => {
                    let token = self.punct();
                    tokens.push(token);
                }
            }
        }
        tokens
    }

    fn skip_line(&mut self) {
        while self.at < self.bytes.len() && self.peek(0) != b'\n' {
            self.at += 1;
        }
    }

    fn skip_block_comment(&mut self) {
        let start = self.at;
        self.at += 2;
        while self.at < self.bytes.len() {
            if self.peek(0) == b'*' && self.peek(1) == b'/' {
                self.at += 2;
                return;
            }
            self.at += 1;
        }
        self.fail(start, "a comment which never ends");
    }

    fn number(&mut self) -> Token {
        let start = self.at;
        self.at += 1;
        while self.at < self.bytes.len() {
            let byte = self.peek(0);
            let exponent = matches!(byte, b'+' | b'-')
                && matches!(self.bytes.get(self.at - 1), Some(b'e' | b'E'))
                && !self.code[start..self.at].starts_with("0x");
            if byte.is_ascii_alphanumeric()
                || byte == b'_'
                || exponent
                || (byte == b'.' && self.peek(1).is_ascii_digit())
            {
                self.at += 1;
            } else {
                break;
            }
        }
        self.token(Kind::Num, start, self.code[start..self.at].to_owned())
    }

    fn punct(&mut self) -> Token {
        let start = self.at;
        let rest = self.rest();
        let Some(mut punct) = PUNCTS.iter().find(|punct| rest.starts_with(**punct)).copied() else {
            // A letter of no operator here (`#`, `~`, `\` ...) : one token of its own.
            let length = rest.chars().next().map_or(1, char::len_utf8);
            self.at += length;
            return self.token(Kind::Punct, start, rest[..length].to_owned());
        };
        // `a ?.5 : b` is a condition : `?.` before a digit is no access.
        if punct == "?." && self.peek(2).is_ascii_digit() {
            punct = "?";
        }
        match punct {
            "(" | "[" | "{" => {
                let token = self.token(Kind::Punct, start, punct.to_owned());
                self.open.push((punct.as_bytes()[0], start));
                self.at += 1;
                Token { end: self.at, ..token }
            }
            ")" | "]" | "}" => {
                let wanted = match punct {
                    ")" => b'(',
                    "]" => b'[',
                    _ => b'{',
                };
                match self.open.pop() {
                    Some((bracket, _)) if bracket == wanted => {}
                    Some((bracket, opened)) => {
                        let line = Lines::of(self.code).line(opened);
                        self.fail(
                            start,
                            &format!("a \"{punct}\" closes the \"{}\" of line {line}", char::from(bracket)),
                        );
                    }
                    None => self.fail(start, &format!("a \"{punct}\" closes nothing")),
                }
                self.at += 1;
                self.token(Kind::Punct, start, punct.to_owned())
            }
            _ => {
                self.at += punct.len();
                self.token(Kind::Punct, start, punct.to_owned())
            }
        }
    }

    /// A name, or a decorator.
    fn name_or_prefixed_string(&mut self) -> Token {
        let start = self.at;
        if self.peek(0) == b'@' {
            // A decorator.
            self.at += 1;
            return self.token(Kind::Punct, start, self.code[start..self.at].to_owned());
        }
        self.name()
    }

    fn is_name_part_here(&self, byte: u8) -> bool {
        is_name_part(byte) || (byte == b'$' && self.family == Family::JavaScript)
    }

    fn name(&mut self) -> Token {
        let start = self.at;
        while self.at < self.bytes.len() && self.is_name_part_here(self.peek(0)) {
            self.at += 1;
        }
        if self.at == start {
            self.at += 1;
        }
        self.token(Kind::Ident, start, self.code[start..self.at].to_owned())
    }

    /// A string which starts at the quote under the cursor, written without a prefix.
    fn string(&mut self) -> Token {
        let start = self.at;
        let quote = self.peek(0);
        match (self.family, quote) {
            (Family::JavaScript, b'`') => {
                self.quoted(start, &Quote { holes: Holes::DollarBrace, ..Quote::plain("`", true) })
            }
            (_, b'"') => self.quoted(start, &Quote::plain("\"", false)),
            (_, b'\'') => self.quoted(start, &Quote::plain("'", false)),
            (_, _) => {
                self.at += 1;
                self.token(Kind::Punct, start, self.code[start..self.at].to_owned())
            }
        }
    }

    /// A string from the cursor (on its opening quotes) up to its end, its escapes read as `quote` says and the
    /// code it holds read as tokens.
    fn quoted(&mut self, start: usize, quote: &Quote<'_>) -> Token {
        self.at += quote.open;
        let mut value = String::new();
        let mut parts: Vec<Vec<Token>> = Vec::new();
        loop {
            if self.at >= self.bytes.len() {
                self.fail(start, "a string which never ends");
                break;
            }
            let rest = self.rest();
            if rest.starts_with(quote.end) {
                self.at += quote.end.len();
                break;
            }
            let byte = self.peek(0);
            if byte == b'\n' && !quote.multiline {
                self.fail(start, "a string which never ends");
                break;
            }
            if byte == b'\\' {
                let (read, length) = escape(&rest[1..]);
                value.push_str(&read);
                self.at += 1 + length;
                continue;
            }
            if let Some(hole) = self.hole(quote.holes) {
                parts.push(hole);
                continue;
            }
            let letter = rest.chars().next().unwrap_or_default();
            value.push(letter);
            self.at += letter.len_utf8().max(1);
        }
        let text = self.code.get(start..self.at).unwrap_or_default().to_owned();
        Token { kind: Kind::Str, text, value, holes: parts, start, end: self.at, depth: self.depth() }
    }

    /// The code a string holds at the cursor, read as its tokens : `None` for a letter of the string.
    fn hole(&mut self, holes: Holes) -> Option<Vec<Token>> {
        if holes == Holes::DollarBrace && self.rest().starts_with("${") {
            self.at += 2;
            return Some(self.tokens(true));
        }
        None
    }

    /// A regular expression of TypeScript : `/a[/]b/g`.
    fn regex(&mut self) -> Token {
        let start = self.at;
        self.at += 1;
        let mut in_class = false;
        let mut pattern_end = None;
        while pattern_end.is_none() {
            match self.peek(0) {
                0 | b'\n' => {
                    self.fail(start, "a regular expression which never ends");
                    pattern_end = Some(self.at);
                }
                b'\\' => self.at += 2,
                b'[' => {
                    in_class = true;
                    self.at += 1;
                }
                b']' => {
                    in_class = false;
                    self.at += 1;
                }
                b'/' if !in_class => {
                    pattern_end = Some(self.at);
                    self.at += 1;
                }
                _ => self.at += self.rest().chars().next().map_or(1, char::len_utf8),
            }
        }
        let value = self.code.get(start + 1..pattern_end.unwrap_or(self.at)).unwrap_or_default().to_owned();
        while self.peek(0).is_ascii_alphabetic() {
            self.at += 1;
        }
        let mut token = self.token(Kind::Str, start, self.code[start..self.at.min(self.bytes.len())].to_owned());
        token.value = value;
        token
    }
}

/// What an escape says (the text after its `\`), and how many bytes it takes.
fn escape(after: &str) -> (String, usize) {
    let Some(first) = after.chars().next() else { return (String::new(), 0) };
    let simple = |letter: char| (letter.to_string(), first.len_utf8());
    match first {
        'n' => simple('\n'),
        't' => simple('\t'),
        'r' => simple('\r'),
        '0' => simple('\0'),
        'b' => simple('\u{8}'),
        'f' => simple('\u{c}'),
        'v' => simple('\u{b}'),
        'x' => {
            let hex: String = after[1..].chars().take(2).collect();
            match u8::from_str_radix(&hex, 16) {
                Ok(code) if hex.len() == 2 => (char::from(code).to_string(), 3),
                _ => simple('x'),
            }
        }
        'u' => {
            if let Some(braced) = after[1..].strip_prefix('{')
                && let Some(close) = braced.find('}')
            {
                let read = u32::from_str_radix(&braced[..close], 16).ok().and_then(char::from_u32);
                return (read.map(String::from).unwrap_or_default(), close + 3);
            }
            let hex: String = after[1..].chars().take(4).collect();
            match u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                Some(letter) if hex.len() == 4 => (letter.to_string(), 5),
                _ => simple('u'),
            }
        }
        '\n' => (String::new(), 1),
        other => simple(other),
    }
}

/// Whether a `/` after this token starts a regular expression.
fn regex_may_start(before: Option<&Token>) -> bool {
    match before {
        None => true,
        Some(token) => match token.kind {
            Kind::Num | Kind::Str => false,
            Kind::Ident => BEFORE_A_REGEX.contains(&token.text.as_str()),
            Kind::Punct => !matches!(token.text.as_str(), ")" | "]" | "}" | "++" | "--"),
            Kind::Newline => true,
        },
    }
}

fn is_name_start(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || byte == b'_' || byte >= 0x80
}

fn is_name_part(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte >= 0x80
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(code: &str) -> Vec<String> {
        let tokens = lex(code, Family::JavaScript).tokens;
        tokens.into_iter().filter(|token| token.kind == Kind::Str).map(|token| token.value).collect()
    }

    fn names(tokens: &[Token]) -> Vec<&str> {
        tokens.iter().filter(|token| token.kind == Kind::Ident).map(|token| token.text.as_str()).collect()
    }

    fn puncts(tokens: &[Token]) -> Vec<&str> {
        tokens.iter().filter(|token| token.kind == Kind::Punct).map(|token| token.text.as_str()).collect()
    }

    #[test]
    fn comments_are_dropped() {
        assert_eq!(names(&lex("a // b\n/* c */ d", Family::JavaScript).tokens), ["a", "d"]);
        // A block comment ends with its first `*/`.
        assert_eq!(names(&lex("a /* b /* c */ d", Family::JavaScript).tokens), ["a", "d"]);
        let open = lex("a /* b", Family::JavaScript).error;
        assert!(open.is_some_and(|error| error.contains("comment which never ends")));
    }

    #[test]
    fn strings_say_what_they_say() {
        assert_eq!(strings(r#"a = 'it\'s' + "b\nc""#), ["it's", "b\nc"]);
        assert_eq!(strings(r#"a = "A\x42""#), ["AB"]);
        assert_eq!(strings("a = `one\ntwo`"), ["one\ntwo"]);
        assert!(lex("a = 'never", Family::JavaScript).error.is_some());
        let broken = lex("s = \"one\ntwo\"", Family::JavaScript).error;
        assert!(broken.is_some_and(|error| error.ends_with("on line 1")));
    }

    #[test]
    fn the_code_inside_a_template_is_tokens_of_its_own() {
        let lexed = lex("q = `SELECT ${g.req.body.id} ${`x${y}`}`", Family::JavaScript);
        assert_eq!(lexed.error, None);
        let found = lexed.tokens.into_iter().find(|token| token.kind == Kind::Str).expect("a string");
        let holes: Vec<Vec<&str>> = found.holes.iter().map(|hole| names(hole)).collect();
        assert_eq!(holes, [vec!["g", "req", "body", "id"], vec![]]);
        // The value of a template keeps its letters, not its code ; a string in quotes holds no code.
        assert_eq!(strings("`a${b}c`"), ["ac"]);
        assert_eq!(strings("'a${b}c'"), ["a${b}c"]);
        // A decorator is no name of its own.
        assert_eq!(names(&lex("@Injectable() class A {}", Family::JavaScript).tokens), ["Injectable", "class", "A"]);
    }

    #[test]
    fn operators_brackets_and_lines() {
        assert_eq!(
            puncts(&lex("g?.req.body ?? [] ? 1 : 2;", Family::JavaScript).tokens),
            ["?.", ".", "??", "[", "]", "?", ":", ";"]
        );
        assert_eq!(puncts(&lex("let a: { b?: string };", Family::JavaScript).tokens), [":", "{", "?", ":", "}", ";"]);
        // A line ends a statement outside round and square brackets.
        let lines = lex("a = f(\n1,\n2)\nb = [\n3]\nc = 4", Family::JavaScript);
        assert_eq!(lines.tokens.iter().filter(|token| token.kind == Kind::Newline).count(), 2);
        // Depth : a bracket is outside itself.
        let depths: Vec<u32> = lex("f(a[0])", Family::JavaScript).tokens.iter().map(|token| token.depth).collect();
        assert_eq!(depths, [0, 0, 1, 1, 2, 1, 0]);
        let crossed = lex("f(a]", Family::JavaScript).error;
        assert_eq!(crossed.as_deref(), Some("a \"]\" closes the \"(\" of line 1 on line 1"));
        let open = lex("{ a", Family::JavaScript).error;
        assert_eq!(open.as_deref(), Some("a \"{\" opened on line 1 is never closed"));
        // A regular expression, and a division.
        assert_eq!(strings("x = /a[/]b/g.test(y) ? a / b : 0"), ["a[/]b"]);
        assert_eq!(strings("return /x/"), ["x"]);
        // `?.` before a digit is a condition.
        assert!(puncts(&lex("a ?.5 : 1", Family::JavaScript).tokens).contains(&"?"));
        // `$` is a letter of a name.
        assert_eq!(names(&lex("$scope.x", Family::JavaScript).tokens), ["$scope", "x"]);
        // Numbers : `1.5e-3` is one number, `0x1F` too.
        let numbers: Vec<(Kind, String)> =
            lex("1.5e-3 0x1F", Family::JavaScript).tokens.into_iter().map(|token| (token.kind, token.text)).collect();
        assert_eq!(numbers, [(Kind::Num, "1.5e-3".to_owned()), (Kind::Num, "0x1F".to_owned())]);
    }

    #[test]
    fn places_are_lines_and_columns() {
        let code = "a\nbé c\nd";
        let lines = Lines::of(code);
        let c = code.find('c').expect("c");
        assert_eq!(lines.place(code, c), (2, 4));
        assert_eq!(lines.line(0), 1);
        assert_eq!(lines.count(), 3);
        assert_eq!(lines.start_of(3), Some(code.find('d').expect("d")));
    }
}
