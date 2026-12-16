//! The `.env` files a Supabase project keeps its values in, read as the Supabase CLI reads them (godotenv) : `NAME=value`,
//! `export NAME=value`, values between single quotes taken as they are, values between double quotes with `\n`, `\"`
//! and `\\` read, a `#` after a space starting a comment of a value without quotes.

use std::collections::BTreeMap;

/// The values of a `.env` file by their names. A name written twice keeps its last value.
#[must_use]
pub fn parse(text: &str) -> BTreeMap<String, String> {
    let mut values = BTreeMap::new();
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        let line = line.trim_start();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line = line.strip_prefix("export ").map_or(line, str::trim_start);
        let Some((name, rest)) = line.split_once('=') else { continue };
        let name = name.trim();
        if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == '-') {
            continue;
        }
        let rest = rest.trim_start();
        let value = if let Some(quoted) = rest.strip_prefix('"') {
            // A value between double quotes may go on over several lines.
            let mut whole = quoted.to_owned();
            while !closes(&whole) {
                match lines.next() {
                    Some(next) => {
                        whole.push('\n');
                        whole.push_str(next);
                    }
                    None => break,
                }
            }
            unescape(until_closing(&whole))
        } else if let Some(quoted) = rest.strip_prefix('\'') {
            quoted.split_once('\'').map_or(quoted, |(inside, _)| inside).to_owned()
        } else {
            without_comment(rest).trim_end().to_owned()
        };
        values.insert(name.to_owned(), value);
    }
    values
}

/// Whether a value which began with a double quote has its closing one : a double quote no backslash escapes.
fn closes(text: &str) -> bool {
    let mut escaped = false;
    for character in text.chars() {
        match character {
            '\\' if !escaped => escaped = true,
            '"' if !escaped => return true,
            _ => escaped = false,
        }
    }
    false
}

/// What stands before the closing double quote.
fn until_closing(text: &str) -> &str {
    let mut escaped = false;
    for (at, character) in text.char_indices() {
        match character {
            '\\' if !escaped => escaped = true,
            '"' if !escaped => return &text[..at],
            _ => escaped = false,
        }
    }
    text
}

/// The escapes of a value between double quotes.
fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut characters = text.chars();
    while let Some(character) = characters.next() {
        if character != '\\' {
            out.push(character);
            continue;
        }
        match characters.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some(other) => out.push(other),
            None => out.push('\\'),
        }
    }
    out
}

/// A value without quotes, up to a `#` which a space precedes.
fn without_comment(text: &str) -> &str {
    let bytes = text.as_bytes();
    for (at, byte) in bytes.iter().enumerate() {
        if *byte == b'#' && (at == 0 || bytes[at - 1].is_ascii_whitespace()) {
            return &text[..at];
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_form_of_a_line_is_read() {
        let text = "# a comment\nPLAIN=value\nexport EXPORTED=yes\nSPACED = around  \nSINGLE='a $b # c'\nDOUBLE=\"line\\none \\\"q\\\"\"\nCOMMENTED=value # said\nHASH=a#b\nEMPTY=\n\nBROKEN\nMULTI=\"first\nsecond\"\nPLAIN=again\n";
        let values = parse(text);
        assert_eq!(values.get("PLAIN").map(String::as_str), Some("again"));
        assert_eq!(values.get("EXPORTED").map(String::as_str), Some("yes"));
        assert_eq!(values.get("SPACED").map(String::as_str), Some("around"));
        assert_eq!(values.get("SINGLE").map(String::as_str), Some("a $b # c"));
        assert_eq!(values.get("DOUBLE").map(String::as_str), Some("line\none \"q\""));
        assert_eq!(values.get("COMMENTED").map(String::as_str), Some("value"));
        assert_eq!(values.get("HASH").map(String::as_str), Some("a#b"));
        assert_eq!(values.get("EMPTY").map(String::as_str), Some(""));
        assert_eq!(values.get("MULTI").map(String::as_str), Some("first\nsecond"));
        assert!(!values.contains_key("BROKEN"));
    }

    #[test]
    fn the_files_of_the_sample_are_read() {
        let text = "WEBHOOK_SECRET=sample-webhook-secret-not-real\nSIGNING_SECRET=sample-signing-secret-not-real\n";
        let values = parse(text);
        assert_eq!(values.len(), 2);
        assert_eq!(values["SIGNING_SECRET"], "sample-signing-secret-not-real");
    }
}
