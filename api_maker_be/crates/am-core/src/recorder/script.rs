//! The code of a migration script which holds recorded changes : TypeScript run in the sandbox like every other
//! migration script. The recorder owns the region between [`START`] and [`END`] alone, which holds the list of the
//! changes : JSON, with each statement written between backticks ([`template`]), so its SQL reads as SQL and the
//! editor colours it. The list is read as JSON5 once its statements are texts of quotes again ([`parse`]), so a hand
//! edit with a trailing comma or a comment still reads.
//!
//! A script the recorder makes is written whole ([`build`]). A script a person wrote gets the region the first time a
//! change is recorded into it ([`with_region`]) : the list above its `main`, and one call of the list as the first
//! line of `main`, so the changes run before the code which may need them.
//!
//! The scripts recorded before the statements went between backticks hold a statement over several lines as the list
//! of its lines : they still read and run, and are written the new way the next time the panel writes into them.

use std::collections::HashSet;
use std::fmt::Write as _;

use am_value::js::value::to_text;
use bson::{Bson, Document};

use super::{FORMAT_VERSION, normalized, problem_of};

/// The line before the list of the changes.
pub const START: &str = "// <am-recorded-changes>";
/// The line after it.
pub const END: &str = "// </am-recorded-changes>";

/// The spaces of one level of the list.
const INDENT: &str = "    ";

/// The order the keys of a change are written in : the keys a person added come after them, as they were.
const KEY_ORDER: [&str; 14] = [
    "id",
    "operation",
    "summary",
    "instance",
    "database",
    "table",
    "statements",
    "atomic",
    "design",
    "original",
    "index",
    "force",
    "recordedAt",
    "recordedBy",
];

/// What the region of a script holds.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Changes {
    /// The changes, in their order, each statement one text as it runs ([`normalized`]).
    pub changes: Vec<Document>,
    /// The two markers are there.
    pub has_region: bool,
    /// What is wrong with the region : nothing is written into it then.
    pub error: Option<String>,
}

/// The header of a script the recorder makes.
fn header(name: &str) -> String {
    let lines = [
        "/**".to_owned(),
        format!(" * Database changes recorded in the admin panel (format {FORMAT_VERSION}) : \"{name}\"."),
        " *".to_owned(),
        " * When a table, a collection, an index or a database is made, changed or removed in the panel with \"Record in".to_owned(),
        " * migration script\" set to this script, the panel adds the change to the CHANGES list below, with the".to_owned(),
        " * statements which ran. Every server which deploys this project runs the script, each change in its order, and".to_owned(),
        " * the script is safe to run again and again : what a change makes and is there already is left as it is, what".to_owned(),
        " * it made before and is missing (a table removed by hand) is made again, and the rest runs once on a server. A".to_owned(),
        " * change which fails stops the ones after it : they run on the next run.".to_owned(),
        " *".to_owned(),
        " * You can edit the list : it is JSON, with each statement between backticks (in a statement, \\` is a backtick".to_owned(),
        " * and \\\\ a backslash ; the indentation its lines share with the code is not part of it). Write your own code in".to_owned(),
        " * main, before or after the call : the panel only rewrites what is between the two markers.".to_owned(),
        " */".to_owned(),
    ];
    lines.join("\n")
}

/// The code after the region of a script the recorder makes.
const CODE: &str = r"async function main(g: T.IAMGlobal) {
    // The changes run now, in their order : what is there already is left as it is, what is missing is made. One
    // which fails throws : the script is then not marked as executed, and its next run starts again from that change.
    const results = await g.sys.system.applyRecordedChanges({ changes: CHANGES });
    return results.map(result => `${result.status} : ${result.summary}`);
}
module.exports = main;
";

/// The whole code of a new script with these changes (`name` is said in its header).
#[must_use]
pub fn build(name: &str, changes: &[Document]) -> String {
    format!("import * as T from 'types';\n\n{}\n\n{}\n\n{CODE}", header(name), region("T", changes))
}

/// The region alone : the two markers around the typed list.
#[must_use]
pub fn region(types: &str, changes: &[Document]) -> String {
    format!("{START}\nconst CHANGES: {types}.IRecordedChange[] = {};\n{END}", format_changes(changes))
}

/// A change with its keys in their order.
#[must_use]
pub fn ordered(change: &Document) -> Document {
    let mut out = Document::new();
    for key in KEY_ORDER {
        if let Some(value) = change.get(key).filter(|value| !matches!(value, Bson::Null | Bson::Undefined)) {
            out.insert(key, value.clone());
        }
    }
    for (key, value) in change {
        if !out.contains_key(key) && !matches!(value, Bson::Null | Bson::Undefined) {
            out.insert(key.clone(), value.clone());
        }
    }
    out
}

/// The changes as the region writes them : JSON of four spaces, keys in their order, each statement between
/// backticks ([`template`]).
#[must_use]
pub fn format_changes(changes: &[Document]) -> String {
    if changes.is_empty() {
        return "[]".to_owned();
    }
    let written: Vec<String> =
        changes.iter().map(|change| format!("{INDENT}{}", change_text(&ordered(change), INDENT))).collect();
    // The text of a marker inside a statement or a name would end the region there : its `>` is written as an escape,
    // which reads back as `>` between quotes and between backticks alike.
    format!("[\n{}\n]", written.join(",\n")).replace("am-recorded-changes>", "am-recorded-changes\\u003e")
}

/// One change, where `pad` is the indentation of its line.
fn change_text(change: &Document, pad: &str) -> String {
    if change.is_empty() {
        return "{}".to_owned();
    }
    let inner = format!("{pad}{INDENT}");
    let entries: Vec<String> = change
        .iter()
        .map(|(key, value)| {
            let written = match (key.as_str(), value) {
                ("statements", Bson::Array(statements)) if !statements.is_empty() => {
                    statements_text(statements, &inner)
                }
                _ => indented(&am_value::json::to_string_pretty(value, INDENT.len()), &inner),
            };
            format!("{inner}{}: {written}", am_value::json::to_string(&Bson::String(key.clone())))
        })
        .collect();
    format!("{{\n{}\n{pad}}}", entries.join(",\n"))
}

