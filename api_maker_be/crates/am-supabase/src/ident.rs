//! Names and texts as PostgreSQL reads them in a statement.

/// A name between double quotes, its own double quotes doubled : `tasks` is `"tasks"`, `a"b` is `"a""b"`.
#[must_use]
pub fn quote(name: &str) -> String {
    let mut quoted = String::with_capacity(name.len() + 2);
    quoted.push('"');
    for character in name.chars() {
        if character == '"' {
            quoted.push('"');
        }
        quoted.push(character);
    }
    quoted.push('"');
    quoted
}

/// A name of a schema and a table : `"public"."tasks"`.
#[must_use]
pub fn qualified(schema: &str, name: &str) -> String {
    format!("{}.{}", quote(schema), quote(name))
}

/// A text between single quotes, its own single quotes doubled : `it's` is `'it''s'`. A text with a backslash is
/// written as an escape string (`E'a\\b'`), which reads the same whatever `standard_conforming_strings` says.
#[must_use]
pub fn literal(text: &str) -> String {
    let mut quoted = String::with_capacity(text.len() + 3);
    if text.contains('\\') {
        quoted.push('E');
    }
    quoted.push('\'');
    for character in text.chars() {
        match character {
            '\'' => quoted.push_str("''"),
            '\\' => quoted.push_str("\\\\"),
            other => quoted.push(other),
        }
    }
    quoted.push('\'');
    quoted
}

/// The text of a PostgreSQL array of texts : `{"a","b c"}`, each item between double quotes, its own double quotes
/// and backslashes escaped. `None` is `NULL`.
#[must_use]
pub fn array_literal<'a>(items: impl IntoIterator<Item = Option<&'a str>>) -> String {
    let mut text = String::from("{");
    for (at, item) in items.into_iter().enumerate() {
        if at > 0 {
            text.push(',');
        }
        match item {
            None => text.push_str("NULL"),
            Some(item) => {
                text.push('"');
                for character in item.chars() {
                    if character == '"' || character == '\\' {
                        text.push('\\');
                    }
                    text.push(character);
                }
                text.push('"');
            }
        }
    }
    text.push('}');
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_stand_between_double_quotes() {
        assert_eq!(quote("tasks"), "\"tasks\"");
        assert_eq!(quote("a\"b"), "\"a\"\"b\"");
        assert_eq!(quote(""), "\"\"");
        assert_eq!(qualified("public", "tasks"), "\"public\".\"tasks\"");
    }

    #[test]
    fn texts_stand_between_single_quotes() {
        assert_eq!(literal("english"), "'english'");
        assert_eq!(literal("it's"), "'it''s'");
        assert_eq!(literal("a\\b"), "E'a\\\\b'");
    }

    #[test]
    fn arrays_quote_every_item() {
        assert_eq!(array_literal([Some("todo"), Some("doing")]), "{\"todo\",\"doing\"}");
        assert_eq!(array_literal([Some("a,b"), None, Some("q\"\\")]), "{\"a,b\",NULL,\"q\\\"\\\\\"}");
        assert_eq!(array_literal(std::iter::empty()), "{}");
    }
}
