//! `$regex` as MongoDB reads it (PCRE2, with its options `i`, `m`, `s`, `x`), run by `regress` (the regular
//! expressions of ECMAScript).
//!
//! The two read most patterns the same way, but not all : PCRE's `$` also matches before a newline at the end,
//! its `.` and `^` know only `\n` as the end of a line, its `\s` is ASCII. A pattern is therefore written again
//! for `regress` with PCRE's meaning (`$` becomes `(?=\n?$)`…). What can not be written again with the same meaning
//! (possessive quantifiers, atomic groups, recursion, conditionals, `\K`…) is refused with a clear error, never
//! run with another meaning.

use crate::{Error, Result};

/// A compiled `$regex`.
#[derive(Debug, Clone)]
pub struct Regex {
    /// The pattern as it was given.
    pub pattern: String,
    /// The options as they were given.
    pub options: String,
    compiled: std::sync::Arc<regress::Regex>,
}

impl PartialEq for Regex {
    fn eq(&self, other: &Self) -> bool {
        self.pattern == other.pattern && self.options == other.options
    }
}

impl Regex {
    /// Compiles a pattern with MongoDB's options (`i`, `m`, `s`, `x` ; `u` is accepted and changes nothing).
    ///
    /// # Errors
    ///
    /// An option MongoDB does not know (51108), a pattern PCRE refuses (51091), or one this crate can not run with
    /// PCRE's meaning.
    pub fn new(pattern: &str, options: &str) -> Result<Self> {
        let mut flags = Flags::default();
        for option in options.chars() {
            match option {
                'i' => flags.icase = true,
                'm' => flags.multiline = true,
                's' => flags.dot_all = true,
                'x' => flags.extended = true,
                'u' => {}
                other => return Err(Error::location(51108, format!("invalid flag in regex options: {other}"))),
            }
        }
        pcre_check(pattern, flags.extended || pattern.starts_with("(?x)"))?;
        let translated = translate(pattern, &mut flags)?;
        let compiled = regress::Regex::with_flags(
            &translated,
            regress::Flags {
                icase: flags.icase,
                multiline: false,
                dot_all: false,
                unicode: true,
                ..Default::default()
            },
        )
        .map_err(|error| Error::location(51091, format!("Regular expression is invalid: {error}")))?;
        Ok(Self { pattern: pattern.to_owned(), options: options.to_owned(), compiled: std::sync::Arc::new(compiled) })
    }

    /// Whether the pattern matches somewhere in the text.
    #[must_use]
    pub fn is_match(&self, text: &str) -> bool {
        self.compiled.find(text).is_some()
    }

    /// The first match : where it starts and ends (bytes), and its groups.
    #[must_use]
    pub fn find(&self, text: &str) -> Option<Found> {
        let found = self.compiled.find(text)?;
        let groups = found.groups().skip(1).map(|group| group.map(|range| (range.start, range.end))).collect();
        Some((found.start(), found.end(), groups))
    }
}

/// A match : where it starts and where it ends (bytes), and where each group starts and ends (`None` : the group
/// matched nothing).
pub type Found = (usize, usize, Vec<Option<(usize, usize)>>);

/// The options of a pattern, as they are read.
#[derive(Debug, Default, Clone, Copy)]
struct Flags {
    icase: bool,
    multiline: bool,
    dot_all: bool,
    extended: bool,
}

/// The whitespace of PCRE (ASCII), for `\s`.
const SPACE: &str = r"\t\n\x0B\f\r ";