/// The list of the statements of a change, each between backticks from a line of its own.
fn statements_text(statements: &[Bson], pad: &str) -> String {
    let inner = format!("{pad}{INDENT}");
    let items: Vec<String> = statements
        .iter()
        .map(|statement| match statement {
            Bson::String(text) => format!("{inner}{}", template(text, &inner)),
            other => format!("{inner}{}", indented(&am_value::json::to_string_pretty(other, INDENT.len()), &inner)),
        })
        .collect();
    format!("[\n{}\n{pad}]", items.join(",\n"))
}

/// A text of several lines, its lines after the first indented by `pad`.
fn indented(text: &str, pad: &str) -> String {
    text.replace('\n', &format!("\n{pad}"))
}

/// A statement between backticks, as the region writes it : a template literal of JavaScript whose text, once
/// [`unindented`], is the statement.
///
/// Its lines after the first are indented by `pad`, the indentation of the line of its backtick, so the statement
/// reads as a block of the code ; the indentation of its own lines comes after that. When its lines after the first
/// are all indented, or its last line is blank, the closing backtick goes on a line of its own, at `pad` : what that
/// line holds is what [`unindented`] takes away. A statement whose first line is blank starts on the line after the
/// backtick. `\`, `` ` ``, `${` and the characters which are not seen are written as escapes.
#[must_use]
pub fn template(text: &str, pad: &str) -> String {
    let lines: Vec<&str> = text.split('\n').collect();
    let mut out = String::with_capacity(text.len() + 2 + pad.len() * lines.len());
    out.push('`');
    let (Some((first, rest)), true) = (lines.split_first(), lines.len() > 1) else {
        out.push_str(&escaped(text));
        out.push('`');
        return out;
    };
    let line_of = |line: &str| if line.is_empty() { String::new() } else { format!("{pad}{}", escaped(line)) };
    if is_blank(first) {
        for line in &lines {
            out.push('\n');
            out.push_str(&line_of(line));
        }
        out.push('\n');
        out.push_str(pad);
    } else {
        out.push_str(&escaped(first));
        for line in rest {
            out.push('\n');
            out.push_str(&line_of(line));
        }
        let shared = rest.iter().filter(|line| !is_blank(line)).map(|line| leading(line)).min();
        if shared != Some(0) || rest.last().is_some_and(|last| is_blank(last)) {
            out.push('\n');
            out.push_str(pad);
        }
    }
    out.push('`');
    out
}

/// A line of a statement as it is written between backticks.
fn escaped(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut letters = line.chars().peekable();
    while let Some(letter) = letters.next() {
        match letter {
            '\\' => out.push_str("\\\\"),
            '`' => out.push_str("\\`"),
            '$' if letters.peek() == Some(&'{') => out.push_str("\\$"),
            '\t' => out.push('\t'),
            '\r' => out.push_str("\\r"),
            '\u{2028}' | '\u{2029}' => {
                let _ = write!(out, "\\u{:04x}", u32::from(letter));
            }
            control if control.is_control() => {
                let _ = write!(out, "\\u{{{:x}}}", u32::from(control));
            }
            other => out.push(other),
        }
    }
    out
}

/// A statement as it runs, from its text between backticks ([`template`]) : its lines after the first lose the
/// indentation they share. A blank first line (the statement starts on the line after the backtick) is no part of it,
/// nor is a blank last line (the closing backtick on a line of its own), whose indentation counts among what the
/// lines share. A statement of one line is taken as it is written.
#[must_use]
pub fn unindented(written: &str) -> String {
    if !written.contains('\n') {
        return written.to_owned();
    }
    let mut lines: Vec<&str> = written.split('\n').collect();
    let first = lines.remove(0);
    let first = (!is_blank(first)).then_some(first);
    let closing = lines.last().filter(|last| is_blank(last)).map(|last| last.chars().count());
    if closing.is_some() {
        lines.pop();
    }
    let shared = lines.iter().filter(|line| !is_blank(line)).map(|line| leading(line)).chain(closing).min();
    let shared = shared.unwrap_or(0);
    first.into_iter().chain(lines.into_iter().map(|line| strip(line, shared))).collect::<Vec<&str>>().join("\n")
}

/// A line of spaces and tabs only, or empty.
fn is_blank(line: &str) -> bool {
    line.chars().all(|letter| letter == ' ' || letter == '\t')
}

/// How many spaces and tabs a line starts with.
fn leading(line: &str) -> usize {
    line.chars().take_while(|letter| *letter == ' ' || *letter == '\t').count()
}

/// A line without `count` of the spaces and tabs it starts with, or without all of them when it has fewer.
fn strip(line: &str, count: usize) -> &str {
    let mut rest = line;
    for _ in 0..count {
        match rest.strip_prefix([' ', '\t']) {
            Some(after) => rest = after,
            None => break,
        }
    }
    rest
}

