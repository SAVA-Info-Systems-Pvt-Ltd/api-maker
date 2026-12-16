//! The `.env` file format.
//!
//! Parsed exactly like the `dotenv` package (16.x) the Node.js backend reads the same files with : no variable
//! expansion, so a `$` in a password is a `$`; `\n` and `\r` escapes in double quoted values only; an unquoted value
//! ends at a `#`; quoted values can span lines.

use std::sync::LazyLock;

use regex::Regex;

/// One `NAME=value` (or `NAME: value`) entry, with an optional `export` in front and comment behind.
#[expect(clippy::expect_used, reason = "a constant pattern, covered by the tests of this module")]
static LINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?m)^\s*(?:export\s+)?([A-Za-z0-9_.\-]+)(?:\s*=\s*?|:\s+?)",
        r#"(\s*'(?:\\'|[^'])*'|\s*"(?:\\"|[^"])*"|\s*`(?:\\`|[^`])*`|[^#\r\n]+)?"#,
        r"\s*(?:#.*)?$",
    ))
    .expect("the .env line pattern is valid")
});

/// The variables of a `.env` file, in the order they are written. A name written twice appears twice.
pub(crate) fn parse(source: &str) -> Vec<(String, String)> {
    let source = source.replace("\r\n", "\n").replace('\r', "\n");
    LINE.captures_iter(&source)
        .map(|captures| {
            let name = captures[1].to_owned();
            let value = captures.get(2).map_or("", |value| value.as_str()).trim();
            (name, unquote(value))
        })
        .collect()
}

fn unquote(value: &str) -> String {
    let mut chars = value.chars();
    let (Some(first), Some(last)) = (chars.next(), chars.next_back()) else {
        return value.to_owned();
    };
    if !matches!(first, '\'' | '"' | '`') || first != last {
        return value.to_owned();
    }
    let inner = chars.as_str();
    if first == '"' { inner.replace("\\n", "\n").replace("\\r", "\r") } else { inner.to_owned() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(source: &str) -> Vec<(String, String)> {
        parse(source)
    }

    fn pair(name: &str, value: &str) -> (String, String) {
        (name.to_owned(), value.to_owned())
    }

    #[test]
    fn plain_values_and_comments() {
        let source =
            "# comment\n\nNODE_ENV=production\nam__port=38246 # inline comment\n  am__serverName = server1  \nEMPTY=\n";
        assert_eq!(
            parsed(source),
            [
                pair("NODE_ENV", "production"),
                pair("am__port", "38246"),
                pair("am__serverName", "server1"),
                pair("EMPTY", "")
            ]
        );
    }

    #[test]
    fn quoted_values_keep_hashes_and_spaces() {
        let source = concat!(
            "BE_HOST_PORT=\"http://__ip_address__:38246\" # 👈 comment\n",
            "SINGLE=' a # b '\n",
            "BACKTICK=`it's \"fine\"`\n",
        );
        assert_eq!(
            parsed(source),
            [
                pair("BE_HOST_PORT", "http://__ip_address__:38246"),
                pair("SINGLE", " a # b "),
                pair("BACKTICK", "it's \"fine\"")
            ]
        );
    }

    #[test]
    fn json5_in_single_quotes_is_taken_as_it_is() {
        let source = r#"am__redisInternal='{"nodes": [{port:6379, host:"127.0.0.1", pass: ""}]}'"#;
        assert_eq!(
            parsed(source),
            [pair("am__redisInternal", r#"{"nodes": [{port:6379, host:"127.0.0.1", pass: ""}]}"#)]
        );
    }

    #[test]
    fn nothing_is_expanded() {
        let source = "A=1\nPASS=abc$A${A}def\nQUOTED=\"$A\"\n";
        assert_eq!(parsed(source), [pair("A", "1"), pair("PASS", "abc$A${A}def"), pair("QUOTED", "$A")]);
    }

    #[test]
    fn escapes_only_in_double_quotes() {
        let source = "DOUBLE=\"a\\nb\\rc\\td\"\nSINGLE='a\\nb'\nPLAIN=a\\nb\n";
        assert_eq!(parsed(source), [pair("DOUBLE", "a\nb\rc\\td"), pair("SINGLE", "a\\nb"), pair("PLAIN", "a\\nb")]);
    }

    #[test]
    fn quoted_values_span_lines() {
        let source = "KEY=\"line 1\nline 2\"\nNEXT=x\n";
        assert_eq!(parsed(source), [pair("KEY", "line 1\nline 2"), pair("NEXT", "x")]);
    }

    #[test]
    fn export_colon_and_windows_line_ends() {
        let source = "export A=1\r\nB: 2\r\nC.d-e=3\r";
        assert_eq!(parsed(source), [pair("A", "1"), pair("B", "2"), pair("C.d-e", "3")]);
    }

    #[test]
    fn an_unbalanced_quote_stays_in_the_value() {
        let source = "A='abc' trailing\nB=\"abc\nC=1\n";
        let values = parsed(source);
        assert_eq!(values[0], pair("A", "'abc' trailing"));
        assert_eq!(values[1].0, "B");
    }

    #[test]
    fn lines_without_an_assignment_are_skipped() {
        assert_eq!(parsed("just text\n= no name\nA=1\n"), [pair("A", "1")]);
    }
}
