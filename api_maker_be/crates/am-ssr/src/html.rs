//! What the server writes into a page itself : the escaped values of the engine, the markers of what depends on the
//! request (`notes/ssr.md`), and the head of the page.

/// The character which stands before the letter of a marker : no escaped text holds it.
pub const MARKER: char = '\0';

/// A text as HTML writes it, in a text and in the value of an attribute between double quotes : `&`, `<`, `>`, `"`
/// and `'` as their references, and the marker as the character which replaces what can not be read. The rules of
/// the compiler (`am_tsc::ssr::html::escape`) : a text is the same in a template and in a value.
#[must_use]
pub fn escape(text: &str) -> String {
    // Most texts have nothing to escape : they are copied once.
    let Some(first) = text.find(['&', '<', '>', '"', '\'', MARKER]) else { return text.to_owned() };
    let mut out = String::with_capacity(text.len() + 16);
    out.push_str(&text[..first]);
    for character in text[first..].chars() {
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

/// What the markers of a page stand for in one answer.
#[derive(Debug, Clone, Copy, Default)]
pub struct Markers<'a> {
    /// The base path of the website : `/ssr/acme/shop`, or nothing behind a domain of its own.
    pub base: &'a str,
    /// The CSRF token of the visitor.
    pub csrf: &'a str,
    /// The nonce of the CSP of the answer.
    pub nonce: &'a str,
}

/// A text of the answer with its markers written : `\0B` the base path, `\0C` the token, `\0N` the nonce. A marker
/// of another letter is taken away.
#[must_use]
pub fn fill(text: &str, markers: &Markers<'_>) -> String {
    let Some(first) = text.find(MARKER) else { return text.to_owned() };
    let mut out = String::with_capacity(text.len() + 64);
    out.push_str(&text[..first]);
    let mut rest = &text[first..];
    while let Some(at) = rest.find(MARKER) {
        out.push_str(&rest[..at]);
        let after = &rest[at + 1..];
        let mut letters = after.chars();
        let letter = letters.next();
        out.push_str(match letter {
            Some('B') => markers.base,
            Some('C') => markers.csrf,
            Some('N') => markers.nonce,
            _ => "",
        });
        rest = letter.map_or("", |letter| &after[letter.len_utf8()..]);
    }
    out.push_str(rest);
    out
}

/// Writes `head` into a page : before its `</head>`, else in a `<head>` of its own before its `<body>`, else at its
/// start when it is a whole page. A page which is a piece (`<div>…</div>`) gets nothing.
pub fn inject_head(page: &mut String, head: &str) {
    if head.is_empty() {
        return;
    }
    if let Some(at) = find_tag(page, "</head") {
        page.insert_str(at, head);
    } else if let Some(at) = find_tag(page, "<body") {
        page.insert_str(at, &format!("<head>{head}</head>"));
    } else if let Some(at) = find_tag(page, "<html") {
        let end = page[at..].find('>').map_or(page.len(), |end| at + end + 1);
        page.insert_str(end, &format!("<head>{head}</head>"));
    }
}

/// Writes HTML before the end of the body of a page (`</body>`), else at its end.
pub fn append_to_body(page: &mut String, html: &str) {
    match rfind_tag(page, "</body") {
        Some(at) => page.insert_str(at, html),
        None => page.push_str(html),
    }
}

/// A whole page starts with its doctype : `<!DOCTYPE html>` is written before a page which starts with `<html`.
pub fn with_doctype(page: &mut String) {
    let start = page.trim_start();
    if start.len() >= 5 && start[..5].eq_ignore_ascii_case("<html") {
        page.insert_str(0, "<!DOCTYPE html>");
    }
}

/// Where a tag starts in a page, in any case (`</HEAD>`) : the first one.
fn find_tag(page: &str, tag: &str) -> Option<usize> {
    let bytes = page.as_bytes();
    let tag = tag.as_bytes();
    (0..bytes.len().saturating_sub(tag.len() - 1)).find(|&at| {
        bytes[at..at + tag.len()].eq_ignore_ascii_case(tag)
            && bytes.get(at + tag.len()).is_none_or(|next| matches!(next, b'>' | b' ' | b'\t' | b'\n' | b'\r' | b'/'))
    })
}

/// Where the last tag of a kind starts in a page.
fn rfind_tag(page: &str, tag: &str) -> Option<usize> {
    let bytes = page.as_bytes();
    let tag = tag.as_bytes();
    (0..bytes.len().saturating_sub(tag.len() - 1)).rev().find(|&at| bytes[at..at + tag.len()].eq_ignore_ascii_case(tag))
}

/// The text of a value for a `<script>` of the page : JSON which can not end the element nor open a comment, with
/// the separators of lines JavaScript did not take before ES2019 escaped.
#[must_use]
pub fn script_json(json: &str) -> String {
    json.replace('<', "\\u003c")
        .replace('>', "\\u003e")
        .replace('&', "\\u0026")
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_html_gives_a_meaning_to_is_escaped() {
        assert_eq!(escape("plain"), "plain");
        assert_eq!(
            escape(r#"<a href="x">Tom & 'Jerry'</a>"#),
            "&lt;a href=&quot;x&quot;&gt;Tom &amp; &#39;Jerry&#39;&lt;/a&gt;"
        );
        assert_eq!(escape("é ✓ <"), "é ✓ &lt;");
        assert_eq!(escape("\0B/x"), "\u{FFFD}B/x", "a text can not write a marker");
    }

    #[test]
    fn markers_are_written_for_the_answer() {
        let markers = Markers { base: "/ssr/shop", csrf: "tok", nonce: "n0" };
        assert_eq!(
            fill("<a href=\"\0B/about\">a</a><input value=\"\0C\"><script nonce=\"\0N\"></script>\0Z.\0", &markers),
            "<a href=\"/ssr/shop/about\">a</a><input value=\"tok\"><script nonce=\"n0\"></script>."
        );
        assert_eq!(fill("nothing to write", &markers), "nothing to write");
        let root = Markers { base: "", ..markers };
        assert_eq!(fill("\0B/", &root), "/");
        assert_eq!(fill("\0é", &root), "", "a marker of another letter goes, with its letter");
    }

    #[test]
    fn the_head_is_written_where_a_page_has_one() {
        let mut page = "<html><HEAD><title>x</title></HEAD><body></body></html>".to_owned();
        inject_head(&mut page, "<meta a>");
        assert_eq!(page, "<html><HEAD><title>x</title><meta a></HEAD><body></body></html>");
        let mut page = "<html lang=\"en\"><body>b</body></html>".to_owned();
        inject_head(&mut page, "<meta a>");
        assert_eq!(page, "<html lang=\"en\"><head><meta a></head><body>b</body></html>");
        let mut page = "<html lang=\"en\"></html>".to_owned();
        inject_head(&mut page, "<meta a>");
        assert_eq!(page, "<html lang=\"en\"><head><meta a></head></html>");
        let mut piece = "<div>piece</div>".to_owned();
        inject_head(&mut piece, "<meta a>");
        assert_eq!(piece, "<div>piece</div>");
        let mut header = "<header>no head</header>".to_owned();
        inject_head(&mut header, "<meta a>");
        assert_eq!(header, "<header>no head</header>", "<header> is no <head>");
    }

    #[test]
    fn a_whole_page_gets_its_doctype() {
        let mut page = "<html><body></body></html>".to_owned();
        with_doctype(&mut page);
        assert_eq!(page, "<!DOCTYPE html><html><body></body></html>");
        let mut piece = "<div></div>".to_owned();
        with_doctype(&mut piece);
        assert_eq!(piece, "<div></div>");
        let mut body = "<html><body>x</body></html>".to_owned();
        append_to_body(&mut body, "<script></script>");
        assert_eq!(body, "<html><body>x<script></script></body></html>");
    }

    #[test]
    fn json_in_a_script_can_not_end_it() {
        assert_eq!(script_json(r#"{"a":"</script><!--&"}"#), r#"{"a":"\u003c/script\u003e\u003c!--\u0026"}"#);
    }
}
