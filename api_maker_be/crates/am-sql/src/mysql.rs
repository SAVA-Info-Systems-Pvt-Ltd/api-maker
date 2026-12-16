//! Values written into the text of a statement, the way the MySQL driver of Node.js writes them.
//!
//! `mysql2` sends a query with values as one text : every `?` is replaced by its value, escaped (`sql-escaper`).
//! What the server gets is that text, so the same text is made here : a statement behaves exactly as it does
//! with the Node.js backend, whatever the server makes of a value (a number compared with a text column, a date
//! without a time zone, `true` for a column of numbers).

use am_value::js::number::number_to_string;
use am_value::js::value::{as_number, to_text};
use bson::{Bson, Document};

/// The words which end the list of assignments after `SET`.
const SET_CLAUSE_TERMINATORS: [&str; 14] = [
    "where",
    "order",
    "group",
    "having",
    "limit",
    "union",
    "returning",
    "into",
    "for",
    "lock",
    "offset",
    "window",
    "procedure",
    "on",
];

/// A statement with its values written into it (`SqlString.format`). `to_local` gives the local time of a
/// date, as the milliseconds it would be if it were UTC : dates are written in the time zone of the process.
#[must_use]
pub fn format(sql: &str, values: &[Bson], to_local: impl Fn(i64) -> i64 + Copy) -> String {
    let bytes = sql.as_bytes();
    let mut set_end: Option<Option<usize>> = None; // not looked for yet / none / where the last `SET` ends
    let mut next_set_end: Option<usize> = None;
    let mut out = String::with_capacity(sql.len() + values.len() * 8);
    let mut copied = 0;
    let mut used = 0;
    let mut at = next_placeholder(bytes, 0);

    while let (Some(position), Some(value)) = (at, values.get(used)) {
        let mut end = position + 1;
        while bytes.get(end) == Some(&b'?') {
            end += 1;
        }
        let length = end - position;
        if length > 2 {
            at = next_placeholder(bytes, end);
            continue;
        }
        let written = if length == 2 {
            escape_id(value)
        } else if let Some(number) = as_number(value) {
            number_to_string(number)
        } else if let Bson::Document(object) = value {
            // An object after a word or a comma can be the assignments of `SET` : `SET ?` with `{ a: 1 }`.
            let mut before = position;
            while before > copied && is_whitespace(bytes[before - 1]) {
                before -= 1;
            }
            let previous = if before > copied { bytes[before - 1] | 32 } else { 0 };
            if !previous.is_ascii_lowercase() && previous != b',' {
                escape(value, true, to_local)
            } else {
                if set_end.is_none() {
                    let first = find_set(bytes, 0);
                    set_end = Some(first);
                    next_set_end = first.and_then(|first| find_set(bytes, first));
                }
                while let Some(next) = next_set_end.filter(|next| *next <= position) {
                    set_end = Some(Some(next));
                    next_set_end = find_set(bytes, next);
                }
                match set_end.flatten() {
                    Some(set) if set <= position && is_in_assignments(bytes, set, position) => {
                        assignments(object, to_local)
                    }
                    _ => escape(value, true, to_local),
                }
            }
        } else if matches!(value, Bson::Null | Bson::Undefined | Bson::Boolean(_) | Bson::String(_)) {
            escape(value, false, to_local)
        } else {
            escape(value, true, to_local)
        };
        out.push_str(&sql[copied..position]);
        out.push_str(&written);
        copied = end;
        used += 1;
        at = next_placeholder(bytes, end);
    }
    if copied == 0 {
        return sql.to_owned();
    }
    out.push_str(&sql[copied..]);
    out
}

