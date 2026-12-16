//! A script of SQL split into its statements, the way the client of each database splits it :
//!
//! - MySQL and MariaDB (`mysql`) : at `;`, or at the delimiter a line `DELIMITER $$` sets, for the bodies of
//!   procedures and triggers. `#` starts a comment, `--` does when a space follows it, and a `\` escapes in texts.
//! - PostgreSQL (`psql`) : at `;`. A text between `$$` (or `$tag$`) is one text : the body of a function.
//!
//! A `;` in a text, a quoted name or a comment ends nothing. A statement which is only comments is no statement.
//! Each statement says the line it starts on, so what the database says of it is shown at its place.

use crate::Kind;

/// A statement of a script.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Statement {
    /// The text sent to the database : without the `;` or the line which ended it, and without the comments and the
    /// spaces before it.
    pub text: String,
    /// The line of the script it starts on, from 1.
    pub line: usize,
}

/// The statements of a script of SQL, in order.
#[must_use]
pub fn split(kind: Kind, script: &str) -> Vec<Statement> {
    let mut splitter = Splitter { kind, script, bytes: script.as_bytes(), found: Vec::new() };
    splitter.statements();
    splitter.found
}

struct Splitter<'a> {
    kind: Kind,
    script: &'a str,
    bytes: &'a [u8],
    found: Vec<Statement>,
}

impl Splitter<'_> {
    /// The end of the line which holds `at` : the place of its `\n`, or the end of the script.
    fn end_of_line(&self, at: usize) -> usize {
        self.bytes[at..].iter().position(|byte| *byte == b'\n').map_or(self.bytes.len(), |offset| at + offset)
    }

    /// Whether `at` is the first byte of a line.
    fn starts_a_line(&self, at: usize) -> bool {
        at == 0 || self.bytes[at - 1] == b'\n'
    }

    /// Whether a byte can be a part of a name.
    fn is_name(byte: u8) -> bool {
        byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'$' || byte >= 0x80
    }

    /// Where the comment, the text or the quoted name which starts at `at` ends, `None` when none starts there. One
    /// which is not closed ends with the script.
    fn skip_quoted(&self, at: usize) -> Option<usize> {
        let bytes = self.bytes;
        let length = bytes.len();
        let next = bytes.get(at + 1).copied();
        let mysql = self.kind.is_mysql();
        match bytes[at] {
            b'-' if next == Some(b'-') => {
                // MySQL takes `--` as a comment only when a space or the end of the line follows it.
                let after = bytes.get(at + 2).copied();
                if mysql && after.is_some_and(|after| !after.is_ascii_whitespace() && !after.is_ascii_control()) {
                    return None;
                }
                Some(self.end_of_line(at))
            }
            b'#' if mysql => Some(self.end_of_line(at)),
            b'/' if next == Some(b'*') => {
                let nested = matches!(self.kind, Kind::PostgreSql);
                let mut depth = 1;
                let mut place = at + 2;
                while place < length {
                    if bytes[place] == b'*' && bytes.get(place + 1) == Some(&b'/') {
                        depth -= 1;
                        place += 2;
                        if depth == 0 {
                            return Some(place);
                        }
                    } else if nested && bytes[place] == b'/' && bytes.get(place + 1) == Some(&b'*') {
                        depth += 1;
                        place += 2;
                    } else {
                        place += 1;
                    }
                }
                Some(length)
            }
            b'\'' => {
                let before = |back: usize| at.checked_sub(back).map(|place| bytes[place]);
                let prefix_alone = |back: usize| before(back).is_none_or(|byte| !Self::is_name(byte));
                let escapes = mysql
                    || (self.kind == Kind::PostgreSql
                        && before(1).is_some_and(|byte| byte == b'e' || byte == b'E')
                        && prefix_alone(2));
                Some(Self::closing(bytes, at, b'\'', escapes))
            }
            b'"' => Some(Self::closing(bytes, at, b'"', mysql)),
            b'`' if mysql => Some(Self::closing(bytes, at, b'`', false)),
            b'$' if self.kind == Kind::PostgreSql => {
                if at > 0 && Self::is_name(bytes[at - 1]) {
                    return None;
                }
                // `$tag$` : a tag is a name which does not start with a digit, or nothing.
                let tag_length = bytes[at + 1..]
                    .iter()
                    .position(|byte| !(byte.is_ascii_alphanumeric() || *byte == b'_' || *byte >= 0x80))?;
                if bytes.get(at + 1 + tag_length) != Some(&b'$') || bytes.get(at + 1).is_some_and(u8::is_ascii_digit) {
                    return None;
                }
                let tag = &bytes[at..at + tag_length + 2];
                let body = at + tag.len();
                let end = bytes[body..].windows(tag.len()).position(|window| window == tag);
                Some(end.map_or(length, |offset| body + offset + tag.len()))
            }
            _ => None,
        }
    }

    /// The end of a text or a name between `quote`s which opens at `at` : a doubled quote is one of it, and so is an
    /// escaped one where `\` escapes.
    fn closing(bytes: &[u8], at: usize, quote: u8, escapes: bool) -> usize {
        let mut place = at + 1;
        while place < bytes.len() {
            let byte = bytes[place];
            if escapes && byte == b'\\' {
                place += 2;
            } else if byte == quote {
                if bytes.get(place + 1) == Some(&quote) {
                    place += 2;
                } else {
                    return place + 1;
                }
            } else {
                place += 1;
            }
        }
        bytes.len()
    }

    /// Whether a comment at `at` is a part of the statement : the executable comments (`/*! ... */`) and the hints
    /// (`/*+ ... */`) of MySQL.
    fn is_statement_comment(&self, at: usize) -> bool {
        self.kind.is_mysql()
            && self.bytes[at..].starts_with(b"/*")
            && matches!(self.bytes.get(at + 2), Some(b'!' | b'+'))
    }

    /// Where the statement which starts at `start` really starts : after the spaces and the comments before it.
    fn first_of(&self, start: usize, end: usize) -> usize {
        let mut first = start;
        while first < end {
            if self.bytes[first].is_ascii_whitespace() {
                first += 1;
            } else if !self.is_statement_comment(first)
                && let Some(after) = self.skip_quoted(first).filter(|_| matches!(self.bytes[first], b'-' | b'#' | b'/'))
            {
                first = after.min(end);
            } else {
                break;
            }
        }
        first
    }

    /// Keeps the statement between `start` and `end`, without the spaces and comments before it and the spaces after
    /// it. Nothing is kept when nothing is left.
    fn keep(&mut self, start: usize, end: usize) {
        let first = self.first_of(start, end);
        let text = self.script[first..end].trim_end();
        if text.is_empty() {
            return;
        }
        let line = self.script[..first].matches('\n').count() + 1;
        self.found.push(Statement { text: text.to_owned(), line });
    }

    /// The statements of MySQL, MariaDB and PostgreSQL.
    fn statements(&mut self) {
        let length = self.bytes.len();
        let mut delimiter: Vec<u8> = b";".to_vec();
        let mut start = 0;
        let mut at = 0;
        while at < length {
            if self.starts_a_line(at) {
                let end = self.end_of_line(at);
                let line = self.script[at..end].trim();
                // A line `DELIMITER` between two statements : the start of a line of a statement is a part of it.
                if self.kind.is_mysql()
                    && let Some(set) = delimiter_of(line)
                    && self.first_of(start, at) == at
                {
                    self.keep(start, at);
                    delimiter = set.as_bytes().to_vec();
                    at = end;
                    start = end;
                    continue;
                }
            }
            if let Some(after) = self.skip_quoted(at) {
                at = after;
                continue;
            }
            if self.bytes[at..].starts_with(&delimiter) {
                self.keep(start, at);
                at += delimiter.len();
                start = at;
                continue;
            }
            at += 1;
        }
        self.keep(start, length);
    }
}

