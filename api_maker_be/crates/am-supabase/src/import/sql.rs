//! The statements of a file of SQL : split where PostgreSQL ends them (`;` outside strings, quoted names, comments and
//! dollar-quoted bodies), each with the line it starts on, and read into words for [`super::classify`].

/// One statement of a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Statement {
    /// The text, as written (without the `;` and the comments before it).
    pub text: String,
    /// The line it starts on, from 1.
    pub line: usize,
}

/// The statements of a text of SQL.
#[must_use]
pub fn split(sql: &str) -> Vec<Statement> {
    let chars: Vec<char> = sql.chars().collect();
    let mut statements = Vec::new();
    let mut current = String::new();
    let mut start_line = 1;
    let mut line = 1;
    let mut at = 0;
    // Whether the statement holds something other than blanks and comments.
    let mut has_text = false;
    while at < chars.len() {
        let letter = chars[at];
        // A comment to the end of the line, or one between /* and */ (they nest in PostgreSQL).
        if letter == '-' && chars.get(at + 1) == Some(&'-') {
            while at < chars.len() && chars[at] != '\n' {
                if has_text {
                    current.push(chars[at]);
                }
                at += 1;
            }
            continue;
        }
        if letter == '/' && chars.get(at + 1) == Some(&'*') {
            let mut depth = 0;
            while at < chars.len() {
                if chars[at] == '/' && chars.get(at + 1) == Some(&'*') {
                    depth += 1;
                    if has_text {
                        current.push_str("/*");
                    }
                    at += 2;
                    continue;
                }
                if chars[at] == '*' && chars.get(at + 1) == Some(&'/') {
                    depth -= 1;
                    if has_text {
                        current.push_str("*/");
                    }
                    at += 2;
                    if depth == 0 {
                        break;
                    }
                    continue;
                }
                if chars[at] == '\n' {
                    line += 1;
                }
                if has_text {
                    current.push(chars[at]);
                }
                at += 1;
            }
            continue;
        }
        if !has_text && !letter.is_whitespace() && letter != ';' {
            has_text = true;
            start_line = line;
        }
        match letter {
            '\'' | '"' => {
                // A string ('it''s', E'\'') or a quoted name ("a""b") : to its closing quote.
                let escapes = letter == '\''
                    && at > 0
                    && matches!(chars[at - 1], 'e' | 'E')
                    && (at < 2 || !chars[at - 2].is_alphanumeric());
                current.push(letter);
                at += 1;
                while at < chars.len() {
                    let inner = chars[at];
                    current.push(inner);
                    at += 1;
                    if inner == '\n' {
                        line += 1;
                    }
                    if escapes && inner == '\\' && at < chars.len() {
                        current.push(chars[at]);
                        at += 1;
                        continue;
                    }
                    if inner == letter {
                        if chars.get(at) == Some(&letter) {
                            current.push(letter);
                            at += 1;
                            continue;
                        }
                        break;
                    }
                }
                continue;
            }
            '$' => {
                // A dollar-quoted body : $$ … $$ or $tag$ … $tag$ (not a parameter like $1).
                if let Some(tag) = dollar_tag(&chars, at) {
                    let tag_chars: Vec<char> = tag.chars().collect();
                    current.push_str(&tag);
                    at += tag_chars.len();
                    while at < chars.len() {
                        if chars[at] == '$' && chars[at..].starts_with(&tag_chars) {
                            current.push_str(&tag);
                            at += tag_chars.len();
                            break;
                        }
                        if chars[at] == '\n' {
                            line += 1;
                        }
                        current.push(chars[at]);
                        at += 1;
                    }
                    continue;
                }
            }
            ';' => {
                let text = current.trim().to_owned();
                if !text.is_empty() {
                    statements.push(Statement { text, line: start_line });
                }
                current.clear();
                has_text = false;
                at += 1;
                continue;
            }
            '\n' => line += 1,
            _ => {}
        }
        if has_text {
            current.push(letter);
        }
        at += 1;
    }
    let text = current.trim().to_owned();
    if !text.is_empty() {
        statements.push(Statement { text, line: start_line });
    }
    statements
}

/// The tag of a dollar quote starting at `at` (`$$`, `$body$`), when it is one.
fn dollar_tag(chars: &[char], at: usize) -> Option<String> {
    // `$1` is a parameter ; a dollar after a letter is part of a name (`a$b`).
    if at > 0 && (chars[at - 1].is_alphanumeric() || chars[at - 1] == '_') {
        return None;
    }
    let mut end = at + 1;
    while end < chars.len() && (chars[end].is_alphanumeric() || chars[end] == '_') {
        if end == at + 1 && chars[end].is_ascii_digit() {
            return None;
        }
        end += 1;
    }
    (chars.get(end) == Some(&'$')).then(|| chars[at..=end].iter().collect())
}