/// Writes a PCRE pattern again as an ECMAScript pattern (with the flag `u`) with the same meaning.
fn translate(pattern: &str, flags: &mut Flags) -> Result<String> {
    let chars: Vec<char> = pattern.chars().collect();
    let mut out = String::with_capacity(pattern.len() + 16);
    let mut at = 0;
    // Options set at the very start, as `(?i)` : PCRE allows them anywhere, they are taken at the start only.
    while chars.get(at) == Some(&'(') && chars.get(at + 1) == Some(&'?') {
        let mut end = at + 2;
        let mut options = String::new();
        while let Some(option) = chars.get(end).filter(|option| option.is_ascii_alphabetic()) {
            options.push(*option);
            end += 1;
        }
        if chars.get(end) != Some(&')') || options.is_empty() {
            break;
        }
        for option in options.chars() {
            match option {
                'i' => flags.icase = true,
                'm' => flags.multiline = true,
                's' => flags.dot_all = true,
                'x' => flags.extended = true,
                _ => return Err(unsupported(pattern)),
            }
        }
        at = end + 1;
    }
    let mut groups = 0_usize;
    while at < chars.len() {
        let current = chars[at];
        match current {
            '\\' => {
                at = escape(&chars, at, flags, &mut out, false, pattern)?;
                continue;
            }
            '[' => {
                at = class(&chars, at, flags, &mut out, pattern)?;
                continue;
            }
            '.' => out.push_str(if flags.dot_all { r"[\s\S]" } else { r"[^\n]" }),
            '^' => out.push_str(if flags.multiline { r"(?<=^|\n)" } else { "^" }),
            '$' => out.push_str(if flags.multiline { r"(?=\n|$)" } else { r"(?=\n?$)" }),
            '(' => {
                if chars.get(at + 1) == Some(&'?') {
                    match chars.get(at + 2) {
                        Some(':' | '=' | '!') => {
                            out.push_str("(?");
                            out.push(chars[at + 2]);
                            at += 3;
                            continue;
                        }
                        Some('<') if matches!(chars.get(at + 3), Some('=' | '!')) => {
                            out.push_str("(?<");
                            out.push(chars[at + 3]);
                            at += 4;
                            continue;
                        }
                        Some('<') => {
                            groups += 1;
                            out.push_str("(?<");
                            at += 3;
                            continue;
                        }
                        Some('P') if chars.get(at + 3) == Some(&'<') => {
                            groups += 1;
                            out.push_str("(?<");
                            at += 4;
                            continue;
                        }
                        Some('P') if chars.get(at + 3) == Some(&'=') => {
                            // (?P=name) : a reference to a named group.
                            let close = find_from(&chars, at + 4, ')').ok_or_else(|| unsupported(pattern))?;
                            let name: String = chars[at + 4..close].iter().collect();
                            out.push_str(&format!(r"\k<{name}>"));
                            at = close + 1;
                            continue;
                        }
                        Some('#') => {
                            // A comment.
                            let close = find_from(&chars, at + 3, ')').ok_or_else(|| unsupported(pattern))?;
                            at = close + 1;
                            continue;
                        }
                        _ => return Err(unsupported(pattern)),
                    }
                }
                groups += 1;
                out.push('(');
            }
            '*' | '+' | '?' => {
                out.push(current);
                // A possessive quantifier (`a*+`) has no equal in ECMAScript ; `*?` (lazy) is the same in both.
                if chars.get(at + 1) == Some(&'+') {
                    return Err(unsupported(pattern));
                }
            }
            '{' => {
                // `{` which starts no quantifier is a character in PCRE ; ECMAScript with `u` refuses it.
                match quantifier_end(&chars, at) {
                    Some(end) => {
                        out.extend(&chars[at..=end]);
                        if chars.get(end + 1) == Some(&'+') {
                            return Err(unsupported(pattern));
                        }
                        at = end + 1;
                        continue;
                    }
                    None => out.push_str(r"\{"),
                }
            }
            '}' => out.push_str(r"\}"),
            ']' => out.push_str(r"\]"),
            ' ' | '\t' | '\n' | '\r' | '\x0B' | '\x0C' if flags.extended => {}
            '#' if flags.extended => {
                while at < chars.len() && chars[at] != '\n' {
                    at += 1;
                }
            }
            other => out.push(other),
        }
        at += 1;
    }
    let _ = groups;
    Ok(out)
}

/// Where the quantifier which `{` at `at` starts ends (its `}`) : `{n}`, `{n,}`, `{n,m}`. `None` when the brace
/// starts no quantifier.
fn quantifier_end(chars: &[char], at: usize) -> Option<usize> {
    let mut end = at + 1;
    let mut digits = 0;
    while chars.get(end).is_some_and(char::is_ascii_digit) {
        end += 1;
        digits += 1;
    }
    if digits == 0 {
        return None;
    }
    if chars.get(end) == Some(&'}') {
        return Some(end);
    }
    if chars.get(end) != Some(&',') {
        return None;
    }
    end += 1;
    while chars.get(end).is_some_and(char::is_ascii_digit) {
        end += 1;
    }
    (chars.get(end) == Some(&'}')).then_some(end)
}

fn find_from(chars: &[char], from: usize, wanted: char) -> Option<usize> {
    (from..chars.len()).find(|at| chars[*at] == wanted)
}

fn unsupported(pattern: &str) -> Error {
    Error::unsupported("regular expression", pattern)
}