/// The changes written in a script. Never fails : a broken region comes back as an error message.
#[must_use]
pub fn parse(code: &str) -> Changes {
    let (Some(start), Some(end)) = (code.find(START), code.find(END)) else {
        return Changes { changes: Vec::new(), has_region: false, error: None };
    };
    if end < start {
        return broken("The marker \"// </am-recorded-changes>\" comes before \"// <am-recorded-changes>\".");
    }
    let from = start + START.len();
    let region = &code[from..end];
    // The list follows the `=` of the declaration : the `[]` of its type is not it.
    let equals = region.find('=').unwrap_or(0);
    let open = region[equals..].find('[').map(|at| at + equals);
    let close = region.rfind(']');
    let (Some(open), Some(close)) = (open, close) else {
        return broken("The region of the recorded changes holds no JSON list (\"[ ... ]\").");
    };
    if close < open {
        return broken("The region of the recorded changes holds no JSON list (\"[ ... ]\").");
    }
    // What comes before the list is blanked, not cut : the lines and the columns a problem is told at are the ones of
    // the script, which the editor shows.
    let before = blanked(&code[..from + open]);
    let list = match without_templates(&format!("{before}{}", &code[from + open..=from + close])) {
        Ok(list) => list,
        Err(problem) => return broken(&format!("A statement of the recorded changes could not be read : {problem}.")),
    };
    let parsed = match am_value::json5::parse(&list) {
        Ok(parsed) => parsed,
        Err(error) => return broken(&format!("The JSON of the recorded changes could not be read : {error}")),
    };
    let Bson::Array(items) = parsed else { return broken("The region must hold a list of changes.") };
    let mut changes = Vec::new();
    let mut problems = Vec::new();
    let mut ids = HashSet::new();
    for (index, raw) in items.iter().enumerate() {
        if let Some(problem) = problem_of(raw) {
            problems.push(format!("change {} : {problem}", index + 1));
            continue;
        }
        let Bson::Document(change) = raw else { continue };
        let id = change.get("id").map(to_text).unwrap_or_default();
        if !ids.insert(id.clone()) {
            problems.push(format!("change {} : the id \"{id}\" is given twice", index + 1));
            continue;
        }
        changes.push(normalized(change));
    }
    Changes {
        changes,
        has_region: true,
        error: (!problems.is_empty()).then(|| format!("Some recorded changes can not run : {}.", problems.join(" ; "))),
    }
}

fn broken(message: &str) -> Changes {
    Changes { changes: Vec::new(), has_region: true, error: Some(message.to_owned()) }
}

/// A text of the same lines and the same width as `text`, of new lines and spaces only.
fn blanked(text: &str) -> String {
    let lines = text.matches('\n').count();
    let last = text.rsplit('\n').next().unwrap_or_default();
    let width: usize = last.chars().map(char::len_utf16).sum();
    format!("{}{}", "\n".repeat(lines), " ".repeat(width))
}

/// The list with each text between backticks written as a text of quotes, the rest as it is : JSON5. What follows a
/// statement keeps its line, and its column as long as the quotes are not wider than the backticks were.
///
/// # Errors
///
/// A text between backticks JavaScript would not read as one text, in words, with its line and its column.
fn without_templates(text: &str) -> Result<String, String> {
    let mut reader = Reader { letters: text.chars().collect(), at: 0, line: 1, column: 1, out: String::new() };
    reader.out.reserve(text.len());
    while let Some(letter) = reader.peek(0) {
        match letter {
            '"' | '\'' => reader.copy_quoted(letter),
            '/' if reader.peek(1) == Some('/') => {
                while reader.peek(0).is_some_and(|letter| letter != '\n') {
                    reader.copy();
                }
            }
            '/' if reader.peek(1) == Some('*') => {
                reader.copy();
                reader.copy();
                while reader.peek(0).is_some() && !(reader.peek(0) == Some('*') && reader.peek(1) == Some('/')) {
                    reader.copy();
                }
                reader.copy();
                reader.copy();
            }
            '`' => reader.template()?,
            _ => reader.copy(),
        }
    }
    Ok(reader.out)
}

/// Reads the list one character after the other, knowing where it is in the script.
struct Reader {
    letters: Vec<char>,
    at: usize,
    /// The line of the next character, from 1.
    line: usize,
    /// Its column, from 1, in units of JavaScript (a character of two units counts two).
    column: usize,
    out: String,
}

impl Reader {
    fn peek(&self, ahead: usize) -> Option<char> {
        self.letters.get(self.at + ahead).copied()
    }

    fn take(&mut self) -> Option<char> {
        let letter = self.peek(0)?;
        self.at += 1;
        if letter == '\n' {
            self.line += 1;
            self.column = 1;
        } else {
            self.column += letter.len_utf16();
        }
        Some(letter)
    }

    fn copy(&mut self) {
        if let Some(letter) = self.take() {
            self.out.push(letter);
        }
    }

    /// A text of quotes, as it is : JSON5 reads it, and says what is wrong with it.
    fn copy_quoted(&mut self, quote: char) {
        self.copy();
        while let Some(letter) = self.peek(0) {
            if letter == '\n' {
                return;
            }
            self.copy();
            if letter == '\\' {
                self.copy();
            } else if letter == quote {
                return;
            }
        }
    }

    /// A text between backticks, written as a text of quotes. Its new lines become new lines after the quotes, so
    /// what follows it keeps its line.
    fn template(&mut self) -> Result<(), String> {
        let (line, column) = (self.line, self.column);
        self.take();
        let mut value = String::new();
        loop {
            let (here_line, here_column) = (self.line, self.column);
            let Some(letter) = self.take() else {
                return Err(format!("the statement which starts at {line}:{column} has no closing backtick"));
            };
            match letter {
                '`' => break,
                '$' if self.peek(0) == Some('{') => {
                    return Err(format!(
                        "\"${{\" at {here_line}:{here_column} would put the value of code into the statement : a \
                         statement is text, write \\${{ for the characters ${{"
                    ));
                }
                '\\' => self.escape(&mut value, here_line, here_column)?,
                // JavaScript reads the line breaks of a text between backticks as new lines, whatever they are.
                '\r' => {
                    if self.peek(0) == Some('\n') {
                        self.take();
                    }
                    value.push('\n');
                }
                other => value.push(other),
            }
        }
        let json = am_value::json::to_string(&Bson::String(value));
        self.out.push_str(&json);
        if self.line > line {
            self.out.push_str(&"\n".repeat(self.line - line));
            self.out.push_str(&" ".repeat(self.column - 1));
        } else {
            let wide = self.column - column;
            let written = json.encode_utf16().count();
            if written < wide {
                self.out.push_str(&" ".repeat(wide - written));
            }
        }
        Ok(())
    }