/// A value as SQL (`SqlString.escape`).
fn escape(value: &Bson, stringify_objects: bool, to_local: impl Fn(i64) -> i64 + Copy) -> String {
    match value {
        Bson::Null | Bson::Undefined => "NULL".to_owned(),
        Bson::Boolean(flag) => flag.to_string(),
        Bson::String(text) => escape_text(text),
        Bson::DateTime(date) => date_text(date.timestamp_millis(), to_local),
        Bson::Array(items) => list(items, to_local),
        Bson::Binary(binary) => {
            format!("X'{}'", hex::encode(&binary.bytes))
        }
        Bson::Document(object) if !stringify_objects => assignments(object, to_local),
        other => match as_number(other) {
            Some(number) => number_to_string(number),
            None => escape_text(&to_text(other)),
        },
    }
}

/// `'text'`, with what could end the text or confuse the server written as escapes.
fn escape_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('\'');
    for letter in text.chars() {
        match letter {
            '\0' => out.push_str("\\0"),
            '\u{8}' => out.push_str("\\b"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\u{1a}' => out.push_str("\\Z"),
            '"' => out.push_str("\\\""),
            '\'' => out.push_str("\\'"),
            '\\' => out.push_str("\\\\"),
            other => out.push(other),
        }
    }
    out.push('\'');
    out
}

/// A date as `'2024-02-29 10:20:30.123'`, in the time zone of the process.
fn date_text(millis: i64, to_local: impl Fn(i64) -> i64) -> String {
    let local = to_local(millis);
    let days = local.div_euclid(86_400_000);
    let of_day = local.rem_euclid(86_400_000);
    let (year, month, day) = civil_from_days(days);
    format!(
        "'{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}.{:03}'",
        of_day / 3_600_000,
        of_day / 60_000 % 60,
        of_day / 1000 % 60,
        of_day % 1000,
    )
}