/// Writes the escape at `at` (`\` and what follows) ; gives where the pattern goes on. `in_class` : inside `[…]`.
fn escape(chars: &[char], at: usize, flags: &Flags, out: &mut String, in_class: bool, pattern: &str) -> Result<usize> {
    let Some(&next) = chars.get(at + 1) else {
        return Err(Error::location(51091, "Regular expression is invalid: \\ at end of pattern"));
    };
    let mut end = at + 2;
    match next {
        'd' => out.push_str(if in_class { "0-9" } else { "[0-9]" }),
        'D' => out.push_str(if in_class { return Err(unsupported(pattern)) } else { "[^0-9]" }),
        'w' => out.push_str(if in_class { "A-Za-z0-9_" } else { "[A-Za-z0-9_]" }),
        'W' => out.push_str(if in_class { return Err(unsupported(pattern)) } else { "[^A-Za-z0-9_]" }),
        's' => {
            if in_class {
                out.push_str(SPACE);
            } else {
                out.push_str(&format!("[{SPACE}]"));
            }
        }
        'S' => {
            if in_class {
                return Err(unsupported(pattern));
            }
            out.push_str(&format!("[^{SPACE}]"));
        }
        'b' if in_class => out.push_str(r"\x08"),
        'b' | 'B' => {
            out.push('\\');
            out.push(next);
        }
        'A' if !in_class => out.push_str(r"(?<![\s\S])"),
        'z' if !in_class => out.push_str(r"(?![\s\S])"),
        'Z' if !in_class => out.push_str(r"(?=\n?(?![\s\S]))"),
        'n' | 'r' | 't' | 'f' | 'v' => {
            out.push('\\');
            out.push(next);
        }
        'e' => out.push_str(r"\x1B"),
        'a' => out.push_str(r"\x07"),
        '0' => {
            // `\0`, `\012` : octal.
            let mut value = 0_u32;
            let mut count = 0;
            while count < 2 && chars.get(end).is_some_and(|digit| ('0'..='7').contains(digit)) {
                value = value * 8 + chars[end].to_digit(8).unwrap_or(0);
                end += 1;
                count += 1;
            }
            out.push_str(&format!(r"\u{{{value:x}}}"));
        }
        '1'..='9' => {
            if in_class {
                return Err(unsupported(pattern));
            }
            // A back reference.
            out.push('\\');
            out.push(next);
            while chars.get(end).is_some_and(char::is_ascii_digit) {
                out.push(chars[end]);
                end += 1;
            }
        }
        'x' => {
            if chars.get(end) == Some(&'{') {
                let close = find_from(chars, end, '}').ok_or_else(|| unsupported(pattern))?;
                let hex: String = chars[end + 1..close].iter().collect();
                u32::from_str_radix(&hex, 16).map_err(|_| unsupported(pattern))?;
                out.push_str(&format!(r"\u{{{hex}}}"));
                end = close + 1;
            } else {
                let mut hex = String::new();
                while hex.len() < 2 && chars.get(end).is_some_and(char::is_ascii_hexdigit) {
                    hex.push(chars[end]);
                    end += 1;
                }
                let value = if hex.is_empty() { 0 } else { u32::from_str_radix(&hex, 16).unwrap_or(0) };
                out.push_str(&format!(r"\u{{{value:x}}}"));
            }
        }
        'c' => {
            let Some(control) = chars.get(end).filter(|control| control.is_ascii_alphabetic()) else {
                return Err(unsupported(pattern));
            };
            out.push_str(&format!(r"\c{control}"));
            end += 1;
        }
        'p' | 'P' => {
            // A Unicode property : a category is the same in both with the flag `u`, a script is `Script=…` in
            // ECMAScript.
            let (name, after) = match chars.get(end) {
                Some('{') => {
                    let close = find_from(chars, end, '}').ok_or_else(|| unsupported(pattern))?;
                    (chars[end + 1..close].iter().collect::<String>(), close + 1)
                }
                Some(letter) if letter.is_ascii_alphabetic() => (letter.to_string(), end + 1),
                _ => return Err(unsupported(pattern)),
            };
            let (negated, name) = match name.strip_prefix('^') {
                Some(name) => (next == 'p', name.to_owned()),
                None => (next == 'P', name),
            };
            let property = property(&name).ok_or_else(|| unsupported(pattern))?;
            out.push('\\');
            out.push(if negated { 'P' } else { 'p' });
            out.push_str(&format!("{{{property}}}"));
            end = after;
        }
        'Q' => {
            // `\Q…\E` : what is between is taken as it is.
            let mut cursor = end;
            while cursor < chars.len() {
                if chars[cursor] == '\\' && chars.get(cursor + 1) == Some(&'E') {
                    cursor += 2;
                    break;
                }
                push_literal(out, chars[cursor], in_class);
                cursor += 1;
            }
            end = cursor;
        }
        'E' => {}
        'k' | 'g'
            if matches!(chars.get(end), Some('<' | '{' | '\''))
                || (next == 'g' && chars.get(end).is_some_and(char::is_ascii_digit)) =>
        {
            // A back reference by name (`\k<n>`, `\k{n}`, `\k'n'`, `\g{n}`) or by number (`\g1`, `\g{1}`).
            let (name, after) = match chars.get(end) {
                Some(open @ ('<' | '{' | '\'')) => {
                    let close = match open {
                        '<' => '>',
                        '{' => '}',
                        _ => '\'',
                    };
                    let close = find_from(chars, end + 1, close).ok_or_else(|| unsupported(pattern))?;
                    (chars[end + 1..close].iter().collect::<String>(), close + 1)
                }
                _ => {
                    let mut cursor = end;
                    while chars.get(cursor).is_some_and(char::is_ascii_digit) {
                        cursor += 1;
                    }
                    (chars[end..cursor].iter().collect::<String>(), cursor)
                }
            };
            if in_class || name.is_empty() || name.starts_with(['-', '+']) {
                return Err(unsupported(pattern));
            }
            if name.chars().all(|character| character.is_ascii_digit()) {
                out.push_str(&format!("(?:\\{name})"));
            } else {
                out.push_str(&format!("\\k<{name}>"));
            }
            end = after;
        }
        'K' | 'G' | 'R' | 'X' | 'C' | 'h' | 'H' | 'V' | 'N' | 'g' | 'k' | 'o' => return Err(unsupported(pattern)),
        other if other.is_ascii_alphanumeric() => return Err(unsupported(pattern)),
        other => push_literal(out, other, in_class),
    }
    let _ = flags;
    Ok(end)
}

