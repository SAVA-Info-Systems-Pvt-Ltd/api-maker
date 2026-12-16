//! What the compiler writes of HTML itself : the escaped texts of a template, the text of JSX as React reads it,
//! and which elements and attributes HTML treats apart.
//!
//! The engine escapes the values of a page with the same rules at render time (`am-ssr`, `escape`) : a text is the
//! same in a template and in a value.

/// The marker which stands before a letter for what the server writes when the answer leaves (`notes/ssr.md`) : the
/// character no escaped text holds.
pub const MARKER: char = '\0';

/// The marker of the base path of the website : `/ssr/<apiPath>/<website>`, or nothing behind a domain of its own.
pub const BASE: &str = "\0B";
/// The marker of the CSRF token of the visitor.
pub const CSRF: &str = "\0C";
/// The marker of the nonce of the CSP of the answer.
pub const NONCE: &str = "\0N";

/// A text as HTML writes it, in a text and in the value of an attribute between double quotes : `&`, `<`, `>`, `"`
/// and `'` as their references, and the marker (`\0`) as the character which replaces what can not be read.
#[must_use]
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    for character in text.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            MARKER => out.push('\u{FFFD}'),
            other => out.push(other),
        }
    }
    out
}

/// The text of a piece of JSX text, as React makes it (`cleanJSXElementLiteralChild` of Babel) : a tab is a space,
/// every line but the first loses the spaces it starts with and every line but the last the ones it ends with,
/// lines with nothing left go, and the others are joined by a space.
#[must_use]
pub fn jsx_text(text: &str) -> String {
    let lines: Vec<&str> = text.split("\r\n").flat_map(|line| line.split(['\n', '\r'])).collect();
    let last_with_text = lines.iter().rposition(|line| line.chars().any(|c| c != ' ' && c != '\t')).unwrap_or(0);
    let mut out = String::new();
    for (index, line) in lines.iter().enumerate() {
        let mut line = line.replace('\t', " ");
        if index != 0 {
            line = line.trim_start_matches(' ').to_owned();
        }
        if index != lines.len() - 1 {
            line = line.trim_end_matches(' ').to_owned();
        }
        if !line.is_empty() {
            out.push_str(&line);
            if index != last_with_text {
                out.push(' ');
            }
        }
    }
    out
}

/// The elements which have no end and no content : `<br>`, `<img>`.
#[must_use]
pub fn is_void(tag: &str) -> bool {
    matches!(
        tag,
        "area"
            | "base"
            | "br"
            | "col"
            | "embed"
            | "hr"
            | "img"
            | "input"
            | "link"
            | "meta"
            | "source"
            | "track"
            | "wbr"
    )
}

/// The elements whose content is no HTML but the text of another language : it is not escaped, and must not end
/// them before their end.
#[must_use]
pub fn is_raw_text(tag: &str) -> bool {
    matches!(tag, "script" | "style")
}

/// The attributes whose value is an address the browser goes to or loads : an address of the website (`/about`) gets
/// the base path in front of it, and `javascript:` is refused.
#[must_use]
pub fn is_address(attribute: &str) -> bool {
    matches!(
        attribute,
        "href"
            | "src"
            | "action"
            | "formaction"
            | "poster"
            | "data"
            | "xlink:href"
            | "hx-get"
            | "hx-post"
            | "hx-put"
            | "hx-patch"
            | "hx-delete"
    )
}

/// Whether an address runs script when it is followed : `javascript:` and `vbscript:`, as a browser reads the
/// scheme (white space and control characters inside it are skipped, letters in any case).
#[must_use]
pub fn runs_script(address: &str) -> bool {
    let scheme: String = address
        .chars()
        .filter(|c| !c.is_whitespace() && !c.is_control())
        .take(11)
        .collect::<String>()
        .to_ascii_lowercase();
    scheme.starts_with("javascript:") || scheme.starts_with("vbscript:")
}

/// Whether an address is one of the website : it starts with one `/` (not `//` nor `/\`, which name another host).
#[must_use]
pub fn is_of_the_website(address: &str) -> bool {
    let mut characters = address.chars();
    characters.next() == Some('/') && !matches!(characters.next(), Some('/' | '\\'))
}

/// The name of an attribute as HTML has it, for the name React gives it in JSX.
#[must_use]
pub fn attribute_name(name: &str) -> &str {
    match name {
        "className" => "class",
        "htmlFor" => "for",
        "defaultValue" => "value",
        "defaultChecked" => "checked",
        "acceptCharset" => "accept-charset",
        "httpEquiv" => "http-equiv",
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_html_gives_a_meaning_to_is_escaped() {
        assert_eq!(
            escape(r#"<a href="x">Tom & 'Jerry'</a>"#),
            "&lt;a href=&quot;x&quot;&gt;Tom &amp; &#39;Jerry&#39;&lt;/a&gt;"
        );
        assert_eq!(escape("plain text, é ✓"), "plain text, é ✓");
        assert_eq!(escape("a\0Bb"), "a\u{FFFD}Bb", "a marker can not be written by a text");
        assert_eq!(escape(""), "");
    }

    #[test]
    fn jsx_text_is_read_as_react_reads_it() {
        assert_eq!(jsx_text("Hello world"), "Hello world");
        assert_eq!(jsx_text("  Hello  "), "  Hello  ", "one line keeps its spaces");
        assert_eq!(jsx_text("\n    Hello\n    world\n  "), "Hello world");
        assert_eq!(jsx_text("\n  \n  "), "");
        assert_eq!(jsx_text("a\tb"), "a b");
        assert_eq!(jsx_text("Hello \n  "), "Hello");
        assert_eq!(jsx_text("\n  Hello "), "Hello ");
        assert_eq!(jsx_text("one\r\ntwo\rthree"), "one two three");
    }

    #[test]
    fn addresses_which_run_script_are_known_in_every_form() {
        for address in ["javascript:alert(1)", " JavaScript:x", "java\tscript:x", "java\nscript:x", "vbscript:x"] {
            assert!(runs_script(address), "{address:?}");
        }
        for address in ["/about", "https://example.com", "mailto:a@b.c", "#top", "data:image/png;base64,AA", ""] {
            assert!(!runs_script(address), "{address:?}");
        }
    }

    #[test]
    fn the_addresses_of_the_website_start_with_one_slash() {
        assert!(is_of_the_website("/"));
        assert!(is_of_the_website("/products?page=2"));
        assert!(!is_of_the_website("//evil.example"));
        assert!(!is_of_the_website("/\\evil.example"));
        assert!(!is_of_the_website("https://example.com/"));
        assert!(!is_of_the_website("about"));
        assert!(!is_of_the_website(""));
    }

    #[test]
    fn react_names_are_the_names_of_html() {
        assert_eq!(attribute_name("className"), "class");
        assert_eq!(attribute_name("htmlFor"), "for");
        assert_eq!(attribute_name("class"), "class");
        assert_eq!(attribute_name("data-id"), "data-id");
        assert!(is_void("br") && is_void("img") && !is_void("div"));
        assert!(is_raw_text("script") && is_raw_text("style") && !is_raw_text("textarea"));
    }
}