/// The day of the proleptic Gregorian calendar a number of days after 1970-01-01 is (Howard Hinnant's
/// `civil_from_days`).
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_from_march = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_from_march + 2) / 5 + 1;
    let month = if month_from_march < 10 { month_from_march + 3 } else { month_from_march - 9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// The values of a list, separated by commas. A list in the list stands in brackets : the rows of an `INSERT`.
fn list(items: &[Bson], to_local: impl Fn(i64) -> i64 + Copy) -> String {
    let mut sql = String::new();
    for (index, item) in items.iter().enumerate() {
        if index > 0 {
            sql.push_str(", ");
        }
        match item {
            Bson::Array(row) => {
                sql.push('(');
                sql.push_str(&list(row, to_local));
                sql.push(')');
            }
            other => sql.push_str(&escape(other, true, to_local)),
        }
    }
    sql
}

/// An object as assignments : `` `a` = 1, `b` = 'x' `` (`objectToValues`).
fn assignments(object: &Document, to_local: impl Fn(i64) -> i64 + Copy) -> String {
    let mut sql = String::new();
    for (key, value) in object {
        if !sql.is_empty() {
            sql.push_str(", ");
        }
        sql.push_str(&escape_id(&Bson::String(key.clone())));
        sql.push_str(" = ");
        sql.push_str(&escape(value, true, to_local));
    }
    sql
}

/// A name in backticks (`escapeId`) : every part between dots, unless the name holds the JSON operator `->`.
fn escape_id(value: &Bson) -> String {
    if let Bson::Array(names) = value {
        return names.iter().map(escape_id).collect::<Vec<_>>().join(", ");
    }
    let name = to_text(value);
    if name.contains("->") {
        return format!("`{}`", name.replace('`', "``"));
    }
    format!("`{}`", name.replace('`', "``").replace('.', "`.`"))
}

fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

fn is_whitespace(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\r')
}

/// Whether a word stands at a position, in any case, as a word of its own.
fn matches_word(sql: &[u8], position: usize, word: &str) -> bool {
    let end = position + word.len();
    sql.len() >= end
        && sql[position..end].iter().zip(word.bytes()).all(|(letter, wanted)| letter | 32 == wanted)
        && (position == 0 || !is_word(sql[position - 1]))
        && (end >= sql.len() || !is_word(sql[end]))
}

/// Where what starts at a position ends, when it is a text, a quoted name or a comment : a `?` in those is no
/// placeholder.
fn skip_context(sql: &[u8], position: usize) -> Option<usize> {
    let next = sql.get(position + 1).copied();
    match sql[position] {
        b'\'' => {
            let mut cursor = position + 1;
            while cursor < sql.len() {
                match sql[cursor] {
                    b'\\' => cursor += 1,
                    b'\'' => return Some(cursor + 1),
                    _ => {}
                }
                cursor += 1;
            }
            Some(sql.len())
        }
        b'`' => {
            let mut cursor = position + 1;
            while cursor < sql.len() {
                if sql[cursor] == b'`' {
                    if sql.get(cursor + 1) == Some(&b'`') {
                        cursor += 1;
                    } else {
                        return Some(cursor + 1);
                    }
                }
                cursor += 1;
            }
            Some(sql.len())
        }
        b'-' if next == Some(b'-') => {
            // `-- ` starts a comment only before a space or the end.
            match sql.get(position + 2) {
                Some(after) if *after > b' ' => None,
                _ => {
                    let from = (position + 2).min(sql.len());
                    Some(sql[from..].iter().position(|byte| *byte == b'\n').map_or(sql.len(), |at| from + at + 1))
                }
            }
        }
        b'/' if next == Some(b'*') => {
            // `/*! ... */` and `/*+ ... */` are read by the server.
            if matches!(sql.get(position + 2), Some(b'!' | b'+')) {
                return None;
            }
            let from = (position + 2).min(sql.len());
            Some(sql[from..].windows(2).position(|pair| pair == b"*/").map_or(sql.len(), |at| from + at + 2))
        }
        _ => None,
    }
}

fn starts_context(byte: u8) -> bool {
    matches!(byte, b'\'' | b'`' | b'-' | b'/')
}

fn next_placeholder(sql: &[u8], start: usize) -> Option<usize> {
    let mut position = start;
    while position < sql.len() {
        let byte = sql[position];
        if byte == b'?' {
            return Some(position);
        }
        if starts_context(byte)
            && let Some(end) = skip_context(sql, position)
        {
            position = end;
            continue;
        }
        position += 1;
    }
    None
}

/// Where the next `SET` (or `KEY UPDATE`) ends.
fn find_set(sql: &[u8], start: usize) -> Option<usize> {
    let mut position = start;
    while position < sql.len() {
        let byte = sql[position];
        if starts_context(byte)
            && let Some(end) = skip_context(sql, position)
        {
            position = end;
            continue;
        }
        let lower = byte | 32;
        if lower == b's' && matches_word(sql, position, "set") {
            return Some(position + 3);
        }
        if lower == b'k' && matches_word(sql, position, "key") {
            let mut cursor = position + 3;
            while cursor < sql.len() && is_whitespace(sql[cursor]) {
                cursor += 1;
            }
            if matches_word(sql, cursor, "update") {
                return Some(cursor + 6);
            }
        }
        position += 1;
    }
    None
}

/// Whether a placeholder stands where an assignment of the list after `SET` is expected : right after `SET`,
/// or after a comma of the list.
fn is_in_assignments(sql: &[u8], set_end: usize, placeholder: usize) -> bool {
    let mut depth: i32 = 0;
    let mut saw_content = false;
    let mut last_was_comma = false;
    let mut at = set_end;
    while at < placeholder {
        let byte = sql[at];
        if starts_context(byte)
            && let Some(end) = skip_context(sql, at)
        {
            at = end;
            saw_content = true;
            last_was_comma = false;
            continue;
        }
        if is_whitespace(byte) {
            at += 1;
            continue;
        }
        if byte == b'(' || byte == b')' {
            depth += if byte == b'(' { 1 } else { -1 };
            if depth < 0 {
                return false;
            }
            saw_content = true;
            last_was_comma = false;
            at += 1;
            continue;
        }
        if is_word(byte) {
            if depth == 0
                && !byte.is_ascii_digit()
                && SET_CLAUSE_TERMINATORS.iter().any(|word| matches_word(sql, at, word))
            {
                return false;
            }
            at += 1;
            while at < placeholder && is_word(sql[at]) {
                at += 1;
            }
            saw_content = true;
            last_was_comma = false;
            continue;
        }
        if depth == 0 {
            if byte == b';' {
                return false;
            }
            if byte == b',' {
                last_was_comma = true;
                saw_content = true;
                at += 1;
                continue;
            }
        }
        saw_content = true;
        last_was_comma = false;
        at += 1;
    }
    depth == 0 && (!saw_content || last_was_comma)
}

#[cfg(test)]
mod tests {
    use bson::bson;

    use super::*;

    fn utc(sql: &str, values: &[Bson]) -> String {
        format(sql, values, |millis| millis)
    }

    #[test]
    fn values_are_written_where_the_placeholders_are() {
        assert_eq!(
            utc(
                "SELECT * FROM `a` WHERE `b` = ? AND `c` IN (?, ?) AND `d` = ?",
                &[bson!("it's"), bson!(1), bson!(2.5), bson!(null)]
            ),
            "SELECT * FROM `a` WHERE `b` = 'it\\'s' AND `c` IN (1, 2.5) AND `d` = NULL"
        );
        assert_eq!(utc("SELECT ?, ?", &[bson!(true), Bson::Undefined]), "SELECT true, NULL");
        assert_eq!(utc("SELECT ?", &[bson!([1, "a", [2, 3]])]), "SELECT 1, 'a', (2, 3)");
        let date = Bson::DateTime(bson::DateTime::from_millis(1_577_934_245_678));
        assert_eq!(utc("SELECT ?", &[date]), "SELECT '2020-01-02 03:04:05.678'");
        // More values than placeholders, and the other way round.
        assert_eq!(utc("SELECT ?", &[bson!(1), bson!(2)]), "SELECT 1");
        assert_eq!(utc("SELECT ?, ?", &[bson!(1)]), "SELECT 1, ?");
        assert_eq!(utc("SELECT 1", &[bson!(1)]), "SELECT 1");
    }

    #[test]
    fn a_question_mark_in_a_text_a_name_or_a_comment_is_no_placeholder() {
        assert_eq!(
            utc("SELECT '?', `a?`, ? -- ?\n, ? /* ? */", &[bson!(1), bson!(2)]),
            "SELECT '?', `a?`, 1 -- ?\n, 2 /* ? */"
        );
        assert_eq!(utc("SELECT 'it\\'s ?', ?", &[bson!(1)]), "SELECT 'it\\'s ?', 1");
        assert_eq!(utc("SELECT ??, ???, ?", &[bson!("a.b"), bson!(1)]), "SELECT `a`.`b`, ???, 1");
    }

    #[test]
    fn an_object_is_assignments_after_set_and_a_text_elsewhere() {
        assert_eq!(
            utc("UPDATE `t` SET ? WHERE `id` = ?", &[bson!({ "a": 1, "b": "x" }), bson!(5)]),
            "UPDATE `t` SET `a` = 1, `b` = 'x' WHERE `id` = 5"
        );
        assert_eq!(
            utc("SELECT * FROM `t` WHERE `a` = ?", &[bson!({ "a": 1 })]),
            "SELECT * FROM `t` WHERE `a` = '[object Object]'"
        );
    }

    #[test]
    fn texts_are_escaped() {
        assert_eq!(escape_text("a\0b\tc\nd\re\u{1a}f\"g'h\\i\u{8}"), "'a\\0b\\tc\\nd\\re\\Zf\\\"g\\'h\\\\i\\b'");
        assert_eq!(escape_id(&bson!("a`b.c")), "`a``b`.`c`");
        assert_eq!(escape_id(&bson!("data->'$.x'")), "`data->'$.x'`");
        assert_eq!(escape_id(&bson!(["a", "b.c"])), "`a`, `b`.`c`");
    }
}