/// A Unicode property of PCRE as ECMAScript writes it (with the flag `u`) : `None` when it has none.
fn property(name: &str) -> Option<String> {
    let compiles = |property: &str| {
        regress::Regex::with_flags(
            &format!("\\p{{{property}}}"),
            regress::Flags { unicode: true, ..Default::default() },
        )
        .is_ok()
    };
    if compiles(name) {
        return Some(name.to_owned());
    }
    let script = format!("Script={name}");
    compiles(&script).then_some(script)
}

/// PCRE2's refusals of a pattern, with its texts : what MongoDB says of a pattern it can not compile (51091).
#[allow(clippy::too_many_lines)]
fn pcre_check(pattern: &str, extended: bool) -> Result<()> {
    fn invalid<T>(text: &str) -> Result<T> {
        Err(Error::location(51091, format!("Regular expression is invalid: {text}")))
    }
    /// A group open : whether it is a lookbehind, and whether something in it repeats without end.
    struct Frame {
        lookbehind: bool,
        unbounded: bool,
    }
    let chars: Vec<char> = pattern.chars().collect();
    let mut frames: Vec<Frame> = Vec::new();
    let mut names: Vec<String> = Vec::new();
    let mut groups = 0_usize;
    let mut numbered: Vec<usize> = Vec::new();
    let mut named: Vec<String> = Vec::new();
    let mut repeatable = false;
    let mut at = 0;
    let unbound = |frames: &mut Vec<Frame>| frames.iter_mut().for_each(|frame| frame.unbounded = true);
    while at < chars.len() {
        let current = chars[at];
        match current {
            '\\' => {
                let Some(&next) = chars.get(at + 1) else { return invalid("\\ at end of pattern") };
                at += 2;
                match next {
                    'c' if at >= chars.len() => return invalid("\\c at end of pattern"),
                    'Q' => {
                        while at < chars.len() && !(chars[at] == '\\' && chars.get(at + 1) == Some(&'E')) {
                            at += 1;
                        }
                        at = (at + 2).min(chars.len());
                    }
                    '1'..='9' => {
                        let mut number = next.to_digit(10).unwrap_or(0) as usize;
                        while let Some(digit) = chars.get(at).and_then(|digit| digit.to_digit(10)) {
                            number = number * 10 + digit as usize;
                            at += 1;
                        }
                        numbered.push(number);
                    }
                    'k' | 'g' if matches!(chars.get(at), Some('<' | '{' | '\'')) => {
                        let close = match chars[at] {
                            '<' => '>',
                            '{' => '}',
                            _ => '\'',
                        };
                        let end = find_from(&chars, at + 1, close).unwrap_or(chars.len());
                        let name: String = chars[at + 1..end].iter().collect();
                        if name
                            .chars()
                            .all(|character| character.is_ascii_digit() || character == '-' || character == '+')
                        {
                            numbered.push(name.trim_start_matches(['-', '+']).parse().unwrap_or(0));
                        } else {
                            named.push(name);
                        }
                        at = end + 1;
                    }
                    'p' | 'P' => {
                        let name = match chars.get(at) {
                            Some('{') => {
                                let end = find_from(&chars, at, '}').unwrap_or(chars.len());
                                let name: String = chars[at + 1..end.min(chars.len())].iter().collect();
                                at = end + 1;
                                name
                            }
                            Some(letter) => {
                                at += 1;
                                letter.to_string()
                            }
                            None => String::new(),
                        };
                        if property(name.trim_start_matches('^')).is_none()
                            && !matches!(name.as_str(), "Any" | "L&" | "Xan" | "Xps" | "Xsp" | "Xwd" | "Xuc")
                        {
                            return invalid("unknown property after \\P or \\p");
                        }
                    }
                    _ => {}
                }
                repeatable = true;
                continue;
            }
            '[' => {
                let mut cursor = at + 1;
                if chars.get(cursor) == Some(&'^') {
                    cursor += 1;
                }
                // A `]` first is a character.
                if chars.get(cursor) == Some(&']') {
                    cursor += 1;
                }
                let mut previous: Option<char> = None;
                loop {
                    let Some(&inner) = chars.get(cursor) else {
                        return invalid("missing terminating ] for character class");
                    };
                    match inner {
                        ']' => break,
                        '[' if chars.get(cursor + 1) == Some(&':') => {
                            let end = (cursor + 2..chars.len().saturating_sub(1))
                                .find(|end| chars[*end] == ':' && chars[*end + 1] == ']');
                            let Some(end) = end else {
                                previous = Some('[');
                                cursor += 1;
                                continue;
                            };
                            let name: String = chars[cursor + 2..end].iter().collect();
                            const POSIX: &[&str] = &[
                                "alpha", "digit", "alnum", "upper", "lower", "space", "blank", "punct", "xdigit",
                                "word", "cntrl", "print", "graph", "ascii",
                            ];
                            if !POSIX.contains(&name.trim_start_matches('^')) {
                                return invalid("unknown POSIX class name");
                            }
                            previous = None;
                            cursor = end + 2;
                        }
                        '\\' => {
                            previous =
                                chars.get(cursor + 1).copied().filter(|escaped| !escaped.is_ascii_alphanumeric());
                            cursor += 2;
                        }
                        '-' if previous.is_some() && chars.get(cursor + 1).is_some_and(|end| *end != ']') => {
                            let start = previous.unwrap_or_default();
                            let (end, width) = match chars.get(cursor + 1) {
                                Some('\\') => (
                                    chars.get(cursor + 2).copied().filter(|escaped| !escaped.is_ascii_alphanumeric()),
                                    2,
                                ),
                                Some('[') => (None, 0),
                                other => (other.copied(), 1),
                            };
                            if let Some(end) = end
                                && end < start
                            {
                                return invalid("range out of order in character class");
                            }
                            previous = None;
                            cursor += 1 + width;
                        }
                        other => {
                            previous = Some(other);
                            cursor += 1;
                        }
                    }
                }
                at = cursor + 1;
                repeatable = true;
                continue;
            }
            '(' => {
                let mut frame = Frame { lookbehind: false, unbounded: false };
                if chars.get(at + 1) == Some(&'?') {
                    match chars.get(at + 2) {
                        Some('#') => {
                            let Some(end) = find_from(&chars, at + 3, ')') else {
                                return invalid("missing ) after (?# comment");
                            };
                            at = end + 1;
                            continue;
                        }
                        Some(':' | '=' | '!' | '>' | '|') => at += 3,
                        Some('<') if matches!(chars.get(at + 3), Some('=' | '!')) => {
                            frame.lookbehind = true;
                            at += 4;
                        }
                        Some('<' | '\'') | Some('P')
                            if chars.get(at + 2) != Some(&'P') || chars.get(at + 3) == Some(&'<') =>
                        {
                            let start = if chars.get(at + 2) == Some(&'P') { at + 4 } else { at + 3 };
                            let close = if chars.get(at + 2) == Some(&'\'') { '\'' } else { '>' };
                            let end = find_from(&chars, start, close).unwrap_or(chars.len());
                            let name: String = chars[start..end].iter().collect();
                            if name.chars().next().is_some_and(|first| first.is_ascii_digit()) {
                                return invalid("subpattern name must start with a non-digit");
                            }
                            if names.contains(&name) {
                                return invalid("two named subpatterns have the same name (PCRE2_DUPNAMES not set)");
                            }
                            names.push(name);
                            groups += 1;
                            at = end + 1;
                        }
                        Some('P') if chars.get(at + 3) == Some(&'=') => {
                            let end = find_from(&chars, at + 4, ')').unwrap_or(chars.len());
                            named.push(chars[at + 4..end].iter().collect());
                            at = end + 1;
                            repeatable = true;
                            continue;
                        }
                        // A recursion or a callout (`(?R)`, `(?1)`, `(?&name)`, `(?P>name)`, `(?C)`) : an item, which
                        // the translation refuses.
                        Some('R' | '&' | 'C' | '0'..='9' | '+') => {
                            at = find_from(&chars, at + 2, ')').map_or(chars.len(), |end| end + 1);
                            repeatable = true;
                            continue;
                        }
                        Some('-') if chars.get(at + 3).is_some_and(char::is_ascii_digit) => {
                            at = find_from(&chars, at + 2, ')').map_or(chars.len(), |end| end + 1);
                            repeatable = true;
                            continue;
                        }
                        Some('P') if chars.get(at + 3) == Some(&'>') => {
                            at = find_from(&chars, at + 2, ')').map_or(chars.len(), |end| end + 1);
                            repeatable = true;
                            continue;
                        }
                        // A condition (`(?(1)a|b)`) : a group, which the translation refuses.
                        Some('(') => at += 2,
                        Some(option) if option.is_ascii_alphabetic() || *option == '-' || *option == '^' => {
                            let mut end = at + 2;
                            while chars.get(end).is_some_and(|option| "imnsxUJ-^".contains(*option)) {
                                end += 1;
                            }
                            match chars.get(end) {
                                Some(')') => {
                                    at = end + 1;
                                    repeatable = false;
                                    continue;
                                }
                                Some(':') => at = end + 1,
                                _ => return invalid("unrecognized character after (? or (?-"),
                            }
                        }
                        _ => return invalid("unrecognized character after (? or (?-"),
                    }
                } else if chars.get(at + 1) == Some(&'*') {
                    // A verb of PCRE (`(*UTF)`…) : left to the translation.
                    at += 1;
                } else {
                    groups += 1;
                    at += 1;
                }
                frames.push(frame);
                repeatable = false;
                continue;
            }
            ')' => {
                let Some(frame) = frames.pop() else { return invalid("unmatched closing parenthesis") };
                if frame.lookbehind && frame.unbounded {
                    return invalid("lookbehind assertion is not fixed length");
                }
                if frame.unbounded {
                    unbound(&mut frames);
                }
                repeatable = !frame.lookbehind;
            }
            '|' => repeatable = false,
            '*' | '+' | '?' => {
                if !repeatable {
                    return invalid("quantifier does not follow a repeatable item");
                }
                if current != '?' {
                    unbound(&mut frames);
                } else if let Some(frame) = frames.last_mut() {
                    // `a?` has two lengths : a lookbehind refuses it as it refuses `a*`.
                    frame.unbounded |= frame.lookbehind;
                }
                if matches!(chars.get(at + 1), Some('?' | '+')) {
                    at += 1;
                }
                repeatable = false;
            }
            '{' => {
                if let Some(end) = quantifier_end(&chars, at) {
                    let inside: String = chars[at + 1..end].iter().collect();
                    let (low, high) =
                        inside.split_once(',').map_or((inside.as_str(), Some(inside.as_str())), |(low, high)| {
                            (low, (!high.is_empty()).then_some(high))
                        });
                    let number = |text: &str| text.parse::<u64>().unwrap_or(u64::MAX);
                    if number(low) > 65_535 || high.is_some_and(|high| number(high) > 65_535) {
                        return invalid("number too big in {} quantifier");
                    }
                    if high.is_some_and(|high| number(high) < number(low)) {
                        return invalid("numbers out of order in {} quantifier");
                    }
                    if !repeatable {
                        return invalid("quantifier does not follow a repeatable item");
                    }
                    if high.is_none_or(|high| high != low) {
                        unbound(&mut frames);
                    }
                    at = end + 1;
                    if matches!(chars.get(at), Some('?' | '+')) {
                        at += 1;
                    }
                    repeatable = false;
                    continue;
                }
                repeatable = true;
            }
            ' ' | '\t' | '\n' | '\r' | '\x0B' | '\x0C' if extended => {}
            '#' if extended => {
                while at < chars.len() && chars[at] != '\n' {
                    at += 1;
                }
            }
            _ => repeatable = true,
        }
        at += 1;
    }
    if !frames.is_empty() {
        return invalid("missing closing parenthesis");
    }
    if numbered.iter().any(|number| *number > groups) || named.iter().any(|name| !names.contains(name)) {
        return invalid("reference to non-existent subpattern");
    }
    Ok(())
}

