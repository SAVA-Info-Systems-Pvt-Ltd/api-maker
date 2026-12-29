//! The statements of a file of SQL : split where PostgreSQL ends them (`;` outside strings, quoted names, comments and
//! bodies), each with the line it starts on, and read into words for [`super::classify`].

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
    let text = |from: usize, to: usize| chars[from..to].iter().collect::<String>().trim().to_owned();
    let found = pieces(&chars).into_iter();
    found.filter_map(|piece| piece.start.map(|(at, line)| Statement { text: text(at, piece.end), line })).collect()
}

/// The statements of a text of SQL as the history of the migrations keeps them (`supabase_migrations.schema_migrations`) : each with
/// the comments before it, and the comments after the last one as one more. `supabase migration fetch` writes the file again from them.
#[must_use]
pub fn kept(sql: &str) -> Vec<String> {
    let chars: Vec<char> = sql.chars().collect();
    let texts = pieces(&chars).into_iter().map(|piece| chars[piece.from..piece.end].iter().collect::<String>());
    texts.map(|text| text.trim().to_owned()).filter(|text| !text.is_empty()).collect()
}

/// What stands between two ends of statements.
struct Piece {
    /// Where the end before it was.
    from: usize,
    /// Where its first word is, and the line : none when it holds blanks and comments only.
    start: Option<(usize, usize)>,
    /// Its `;`, or the end of the text.
    end: usize,
}

/// A text cut where PostgreSQL's own `psql` ends its statements : at each `;` which stands in no string, name, comment or body, between no
/// parentheses (the actions of a rule), and not within `BEGIN ATOMIC … END`, the body of a function in SQL (`pg_dump` writes them).
fn pieces(chars: &[char]) -> Vec<Piece> {
    let mut pieces = Vec::new();
    let (mut at, mut line, mut from, mut start) = (0, 1, 0, None);
    let (mut parentheses, mut bodies) = (0_usize, 0_usize);
    // The first words of the statement : whether it makes a function.
    let mut first: Vec<String> = Vec::new();
    while at < chars.len() {
        let letter = chars[at];
        let end = token_end(chars, at);
        let is_comment = matches!((letter, chars.get(at + 1)), ('-', Some('-')) | ('/', Some('*')));
        if letter == ';' && parentheses == 0 && bodies == 0 {
            pieces.push(Piece { from, start: start.take(), end: at });
            from = end;
            first.clear();
        } else if !is_comment && !letter.is_whitespace() {
            start.get_or_insert((at, line));
            match letter {
                '(' => parentheses += 1,
                ')' => parentheses = parentheses.saturating_sub(1),
                _ if letter.is_alphanumeric() || letter == '_' => {
                    let word = chars[at..end].iter().collect::<String>().to_lowercase();
                    if parentheses == 0 && makes_a_function(&first) {
                        match word.as_str() {
                            "begin" => bodies += 1,
                            // (It ends with END as well.)
                            "case" if bodies > 0 => bodies += 1,
                            "end" => bodies = bodies.saturating_sub(1),
                            _ => {}
                        }
                    }
                    if first.len() < 4 {
                        first.push(word);
                    }
                }
                _ => {}
            }
        }
        line += chars[at..end].iter().filter(|letter| **letter == '\n').count();
        at = end;
    }
    pieces.push(Piece { from, start, end: chars.len() });
    pieces
}

/// Whether a statement which begins with these words makes a function or a procedure.
fn makes_a_function(first: &[String]) -> bool {
    let words: Vec<&str> = first.iter().map(String::as_str).collect();
    matches!(
        words.as_slice(),
        ["create", "function" | "procedure", ..] | ["create", "or", "replace", "function" | "procedure"]
    )
}