    /// An escape between backticks, its backslash taken : what JavaScript reads it as, into `value`.
    fn escape(&mut self, value: &mut String, line: usize, column: usize) -> Result<(), String> {
        let refused = |what: &str| Err(format!("{what} at {line}:{column}"));
        let Some(letter) = self.take() else { return refused("a backslash which ends the list") };
        match letter {
            // A backslash at the end of a line joins the lines.
            '\n' | '\u{2028}' | '\u{2029}' => {}
            '\r' => {
                if self.peek(0) == Some('\n') {
                    self.take();
                }
            }
            'n' => value.push('\n'),
            't' => value.push('\t'),
            'r' => value.push('\r'),
            'b' => value.push('\u{8}'),
            'f' => value.push('\u{c}'),
            'v' => value.push('\u{b}'),
            '0' if !self.peek(0).is_some_and(|next| next.is_ascii_digit()) => value.push('\0'),
            '0'..='9' => return refused(&format!("\"\\{letter}\" (between backticks, a digit is written without \\)")),
            'x' => {
                let Some(code) = self.hex(2) else { return refused("\"\\x\" without two hexadecimal digits") };
                value.push(char::from_u32(code).unwrap_or_default());
            }
            'u' => {
                let code = if self.peek(0) == Some('{') {
                    self.take();
                    let mut code = 0_u32;
                    let mut digits = 0;
                    while let Some(digit) = self.peek(0).and_then(|next| next.to_digit(16)) {
                        self.take();
                        code = code.saturating_mul(16).saturating_add(digit);
                        digits += 1;
                    }
                    if digits == 0 || self.take() != Some('}') || code > 0x10_FFFF {
                        return refused("\"\\u{\" which is no character");
                    }
                    code
                } else {
                    let Some(code) = self.hex(4) else { return refused("\"\\u\" without four hexadecimal digits") };
                    // A character of two units is written as two escapes.
                    if (0xD800..0xDC00).contains(&code)
                        && self.peek(0) == Some('\\')
                        && self.peek(1) == Some('u')
                        && let Some(low) = self.hex_at(2, 4).filter(|low| (0xDC00..0xE000).contains(low))
                    {
                        for _ in 0..6 {
                            self.take();
                        }
                        0x10000 + ((code - 0xD800) << 10) + (low - 0xDC00)
                    } else {
                        code
                    }
                };
                let Some(character) = char::from_u32(code) else {
                    return refused("half of a character of two units (\"\\u\" of a surrogate)");
                };
                value.push(character);
            }
            other => value.push(other),
        }
        Ok(())
    }

    /// `count` hexadecimal digits, taken.
    fn hex(&mut self, count: usize) -> Option<u32> {
        let code = self.hex_at(0, count)?;
        for _ in 0..count {
            self.take();
        }
        Some(code)
    }

    /// `count` hexadecimal digits `ahead` of the next character, not taken.
    fn hex_at(&self, ahead: usize, count: usize) -> Option<u32> {
        (0..count).try_fold(0_u32, |code, index| Some(code * 16 + self.peek(ahead + index)?.to_digit(16)?))
    }
}

/// The name a script imports the types of API Maker under (`import * as T from 'types'`).
fn types_alias(code: &str) -> Option<String> {
    for line in code.lines() {
        let line = line.trim();
        let Some(rest) = line.strip_prefix("import * as ") else { continue };
        let Some((alias, from)) = rest.split_once(" from ") else { continue };
        let from = from.trim().trim_end_matches(';').trim();
        if from == "'types'" || from == "\"types\"" {
            return Some(alias.trim().to_owned());
        }
    }
    None
}

/// Where the body of `async function main(g…) {` starts in a script, and the name of its `g`.
fn main_body(code: &str) -> Option<(usize, String)> {
    let mut from = 0;
    while let Some(found) = code[from..].find("function main") {
        let at = from + found;
        from = at + "function main".len();
        // `async function main` or `function main`, as a word.
        let before = code[..at].trim_end();
        if !(before.is_empty()
            || before.ends_with("async")
            || before.ends_with(';')
            || before.ends_with('}')
            || before.ends_with('/'))
        {
            continue;
        }
        let rest = &code[from..];
        let open = rest.find('(')?;
        if !rest[..open].trim().is_empty() {
            continue;
        }
        let close = rest[open..].find(')')? + open;
        let parameter = rest[open + 1..close].split([':', ',']).next().unwrap_or_default().trim().to_owned();
        let body = rest[close..].find('{')? + close;
        let name = if parameter.is_empty() { "g".to_owned() } else { parameter };
        return Some((from + body + 1, name));
    }
    None
}

/// Why changes can not be recorded into the code of a script a person wrote, in their language.
#[must_use]
pub fn refusal(language: Option<&str>, code: &str) -> Option<String> {
    let language = language.map(str::to_ascii_lowercase);
    if language.as_deref().is_some_and(|language| !language.is_empty() && language != "typescript") {
        return Some(
            "Changes are recorded into migration scripts written in TypeScript : this one is written in another language. Choose another script, or a new one."
                .to_owned(),
        );
    }
    if parse(code).has_region {
        return None;
    }
    if main_body(code).is_none() {
        return Some(
            "The code of this script has no \"async function main(g)\" to run the recorded changes from : choose another script, or a new one."
                .to_owned(),
        );
    }
    None
}

/// The code of a script a person wrote with the region added : the list above its `main` (with the import of the
/// types when the script has none), and the call of the list as the first line of `main`. `None` when the code has no
/// `main` to call it from.
#[must_use]
pub fn with_region(code: &str, changes: &[Document]) -> Option<String> {
    let (body, g) = main_body(code)?;
    let (alias, import) = match types_alias(code) {
        Some(alias) => (alias, None),
        None => ("T".to_owned(), Some("import * as T from 'types';\n")),
    };
    let call = format!(
        "\n    // The changes the panel recorded into this script : each runs once on each server (see CHANGES above).\n    await {g}.sys.system.applyRecordedChanges({{ changes: CHANGES }});"
    );
    let mut out = String::with_capacity(code.len() + 512);
    // The list goes before the line of `main`.
    let line_start =
        code[..body].rfind("function main").map_or(0, |at| code[..at].rfind('\n').map_or(0, |line| line + 1));
    if let Some(import) = import {
        out.push_str(import);
        if !code.starts_with('\n') {
            out.push('\n');
        }
    }
    out.push_str(&code[..line_start]);
    if !out.is_empty() && !out.ends_with("\n\n") {
        out.push('\n');
    }
    out.push_str(&region(&alias, changes));
    out.push_str("\n\n");
    out.push_str(&code[line_start..body]);
    out.push_str(&call);
    out.push_str(&code[body..]);
    Some(out)
}