/// The words of a statement : names, keywords and quoted names as written (keywords in small letters), strings as
/// `'…'`, the other signs one by one. Dollar-quoted bodies are one word.
#[must_use]
pub fn words(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut words = Vec::new();
    let mut at = 0;
    while at < chars.len() {
        let letter = chars[at];
        if letter.is_whitespace() {
            at += 1;
            continue;
        }
        if letter == '-' && chars.get(at + 1) == Some(&'-') {
            while at < chars.len() && chars[at] != '\n' {
                at += 1;
            }
            continue;
        }
        if letter.is_alphanumeric() || letter == '_' {
            let start = at;
            while at < chars.len() && (chars[at].is_alphanumeric() || chars[at] == '_' || chars[at] == '$') {
                at += 1;
            }
            words.push(chars[start..at].iter().collect::<String>().to_lowercase());
            continue;
        }
        if letter == '"' || letter == '\'' {
            let start = at;
            at += 1;
            while at < chars.len() {
                if chars[at] == letter {
                    if chars.get(at + 1) == Some(&letter) {
                        at += 2;
                        continue;
                    }
                    break;
                }
                at += 1;
            }
            at = (at + 1).min(chars.len());
            words.push(chars[start..at].iter().collect());
            continue;
        }
        if letter == '$'
            && let Some(tag) = dollar_tag(&chars, at)
        {
            let tag_chars: Vec<char> = tag.chars().collect();
            let start = at;
            at += tag_chars.len();
            while at < chars.len() && !chars[at..].starts_with(&tag_chars) {
                at += 1;
            }
            at = (at + tag_chars.len()).min(chars.len());
            words.push(chars[start..at].iter().collect());
            continue;
        }
        // `->>`, `::`, `<>`, `>=`… as one word.
        let two: String = chars[at..(at + 2).min(chars.len())].iter().collect();
        let three: String = chars[at..(at + 3).min(chars.len())].iter().collect();
        if three == "->>" || three == "#>>" {
            words.push(three);
            at += 3;
        } else if ["::", "<>", "!=", ">=", "<=", "->", "||", "#>"].contains(&two.as_str()) {
            words.push(two);
            at += 2;
        } else {
            words.push(letter.to_string());
            at += 1;
        }
    }
    words
}

/// A name as PostgreSQL reads it : a quoted name as written, else in small letters.
#[must_use]
pub fn name_of(word: &str) -> String {
    match word.strip_prefix('"').and_then(|inner| inner.strip_suffix('"')) {
        Some(inner) => inner.replace("\"\"", "\""),
        None => word.to_lowercase(),
    }
}

/// A string literal's text (`'it''s'` is `it's`).
#[must_use]
pub fn text_of(word: &str) -> Option<String> {
    word.strip_prefix('\'').and_then(|inner| inner.strip_suffix('\'')).map(|inner| inner.replace("''", "'"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statements_end_where_postgresql_ends_them() {
        let sql = "-- a comment ; not the end\ncreate table a (x text default 'a;b'); /* c; */\n\
                   create function f() returns int language plpgsql as $$ begin return 1; end; $$;\n\
                   create function g() returns text as $body$ select 'x;' $body$ language sql;\n\
                   select \"we;ird\"; select E'it\\'s;'; select $1::int;\n\nselect 'it''s; fine'";
        let statements = split(sql);
        let texts: Vec<&str> = statements.iter().map(|statement| statement.text.as_str()).collect();
        assert_eq!(texts.len(), 7, "{texts:#?}");
        assert_eq!(texts[0], "create table a (x text default 'a;b')");
        assert!(texts[1].ends_with("end; $$"));
        assert!(texts[2].contains("'x;'"));
        assert_eq!(texts[3], "select \"we;ird\"");
        assert_eq!(texts[4], "select E'it\\'s;'");
        assert_eq!(texts[5], "select $1::int");
        assert_eq!(texts[6], "select 'it''s; fine'");
        assert_eq!(statements[0].line, 2);
        assert_eq!(statements[6].line, 7);
    }

    #[test]
    fn words_keep_quotes_and_bodies_whole() {
        assert_eq!(
            words("CREATE POLICY \"Members read\" ON public.tasks FOR SELECT USING ((select auth.uid()) = created_by)"),
            [
                "create",
                "policy",
                "\"Members read\"",
                "on",
                "public",
                ".",
                "tasks",
                "for",
                "select",
                "using",
                "(",
                "(",
                "select",
                "auth",
                ".",
                "uid",
                "(",
                ")",
                ")",
                "=",
                "created_by",
                ")"
            ]
        );
        assert_eq!(
            words("select a->>'b', x::text from t where y <> 1"),
            ["select", "a", "->>", "'b'", ",", "x", "::", "text", "from", "t", "where", "y", "<>", "1"]
        );
        assert_eq!(words("as $$ select 1; $$ language sql")[1], "$$ select 1; $$");
        assert_eq!(name_of("\"Mixed\"\"Case\""), "Mixed\"Case");
        assert_eq!(name_of("Tasks"), "tasks");
        assert_eq!(text_of("'it''s'").as_deref(), Some("it's"));
    }
}