/// Where what begins at `at` ends : a comment, a string, a quoted name, a body between dollars, a word, or one sign.
fn token_end(chars: &[char], at: usize) -> usize {
    let letter = chars[at];
    let mut end = at + 1;
    match letter {
        // To the end of the line.
        '-' if chars.get(end) == Some(&'-') => {
            while end < chars.len() && chars[end] != '\n' {
                end += 1;
            }
        }
        // Between /* and */ : they nest in PostgreSQL.
        '/' if chars.get(end) == Some(&'*') => {
            let mut depth = 1;
            end += 1;
            while end < chars.len() && depth > 0 {
                match (chars[end], chars.get(end + 1)) {
                    ('/', Some('*')) => (depth, end) = (depth + 1, end + 2),
                    ('*', Some('/')) => (depth, end) = (depth - 1, end + 2),
                    _ => end += 1,
                }
            }
        }
        // A string ('it''s', E'\'') or a quoted name ("a""b") : to its closing quote.
        '\'' | '"' => {
            let escapes = letter == '\''
                && at > 0
                && matches!(chars[at - 1], 'e' | 'E')
                && (at < 2 || !chars[at - 2].is_alphanumeric());
            while end < chars.len() {
                if escapes && chars[end] == '\\' {
                    end += 2;
                } else if chars[end] != letter {
                    end += 1;
                } else if chars.get(end + 1) == Some(&letter) {
                    end += 2;
                } else {
                    return end + 1;
                }
            }
        }
        // $$ … $$ or $tag$ … $tag$ (not a parameter like $1).
        '$' => {
            if let Some(tag) = dollar_tag(chars, at) {
                let tag: Vec<char> = tag.chars().collect();
                end = at + tag.len();
                while end < chars.len() && !chars[end..].starts_with(&tag) {
                    end += 1;
                }
                end += tag.len();
            }
        }
        _ if letter.is_alphanumeric() || letter == '_' => {
            while end < chars.len() && (chars[end].is_alphanumeric() || chars[end] == '_') {
                end += 1;
            }
        }
        _ => {}
    }
    end.min(chars.len())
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
    fn a_function_whose_body_is_sql_is_one_statement() {
        // As `pg_dump` writes them, and as `supabase migration up` takes them.
        let sql = "create table a (id int);\ncreate or replace function two(a int) returns int language sql\nbegin atomic\n  \
                   select case when a > 1 then 1 else 2 end;\n  select (case a when 1 then 2 end);\n  select a + 1;\nend;\n\
                   CREATE PROCEDURE p() LANGUAGE sql BEGIN ATOMIC INSERT INTO a VALUES (1); INSERT INTO a VALUES (2); END;\n\
                   create function f() returns int language sql return 1; select 1 as begin; select 2 as \"end\";\nbegin; select 3; commit";
        let texts: Vec<String> = split(sql).into_iter().map(|statement| statement.text).collect();
        assert_eq!(texts.len(), 9, "{texts:#?}");
        assert!(texts[1].starts_with("create or replace function two") && texts[1].ends_with("select a + 1;\nend"));
        assert!(texts[2].ends_with("VALUES (2); END"), "{}", texts[2]);
        assert_eq!(texts[3], "create function f() returns int language sql return 1");
        assert_eq!(&texts[4..], ["select 1 as begin", "select 2 as \"end\"", "begin", "select 3", "commit"]);
    }

    #[test]
    fn the_actions_of_a_rule_are_one_statement() {
        let sql =
            "create rule r as on insert to a do also (insert into b values (1); insert into b values (';)')); select 1";
        let texts: Vec<String> = split(sql).into_iter().map(|statement| statement.text).collect();
        assert_eq!(texts.len(), 2, "{texts:#?}");
        assert!(texts[0].ends_with("values (';)'))"));
        // A parenthesis too many keeps the statements after it apart.
        assert_eq!(split("select 1); select 2; select 3").len(), 3);
    }

    #[test]
    fn the_history_of_the_migrations_keeps_the_comments() {
        let sql = "-- one ; of them\ncreate table a (id int);\n\n/* two */ select 1 -- in it\n;;\n-- the end\n";
        assert_eq!(
            kept(sql),
            ["-- one ; of them\ncreate table a (id int)", "/* two */ select 1 -- in it", "-- the end"]
        );
        assert_eq!(split(sql).len(), 2);
        assert_eq!(kept(" \n;\n"), Vec::<String>::new());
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