/// The delimiter a line `DELIMITER $$` sets, `None` for any other line.
fn delimiter_of(line: &str) -> Option<&str> {
    let (word, rest) = line.split_once(char::is_whitespace)?;
    let set = rest.trim();
    (word.eq_ignore_ascii_case("delimiter") && !set.is_empty() && !set.contains(char::is_whitespace)).then_some(set)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(kind: Kind, script: &str) -> Vec<(usize, String)> {
        split(kind, script).into_iter().map(|statement| (statement.line, statement.text)).collect()
    }

    fn of(pairs: &[(usize, &str)]) -> Vec<(usize, String)> {
        pairs.iter().map(|(line, text)| (*line, (*text).to_owned())).collect()
    }

    #[test]
    fn statements_end_at_semicolons_outside_of_texts_names_and_comments() {
        let script = "-- The shop\nCREATE TABLE a (x int); CREATE TABLE b (y text DEFAULT ';');\n\n/* ; */ INSERT INTO \"we;ird\" VALUES ('it''s;');\n  ;  \n-- only a comment;\n";
        assert_eq!(
            texts(Kind::PostgreSql, script),
            of(&[
                (2, "CREATE TABLE a (x int)"),
                (2, "CREATE TABLE b (y text DEFAULT ';')"),
                (4, "INSERT INTO \"we;ird\" VALUES ('it''s;')"),
            ])
        );
        assert_eq!(texts(Kind::PostgreSql, "SELECT 1"), of(&[(1, "SELECT 1")]));
        assert_eq!(texts(Kind::PostgreSql, ""), of(&[]));
        assert_eq!(texts(Kind::PostgreSql, " \n -- nothing\n /* at all */ ;;"), of(&[]));
    }

    #[test]
    fn postgresql_keeps_a_body_between_dollars_and_nested_comments_whole() {
        let script = "CREATE FUNCTION f() RETURNS int AS $$ SELECT 1; $$ LANGUAGE sql;\nCREATE FUNCTION g() RETURNS int AS $body$ BEGIN RETURN 2; END; $body$ LANGUAGE plpgsql;\n/* a /* nested; */ comment; */ SELECT $1, a$b; SELECT E'it\\'s;';\nSELECT 'a\\'; SELECT 2";
        assert_eq!(
            texts(Kind::PostgreSql, script),
            of(&[
                (1, "CREATE FUNCTION f() RETURNS int AS $$ SELECT 1; $$ LANGUAGE sql"),
                (2, "CREATE FUNCTION g() RETURNS int AS $body$ BEGIN RETURN 2; END; $body$ LANGUAGE plpgsql"),
                (3, "SELECT $1, a$b"),
                (3, "SELECT E'it\\'s;'"),
                (4, "SELECT 'a\\'"),
                (4, "SELECT 2"),
            ])
        );
        // A body which is not closed runs to the end.
        assert_eq!(texts(Kind::PostgreSql, "SELECT $x$ a; b"), of(&[(1, "SELECT $x$ a; b")]));
    }

    #[test]
    fn mysql_reads_its_comments_escapes_and_delimiters() {
        let script = "# a comment; still\nCREATE TABLE `a;b` (x int COMMENT 'it\\'s; ok', y text DEFAULT \"q;\\\"\");\nSELECT 1--1;\nSELECT 2 -- comment;\n;\nDELIMITER $$\nCREATE PROCEDURE p() BEGIN SELECT 1; SELECT 2; END$$\ndelimiter ;\n/*!40101 SET NAMES utf8mb4 */;\nSELECT /*+ NO_INDEX(t) */ 3;";
        assert_eq!(
            texts(Kind::MySql, script),
            of(&[
                (2, "CREATE TABLE `a;b` (x int COMMENT 'it\\'s; ok', y text DEFAULT \"q;\\\"\")"),
                (3, "SELECT 1--1"),
                (4, "SELECT 2 -- comment;"),
                (7, "CREATE PROCEDURE p() BEGIN SELECT 1; SELECT 2; END"),
                (9, "/*!40101 SET NAMES utf8mb4 */"),
                (10, "SELECT /*+ NO_INDEX(t) */ 3"),
            ])
        );
        // A column named `delimiter` at the start of a line is a column.
        let named = "CREATE TABLE t (\ndelimiter VARCHAR(5),\nx INT);\nSELECT 1;";
        assert_eq!(
            texts(Kind::MySql, named),
            of(&[(1, "CREATE TABLE t (\ndelimiter VARCHAR(5),\nx INT)"), (4, "SELECT 1")])
        );
        assert_eq!(delimiter_of("DELIMITER //"), Some("//"));
        assert_eq!(delimiter_of("delimiter"), None);
        assert_eq!(delimiter_of("DELIMITER a b"), None);
        assert_eq!(delimiter_of("DELIMITERS ;;"), None);
    }

    #[test]
    fn what_is_not_closed_runs_to_the_end() {
        assert_eq!(texts(Kind::PostgreSql, "SELECT 'a; b"), of(&[(1, "SELECT 'a; b")]));
        assert_eq!(texts(Kind::MySql, "SELECT 1 /* a; b"), of(&[(1, "SELECT 1 /* a; b")]));
        assert_eq!(texts(Kind::MariaDb, "SELECT \"a\\"), of(&[(1, "SELECT \"a\\")]));
    }

    #[test]
    fn letters_of_every_language_are_kept_as_they_are() {
        assert_eq!(
            texts(Kind::PostgreSql, "INSERT INTO t VALUES ('héllo; 世界'); SELECT 'ок'"),
            of(&[(1, "INSERT INTO t VALUES ('héllo; 世界')"), (1, "SELECT 'ок'")])
        );
        assert_eq!(texts(Kind::PostgreSql, "SELECT é$1$ ; SELECT 2"), of(&[(1, "SELECT é$1$"), (1, "SELECT 2")]));
    }

    proptest::proptest! {
        /// Statements whose texts and names hold anything at all are split back into the statements they were.
        #[test]
        fn statements_written_one_after_the_other_are_split_back(
            parts in proptest::collection::vec(("[a-z]{1,8}", "[^\u{0}]{0,12}", "[a-z;]{0,6}"), 1..6)
        ) {
            for kind in [Kind::MySql, Kind::PostgreSql] {
                let statements: Vec<String> = parts
                    .iter()
                    .map(|(word, text, name)| {
                        let quoted_text = crate::names::text(kind, text);
                        let quoted_name = crate::names::quote(kind, &format!("n{name}"));
                        format!("SELECT {word}, {quoted_text} AS {quoted_name}")
                    })
                    .collect();
                let script = statements.iter().map(|statement| format!("{statement};\n")).collect::<String>();
                let read: Vec<String> = split(kind, &script).into_iter().map(|statement| statement.text).collect();
                proptest::prop_assert_eq!(&read, &statements, "{:?}", kind);
            }
        }
    }
}