/// A character taken as itself.
fn push_literal(out: &mut String, character: char, in_class: bool) {
    let special: &[char] = if in_class {
        &['\\', ']', '[', '^', '-']
    } else {
        &['\\', '^', '$', '.', '|', '?', '*', '+', '(', ')', '[', ']', '{', '}', '/']
    };
    if special.contains(&character) {
        out.push('\\');
    }
    out.push(character);
}

/// Writes the class at `at` (`[…]`) ; gives where the pattern goes on.
fn class(chars: &[char], at: usize, flags: &Flags, out: &mut String, pattern: &str) -> Result<usize> {
    let mut cursor = at + 1;
    out.push('[');
    if chars.get(cursor) == Some(&'^') {
        out.push('^');
        cursor += 1;
    }
    // A `]` first is a character in PCRE.
    if chars.get(cursor) == Some(&']') {
        out.push_str(r"\]");
        cursor += 1;
    }
    loop {
        let Some(&current) = chars.get(cursor) else {
            return Err(Error::location(
                51091,
                "Regular expression is invalid: missing terminating ] for character class",
            ));
        };
        match current {
            ']' => {
                out.push(']');
                return Ok(cursor + 1);
            }
            '\\' => cursor = escape(chars, cursor, flags, out, true, pattern)?,
            '[' if chars.get(cursor + 1) == Some(&':') => {
                let close = (cursor + 2..chars.len().saturating_sub(1))
                    .find(|end| chars[*end] == ':' && chars[*end + 1] == ']')
                    .ok_or_else(|| unsupported(pattern))?;
                let name: String = chars[cursor + 2..close].iter().collect();
                let (negated, name) = match name.strip_prefix('^') {
                    Some(name) => (true, name.to_owned()),
                    None => (false, name),
                };
                if negated {
                    return Err(unsupported(pattern));
                }
                out.push_str(match name.as_str() {
                    "alpha" => "A-Za-z",
                    "digit" => "0-9",
                    "alnum" => "A-Za-z0-9",
                    "upper" => "A-Z",
                    "lower" => "a-z",
                    "space" => SPACE,
                    "blank" => r" \t",
                    "punct" => r"!-\/:-@\[-`{-~",
                    "xdigit" => "0-9A-Fa-f",
                    "word" => "A-Za-z0-9_",
                    "cntrl" => r"\x00-\x1F\x7F",
                    "print" => r" -~",
                    "graph" => r"!-~",
                    _ => return Err(unsupported(pattern)),
                });
                cursor = close + 2;
            }
            '[' => {
                out.push_str(r"\[");
                cursor += 1;
            }
            other => {
                out.push(other);
                cursor += 1;
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::needless_pass_by_value, clippy::redundant_clone)]
mod tests {
    use super::*;

    fn matches(pattern: &str, options: &str, text: &str) -> bool {
        Regex::new(pattern, options).expect("a pattern").is_match(text)
    }

    #[test]
    fn a_pattern_pcre_refuses_is_refused_with_its_text() {
        // As MongoDB 8.0 answers each.
        for (pattern, text) in [
            ("(", "missing closing parenthesis"),
            ("a)", "unmatched closing parenthesis"),
            ("[a", "missing terminating ] for character class"),
            ("a**", "quantifier does not follow a repeatable item"),
            ("*a", "quantifier does not follow a repeatable item"),
            ("+", "quantifier does not follow a repeatable item"),
            ("?", "quantifier does not follow a repeatable item"),
            ("{2}", "quantifier does not follow a repeatable item"),
            ("a{2,1}", "numbers out of order in {} quantifier"),
            ("[z-a]", "range out of order in character class"),
            ("\\", "\\ at end of pattern"),
            ("(?<n>a)(?<n>b)", "two named subpatterns have the same name (PCRE2_DUPNAMES not set)"),
            ("(?<=a+)b", "lookbehind assertion is not fixed length"),
            ("\\k<x>", "reference to non-existent subpattern"),
            ("a{99999}", "number too big in {} quantifier"),
            ("(?P<1>a)", "subpattern name must start with a non-digit"),
            ("[[:bad:]]", "unknown POSIX class name"),
            ("\\p{Bad}", "unknown property after \\P or \\p"),
            ("(?z)", "unrecognized character after (? or (?-"),
            ("\\c", "\\c at end of pattern"),
            ("((a)", "missing closing parenthesis"),
            ("(a))", "unmatched closing parenthesis"),
            ("a|*", "quantifier does not follow a repeatable item"),
            ("[]", "missing terminating ] for character class"),
            ("[^]", "missing terminating ] for character class"),
            ("\\8", "reference to non-existent subpattern"),
            ("(?#unterminated", "missing ) after (?# comment"),
        ] {
            let error = Regex::new(pattern, "").expect_err(pattern);
            assert_eq!(error.code(), Some(51091), "{pattern}");
            assert_eq!(error.to_string(), format!("Regular expression is invalid: {text}"), "{pattern}");
        }
        // What PCRE takes.
        for pattern in [
            "x{1",
            "a*?",
            "a{2}",
            "(?i)abc",
            "(?:a|b)+",
            "(?<n>a)\\k<n>",
            "(a)\\1",
            "[a-z]",
            "[]a]",
            "\\p{L}+",
            "\\p{Greek}",
            "(?<=ab|c)d",
            "a(?#note)b",
        ] {
            assert!(Regex::new(pattern, "").is_ok(), "{pattern}");
        }
        assert!(Regex::new("\\p{Greek}+", "").expect("a pattern").is_match("αβγ"));
        assert!(!Regex::new("^\\p{Greek}+$", "").expect("a pattern").is_match("abc"));
    }

    #[test]
    fn the_end_of_the_text_is_pcre_s_end() {
        assert!(matches("abc$", "", "abc"));
        assert!(matches("abc$", "", "abc\n"), "PCRE's $ matches before a newline at the end");
        assert!(!matches("abc$", "", "abc\nx"));
        assert!(matches("abc$", "m", "abc\nx"));
        assert!(matches("^x", "m", "abc\nx"));
        assert!(!matches("^x", "", "abc\nx"));
        assert!(!matches("^x", "m", "abc\rx"), "only \\n ends a line in PCRE");
        assert!(matches(r"abc\z", "", "abc"));
        assert!(!matches(r"abc\z", "", "abc\n"));
        assert!(matches(r"abc\Z", "", "abc\n"));
        assert!(matches(r"\Aabc", "m", "abc"));
        assert!(!matches(r"\Aabc", "m", "x\nabc"));
    }

    #[test]
    fn the_dot_and_spaces_are_pcre_s() {
        assert!(!matches("a.b", "", "a\nb"));
        assert!(matches("a.b", "", "a\rb"), "PCRE's dot matches \\r");
        assert!(matches("a.b", "s", "a\nb"));
        assert!(!matches(r"a\sb", "", "a\u{a0}b"), "PCRE's \\s is ASCII");
        assert!(matches(r"a\sb", "", "a\tb"));
        assert!(matches(r"[\s]", "", " "));
    }

    #[test]
    fn options_and_case() {
        assert!(matches("ABC", "i", "xabcx"));
        assert!(matches("(?i)ABC", "", "abc"));
        assert!(matches("a b c # comment", "x", "abc"));
        assert!(matches("ÉCOLE", "i", "école"));
        assert_eq!(Regex::new("a", "q").map_err(|error| error.code()).err(), Some(Some(51108)));
    }

    #[test]
    fn escapes_classes_and_groups() {
        assert!(matches(r"^\d{3}-\w+$", "", "123-abc_9"));
        assert!(matches(r"[[:alpha:]]+", "", "abc"));
        assert!(matches(r"(?P<word>ab)(?P=word)", "", "abab"));
        assert!(matches(r"\Qa.b\E", "", "a.b"));
        assert!(!matches(r"\Qa.b\E", "", "axb"));
        assert!(matches(r"a{", "", "a{"), "a brace which starts no quantifier is a character");
        assert!(matches(r"x\x41", "", "xA"));
        assert!(matches(r"x\x{263A}", "", "x☺"));
        assert!(matches(r"[]a]", "", "]"));
        assert!(matches(r"\/", "", "/"));
        assert!(matches(r"\.\*", "", ".*"));
    }

    #[test]
    fn what_has_no_equal_is_refused() {
        for pattern in [r"a*+", r"(?>a)", r"a\Kb", r"(?(1)a|b)", r"(?R)"] {
            assert!(matches!(Regex::new(pattern, ""), Err(Error::Unsupported { .. })), "{pattern}");
        }
        assert!(Regex::new("(", "").is_err());
    }
}