/// The code with the region rewritten for these changes. `None` when the markers are gone.
#[must_use]
pub fn replace_changes(code: &str, changes: &[Document]) -> Option<String> {
    let start = code.find(START)?;
    let end = code.find(END)?;
    if end < start {
        return None;
    }
    let region = &code[start..end];
    // The alias of the types the region was written with stays.
    let alias = region
        .split("const CHANGES:")
        .nth(1)
        .and_then(|rest| rest.split('.').next())
        .map(str::trim)
        .filter(|alias| !alias.is_empty() && alias.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or("T");
    Some(format!("{}{}{}", &code[..start], self::region(alias, changes), &code[end + END.len()..]))
}

#[cfg(test)]
mod tests {
    use bson::doc;
    use proptest::prelude::*;
    use swc_common::sync::Lrc;
    use swc_common::{FileName, SourceMap};
    use swc_ecma_ast::{Decl, Expr, Lit, ModuleItem, Pat, Program, Prop, PropName, PropOrSpread, Stmt};
    use swc_ecma_parser::{Parser, StringInput, Syntax, TsSyntax};

    use super::*;

    fn change(id: &str) -> Document {
        doc! {
            "recordedBy": "admin@admin.com",
            "statements": [["CREATE TABLE `orders` (", "    `id` INT NOT NULL", ")"]],
            "table": "orders",
            "database": "shop",
            "instance": "mysql8",
            "summary": "Create table orders",
            "operation": "CREATE_TABLE",
            "id": id,
            "note": "a key of a person",
        }
    }

    /// A change of a table holding these statements.
    fn holding(id: &str, statements: &[String]) -> Document {
        doc! {
            "id": id, "operation": "RUN_SCRIPT", "instance": "db", "database": "shop",
            "statements": statements.iter().map(|text| Bson::String(text.clone())).collect::<Vec<Bson>>(),
        }
    }

    /// What JavaScript itself reads in the list of a script : the texts of each change's statements, as the code of
    /// the script hands them to `applyRecordedChanges` (read by the parser of the server's compiler, swc).
    fn as_javascript_reads_it(code: &str) -> Vec<Vec<String>> {
        let map: Lrc<SourceMap> = Lrc::default();
        let file = map.new_source_file(Lrc::new(FileName::Custom("script.ts".to_owned())), code.to_owned());
        let mut parser = Parser::new(Syntax::Typescript(TsSyntax::default()), StringInput::from(&*file), None);
        let program = parser.parse_program().expect("the script is TypeScript");
        assert!(parser.take_errors().is_empty(), "the script is TypeScript without an error");
        let Program::Module(module) = program else { panic!("a module") };
        let list = module
            .body
            .iter()
            .find_map(|item| match item {
                ModuleItem::Stmt(Stmt::Decl(Decl::Var(var))) => var.decls.iter().find_map(|declared| {
                    matches!(&declared.name, Pat::Ident(name) if &*name.id.sym == "CHANGES")
                        .then(|| declared.init.clone())
                        .flatten()
                }),
                _ => None,
            })
            .expect("const CHANGES");
        let Expr::Array(list) = *list else { panic!("a list") };
        list.elems
            .iter()
            .flatten()
            .map(|item| {
                let Expr::Object(change) = &*item.expr else { panic!("an object") };
                change
                    .props
                    .iter()
                    .find_map(|prop| match prop {
                        PropOrSpread::Prop(prop) => match &**prop {
                            Prop::KeyValue(pair)
                                if matches!(&pair.key, PropName::Str(key) if key.value.to_string_lossy() == "statements") =>
                            {
                                Some(pair.value.clone())
                            }
                            _ => None,
                        },
                        PropOrSpread::Spread(_) => None,
                    })
                    .map(|statements| {
                        let Expr::Array(statements) = *statements else { panic!("a list of statements") };
                        statements
                            .elems
                            .iter()
                            .flatten()
                            .map(|statement| match &*statement.expr {
                                Expr::Tpl(template) => {
                                    assert!(template.exprs.is_empty(), "no ${{…}} in a statement");
                                    let cooked = template.quasis[0].cooked.as_ref().expect("a text JavaScript reads");
                                    cooked.to_string_lossy().into_owned()
                                }
                                Expr::Lit(Lit::Str(text)) => text.value.to_string_lossy().into_owned(),
                                other => panic!("a statement is a text : {other:?}"),
                            })
                            .collect()
                    })
                    .unwrap_or_default()
            })
            .collect()
    }

    #[test]
    fn a_new_script_reads_back_what_was_written() {
        let script = build("add_orders", &[change("a"), change("b")]);
        assert!(script.starts_with("import * as T from 'types';\n\n/**\n * Database changes recorded in the admin panel (format 1) : \"add_orders\"."));
        assert!(script.ends_with("module.exports = main;\n"));
        assert!(script.contains("const CHANGES: T.IRecordedChange[] = [\n    {\n        \"id\": \"a\",\n        \"operation\": \"CREATE_TABLE\","));
        assert!(script.contains("await g.sys.system.applyRecordedChanges({ changes: CHANGES });"));
        let read = parse(&script);
        assert!(read.has_region && read.error.is_none(), "{:?}", read.error);
        assert_eq!(read.changes.len(), 2);
        // The keys of a person stay, after the ones of the recorder.
        let first = ordered(&read.changes[0]);
        let keys: Vec<&String> = first.keys().collect();
        assert_eq!(keys.first().map(|key| key.as_str()), Some("id"));
        assert_eq!(keys.last().map(|key| key.as_str()), Some("note"));
        assert_eq!(
            super::super::statements_of(&read.changes[0]),
            ["CREATE TABLE `orders` (\n    `id` INT NOT NULL\n)"]
        );
        // The list of lines of before is one text now, and is written between backticks the next time.
        assert_eq!(
            read.changes[0].get_array("statements").ok(),
            Some(&vec![Bson::String("CREATE TABLE `orders` (\n    `id` INT NOT NULL\n)".to_owned())])
        );
        assert!(build("add_orders", &read.changes).contains("        \"statements\": [\n            `CREATE TABLE \\`orders\\` (\n                \\`id\\` INT NOT NULL\n            )`\n        ],"));
    }

    #[test]
    fn the_statements_of_a_change_read_as_sql_between_backticks() {
        let made = doc! {
            "id": "20261023-012834-0a1b2c",
            "operation": "CREATE_TABLE",
            "summary": "Create table uuuu",
            "instance": "mariadb",
            "database": "new_db_from_ui",
            "table": "uuuu",
            "statements": [
                "CREATE TABLE IF NOT EXISTS `uuuu` (\n    `id` BIGINT UNSIGNED NOT NULL AUTO_INCREMENT,\n    `amount` DECIMAL(12, 2) NOT NULL DEFAULT 0,\n    `name` VARCHAR(100) NOT NULL,\n    PRIMARY KEY (`id`)\n) ENGINE = InnoDB DEFAULT CHARSET = utf8mb4",
            ],
            "recordedAt": "2026-10-23T01:28:34.555Z",
            "recordedBy": "admin@admin.com",
        };
        let dropped = doc! {
            "id": "20261023-013107-5bf143", "operation": "DROP_TABLE", "summary": "Remove table uuuu", "instance": "mariadb",
            "database": "new_db_from_ui", "table": "uuuu", "statements": ["DROP TABLE `uuuu`"],
            "recordedAt": "2026-10-23T01:31:07.136Z", "recordedBy": "admin@admin.com",
        };
        let changes = [made, dropped];
        assert_eq!(
            format_changes(&changes),
            [
                "[",
                "    {",
                "        \"id\": \"20261023-012834-0a1b2c\",",
                "        \"operation\": \"CREATE_TABLE\",",
                "        \"summary\": \"Create table uuuu\",",
                "        \"instance\": \"mariadb\",",
                "        \"database\": \"new_db_from_ui\",",
                "        \"table\": \"uuuu\",",
                "        \"statements\": [",
                "            `CREATE TABLE IF NOT EXISTS \\`uuuu\\` (",
                "                \\`id\\` BIGINT UNSIGNED NOT NULL AUTO_INCREMENT,",
                "                \\`amount\\` DECIMAL(12, 2) NOT NULL DEFAULT 0,",
                "                \\`name\\` VARCHAR(100) NOT NULL,",
                "                PRIMARY KEY (\\`id\\`)",
                "            ) ENGINE = InnoDB DEFAULT CHARSET = utf8mb4`",
                "        ],",
                "        \"recordedAt\": \"2026-10-23T01:28:34.555Z\",",
                "        \"recordedBy\": \"admin@admin.com\"",
                "    },",
                "    {",
                "        \"id\": \"20261023-013107-5bf143\",",
                "        \"operation\": \"DROP_TABLE\",",
                "        \"summary\": \"Remove table uuuu\",",
                "        \"instance\": \"mariadb\",",
                "        \"database\": \"new_db_from_ui\",",
                "        \"table\": \"uuuu\",",
                "        \"statements\": [",
                "            `DROP TABLE \\`uuuu\\``",
                "        ],",
                "        \"recordedAt\": \"2026-10-23T01:31:07.136Z\",",
                "        \"recordedBy\": \"admin@admin.com\"",
                "    }",
                "]",
            ]
            .join("\n")
        );
        let script = build("uuuu", &changes);
        assert_eq!(parse(&script).changes, changes.to_vec());
        assert_eq!(
            as_javascript_reads_it(&script).iter().flatten().map(|text| unindented(text)).collect::<Vec<_>>(),
            [super::super::statements_of(&changes[0]), super::super::statements_of(&changes[1])].concat()
        );
        // A change without statements is written as JSON was : the same text, its values where they were.
        let database = doc! {
            "id": "d", "operation": "CREATE_DATABASE", "instance": "pg", "design": { "name": "shop", "options": { "owner": "x" } },
            "statements": [],
        };
        assert_eq!(
            format_changes(std::slice::from_ref(&database)),
            am_value::json::to_string_pretty(&Bson::Array(vec![Bson::Document(ordered(&database))]), 4)
        );
    }

    #[test]
    fn the_indentation_of_a_statement_is_its_own_and_not_the_one_of_the_code() {
        let pad = "            ";
        // Lines after the first indented, the first not : the closing backtick on a line of its own says how much
        // indentation is the code's.
        let indented = "ALTER TABLE `a`\n    ADD COLUMN `b` INT,\n    ADD COLUMN `c` INT";
        assert_eq!(
            template(indented, pad),
            format!("`ALTER TABLE \\`a\\`\n{pad}    ADD COLUMN \\`b\\` INT,\n{pad}    ADD COLUMN \\`c\\` INT\n{pad}`")
        );
        // A statement which starts with a blank line starts on the line after the backtick.
        assert_eq!(template("\n  SELECT 1", pad), format!("`\n\n{pad}  SELECT 1\n{pad}`"));
        assert_eq!(template("SELECT 1\n", pad), format!("`SELECT 1\n\n{pad}`"));
        for text in [indented, "\n  SELECT 1", "SELECT 1\n", "A\n\n\tB\n  \nC", "", "  lone", "\n", "\n\n"] {
            assert_eq!(unindented(&template_value(&template(text, pad))), text, "{text:?}");
        }
        // As a person writes them by hand.
        assert_eq!(
            unindented("UPDATE orders\n                SET status = 'NEW'\n                WHERE id = 1"),
            "UPDATE orders\nSET status = 'NEW'\nWHERE id = 1"
        );
        assert_eq!(
            unindented("\n            UPDATE orders SET status = 'NEW'\n            "),
            "UPDATE orders SET status = 'NEW'"
        );
        assert_eq!(unindented("\n    SELECT 1\n      FROM a\n  "), "  SELECT 1\n    FROM a");
        assert_eq!(unindented("SELECT 1"), "SELECT 1");
    }

    /// The text JavaScript reads between the backticks of a template the recorder writes (its escapes only : the
    /// recorder writes no line continuation).
    fn template_value(template: &str) -> String {
        let read = without_templates(template).expect("a text between backticks");
        am_value::json5::parse(read.trim_end()).ok().map(|value| to_text(&value)).expect("a text")
    }

    #[test]
    fn what_javascript_would_not_read_as_text_is_said_with_its_place() {
        let script = |statement: &str| {
            format!(
                "import * as T from 'types';\n\n{START}\nconst CHANGES: T.IRecordedChange[] = [\n    {{\n        \"id\": \"a\", \"operation\": \"RUN_SCRIPT\", \"instance\": \"db\", \"database\": \"shop\",\n        \"statements\": [\n            {statement}\n        ]\n    }}\n];\n{END}\n"
            )
        };
        let error = |statement: &str| parse(&script(statement)).error.unwrap_or_default();
        assert_eq!(
            error("`UPDATE a SET b = '${x}'`"),
            "A statement of the recorded changes could not be read : \"${\" at 8:32 would put the value of code into the statement : a statement is text, write \\${ for the characters ${."
        );
        assert_eq!(
            error("`UPDATE a SET b = 1"),
            "A statement of the recorded changes could not be read : the statement which starts at 8:13 has no closing backtick."
        );
        assert!(
            error("`a \\1`").contains("\"\\1\" (between backticks, a digit is written without \\) at 8:16"),
            "{}",
            error("`a \\1`")
        );
        assert!(error("`\\x4`").contains("\"\\x\" without two hexadecimal digits at 8:14"));
        assert!(error("`\\u{110000}`").contains("\"\\u{\" which is no character"));
        assert!(error("`\\uD83D`").contains("half of a character"));
        // A problem after a statement of several lines is said at its line in the script.
        let after = parse(&script("`SELECT 1\n            FROM a` 5")).error.unwrap_or_default();
        assert!(after.ends_with("at 9:21"), "{after}");
        let after = parse(&script("`SELECT 1` 5")).error.unwrap_or_default();
        assert!(after.ends_with("at 8:24"), "{after}");
        // Backticks inside quotes and comments are no statement.
        let fine = parse(&script(
            "\"a ` b\", // c `\n            /* ` */ `SELECT \\`x\\` \\${y} \\\\ \\u{1F600} \\uD83D\\uDE00 \\x41 \\0 \\\n z`",
        ));
        assert_eq!(fine.error, None);
        assert_eq!(super::super::statements_of(&fine.changes[0]), ["a ` b", "SELECT `x` ${y} \\ 😀 😀 A \0  z"]);
    }

    #[test]
    fn what_a_statement_holds_is_written_so_javascript_reads_it_back_as_it_was() {
        let pad = "            ";
        let texts = [
            "SELECT '\\' AS a, `b`, \"c\", '${d}', '$', '{e}', '$${f}'",
            "INSERT INTO a VALUES ('tab\there', 'cr\rhere', 'nul\0', 'bell\u{7}', 'del\u{7f}', 'ls\u{2028}ps\u{2029}', 'é😀')",
            "-- the end of the region : // </am-recorded-changes>\nSELECT 1",
        ];
        let changes = [holding("a", &texts.map(str::to_owned))];
        let script = build("x", &changes);
        assert_eq!(script.matches(END).count(), 1, "{script}");
        assert_eq!(parse(&script).changes, changes.to_vec());
        let given: Vec<String> = as_javascript_reads_it(&script).concat().iter().map(|text| unindented(text)).collect();
        assert_eq!(given, texts.map(str::to_owned).to_vec());
        assert_eq!(template("'$${f}' `x`", pad), "`'$\\${f}' \\`x\\``");
    }

    /// A line of a statement : what SQL holds, and what JavaScript reads in its own way between backticks.
    fn line() -> impl Strategy<Value = String> {
        let indentation = prop_oneof![Just(""), Just("  "), Just("    "), Just("\t"), Just(" \t ")];
        let text = proptest::collection::vec(
            prop_oneof![
                3 => "[a-zA-Z0-9 ,;()=*]{1,8}",
                1 => prop_oneof![
                    Just("`"), Just("\\"), Just("${"), Just("$"), Just("{"), Just("}"), Just("'"), Just("\""), Just("\t"),
                    Just("\r"), Just("\u{0}"), Just("\u{1b}"), Just("\u{7f}"), Just("\u{85}"), Just("\u{2028}"),
                    Just("é"), Just("😀"), Just("\\`"), Just("\\\\"), Just("*/"), Just("//"), Just("am-recorded-changes>"),
                ].prop_map(str::to_owned),
            ],
            0..6,
        )
        .prop_map(|parts| parts.concat());
        (indentation, text).prop_map(|(indentation, text)| format!("{indentation}{text}"))
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 400, ..ProptestConfig::default() })]

        /// Whatever a statement holds, the script holds it so that the server reads it back as it was, and so that
        /// JavaScript hands it over as a text which, unindented, is the statement.
        #[test]
        fn a_statement_reads_back_as_it_was_whatever_it_holds(
            statements in proptest::collection::vec(proptest::collection::vec(line(), 1..6).prop_map(|lines| lines.join("\n")), 1..4)
                .prop_filter("a change says at least one statement", |statements| statements.iter().any(|text| !text.trim().is_empty())),
        ) {
            let changes = [holding("p", &statements)];
            let script = build("p", &changes);
            let read = parse(&script);
            prop_assert_eq!(read.error, None);
            prop_assert_eq!(read.changes, changes.to_vec());
            let given = as_javascript_reads_it(&script).concat();
            prop_assert_eq!(given.iter().map(|text| unindented(text)).collect::<Vec<_>>(), statements);
        }
    }

    #[test]
    fn a_broken_region_is_told_and_never_rewritten() {
        let none = parse("no markers");
        assert!(!none.has_region && none.error.is_none());
        assert_eq!(replace_changes("no markers", &[]), None);
        let broken = format!("{START}\nconst CHANGES: T.X[] = [{{ id: 'a', }}, 5];\n{END}");
        let read = parse(&broken);
        assert_eq!(
            read.error.as_deref(),
            Some(
                "Some recorded changes can not run : change 1 : \"operation\" must be one of CREATE_TABLE, ALTER_TABLE, DROP_TABLE, RUN_SCRIPT, CREATE_DATABASE, ALTER_DATABASE, DROP_DATABASE, CREATE_INDEX, DROP_INDEX, not \"undefined\" ; change 2 : not an object."
            )
        );
        let twice = format!(
            "{START}\nconst CHANGES = [{}, {}];\n{END}",
            am_value::json::to_string(&Bson::Document(change("a"))),
            am_value::json::to_string(&Bson::Document(change("a")))
        );
        assert_eq!(parse(&twice).changes.len(), 1);
        assert!(parse(&twice).error.unwrap_or_default().contains("the id \"a\" is given twice"));
        let not_json = format!("{START}\nconst CHANGES = [ {{ ; ];\n{END}");
        assert!(
            parse(&not_json)
                .error
                .unwrap_or_default()
                .starts_with("The JSON of the recorded changes could not be read : ")
        );
        // Where the JSON is broken is said as the editor numbers the lines of the script.
        let late = format!(
            "import * as T from 'types';\n\n// one\n// two\n{START}\nconst CHANGES = [\n  {{ \"id\": \"a\" ; }}\n];\n{END}"
        );
        assert!(
            parse(&late).error.unwrap_or_default().ends_with("invalid character ';' at 7:15"),
            "{:?}",
            parse(&late).error
        );
        // A hand edit with a comment and a trailing comma still reads.
        let edited = format!(
            "{START}\nconst CHANGES = [\n  // the orders\n  {},\n];\n{END}",
            am_value::json::to_string(&Bson::Document(change("a")))
        );
        assert_eq!(parse(&edited).changes.len(), 1);
        let replaced = replace_changes(&format!("before\n{START}\nold\n{END}\nafter"), &[]).unwrap_or_default();
        assert_eq!(replaced, format!("before\n{START}\nconst CHANGES: T.IRecordedChange[] = [];\n{END}\nafter"));
    }

    #[test]
    fn a_script_a_person_wrote_gets_the_list_above_its_main_and_the_call_inside_it() {
        let code = "import * as T from 'types';\nimport * as db from 'db-interfaces';\n\nasync function main(g: T.IAMGlobal) {\n    // Place your code here.\n    return { hello: 'world' };\n};\nmodule.exports = main;";
        assert_eq!(refusal(None, code), None);
        let made = with_region(code, &[change("a")]).expect("a main");
        assert!(made.starts_with("import * as T from 'types';\nimport * as db from 'db-interfaces';\n\n// <am-recorded-changes>\nconst CHANGES: T.IRecordedChange[] = ["), "{made}");
        assert!(made.contains("];\n// </am-recorded-changes>\n\nasync function main(g: T.IAMGlobal) {\n    // The changes the panel recorded into this script : each runs once on each server (see CHANGES above).\n    await g.sys.system.applyRecordedChanges({ changes: CHANGES });\n    // Place your code here."), "{made}");
        assert_eq!(parse(&made).changes.len(), 1);
        // Recorded again : only the region changes.
        let again = replace_changes(&made, &[change("a"), change("b")]).expect("markers");
        assert_eq!(parse(&again).changes.len(), 2);
        assert_eq!(again.matches("applyRecordedChanges").count(), 1);
    }

    #[test]
    fn the_types_and_the_g_of_the_script_are_the_ones_it_names() {
        let code = "import * as Types from \"types\";\n\nexport async function main(api: Types.IAMGlobal) {\n  return 1;\n}\nmodule.exports = main;";
        let made = with_region(code, &[]).expect("a main");
        assert!(made.contains("const CHANGES: Types.IRecordedChange[] = [];"), "{made}");
        assert!(made.contains("await api.sys.system.applyRecordedChanges({ changes: CHANGES });"), "{made}");
        // Rewritten with the same types.
        let again = replace_changes(&made, &[change("z")]).expect("markers");
        assert!(again.contains("const CHANGES: Types.IRecordedChange[] = ["), "{again}");
        // Without an import of the types, one is added.
        let bare = "async function main(g) {\n  return 1;\n}\nmodule.exports = main;";
        let made = with_region(bare, &[]).expect("a main");
        assert!(made.starts_with("import * as T from 'types';\n\n// <am-recorded-changes>"), "{made}");
    }

    #[test]
    fn a_script_without_main_or_in_another_language_takes_no_change() {
        let arrow = "module.exports = async (g) => { return 1; };";
        assert!(refusal(None, arrow).unwrap_or_default().contains("has no \"async function main(g)\""));
        assert_eq!(with_region(arrow, &[]), None);
        assert!(refusal(Some("python"), "def main(g): pass").unwrap_or_default().contains("written in TypeScript"));
        assert_eq!(refusal(Some("TypeScript"), &build("x", &[])), None);
        // A function whose name only starts with main is not main.
        assert_eq!(with_region("async function mainly(g) { }", &[]), None);
    }
}
