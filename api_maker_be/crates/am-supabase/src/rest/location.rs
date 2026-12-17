//! Where PostgREST says the rows of an answer are, and its warning of a deprecated name, as PostgREST 16.7 writes them
//! (measured 17 Dec 2026) : `Content-Location` of a read, `Location` of a row a `POST` wrote with
//! `return=headers-only`, `Warning` when a filter, an order or a range names an embedded table by its name while the
//! `select` gives it an alias.

use std::fmt::Write as _;

/// `Content-Location` of a read of a table or a view : `/`, its name as it is, then the query string as PostgREST
/// writes it back (none when it is empty). Its parameters are decoded (`+` is a space), sorted by name, the values of
/// one name put together (`id=gt.1,lt.3`), and each name and value encoded again : letters, digits and `-_.~` as they
/// are, the rest as `%XX`. A byte which is no ASCII is taken as a character of its own and written in UTF-8, as
/// PostgREST does (`é`, sent as `%C3%A9`, comes back as `%C3%83%C2%A9`). `&` and `;` part the parameters.
#[must_use]
pub fn content_location(table: &str, raw_query: &str) -> String {
    let mut parameters = parameters_of(raw_query);
    parameters.sort_by(|a, b| a.0.cmp(&b.0));
    let mut written = String::new();
    let mut done = vec![false; parameters.len()];
    for at in 0..parameters.len() {
        if done[at] {
            continue;
        }
        let (name, value) = &parameters[at];
        if !written.is_empty() {
            written.push('&');
        }
        written.push_str(&written_back(name));
        written.push('=');
        written.push_str(&written_back(value));
        for later in at + 1..parameters.len() {
            if !done[later] && parameters[later].0 == *name {
                done[later] = true;
                written.push(',');
                written.push_str(&written_back(&parameters[later].1));
            }
        }
    }
    if written.is_empty() { format!("/{table}") } else { format!("/{table}?{written}") }
}

/// `Location` of the one row a `POST` wrote with `return=headers-only` : `/`, the table's name as it is, then
/// `<column>=eq.<value>` for each column of its primary key, each value in UTF-8, percent-encoded but for letters,
/// digits and `-_.~`.
#[must_use]
pub fn location(table: &str, key: &[(String, String)]) -> String {
    let filters: Vec<String> =
        key.iter().map(|(column, value)| format!("{column}=eq.{}", percent_encoded(value.as_bytes()))).collect();
    format!("/{table}?{}", filters.join("&"))
}

/// `Warning` of a request which names embedded tables by their names while the `select` gives them aliases : each
/// (name, alias) once, the names in descending order, as PostgREST 16.7 lists them. `None` when there is none.
#[must_use]
pub fn renamed_warning(renamed: &[(String, String)]) -> Option<String> {
    let mut pairs: Vec<&(String, String)> = renamed.iter().collect();
    if pairs.is_empty() {
        return None;
    }
    pairs.sort_by(|a, b| b.cmp(a));
    pairs.dedup();
    let listed: Vec<String> = pairs.iter().map(|(name, alias)| format!("`{name}` to `{alias}`")).collect();
    Some(format!(
        "299 PostgRESTv16.7 \"Embedded resource was referenced by relation name even though it has an alias. This is deprecated and will stop working in a future release. Update {} in query string filters, orders or limits.\"",
        listed.join(", ")
    ))
}

/// The parameters of a query string as PostgREST's library reads them (http-types' `parseQuery`) : parted by `&` and
/// `;`, a part without `=` has an empty value, an empty part before another one is a parameter of an empty name, the
/// last separator ends the string.
fn parameters_of(raw_query: &str) -> Vec<(Vec<u8>, Vec<u8>)> {
    let mut rest = raw_query.strip_prefix('?').unwrap_or(raw_query).as_bytes();
    let mut parameters = Vec::new();
    while !rest.is_empty() {
        let end = rest.iter().position(|byte| matches!(byte, b'&' | b';')).unwrap_or(rest.len());
        let (part, after) = rest.split_at(end);
        rest = after.get(1..).unwrap_or_default();
        let (name, value) = match part.iter().position(|byte| *byte == b'=') {
            Some(at) => (&part[..at], &part[at + 1..]),
            None => (part, &b""[..]),
        };
        parameters.push((decoded(name), decoded(value)));
    }
    parameters
}

/// Percent-decoding of a part of a query string : `+` is a space, a `%` which is no escape stays.
fn decoded(part: &[u8]) -> Vec<u8> {
    let hex = |byte: u8| char::from(byte).to_digit(16).and_then(|digit| u8::try_from(digit).ok());
    let mut out = Vec::with_capacity(part.len());
    let mut at = 0;
    while at < part.len() {
        match part[at] {
            b'+' => out.push(b' '),
            b'%' => {
                let high = part.get(at + 1).copied().and_then(hex);
                let low = part.get(at + 2).copied().and_then(hex);
                if let (Some(high), Some(low)) = (high, low) {
                    out.push(high * 16 + low);
                    at += 2;
                } else {
                    out.push(b'%');
                }
            }
            byte => out.push(byte),
        }
        at += 1;
    }
    out
}

/// Whether a byte is written as it is.
const fn unreserved(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~')
}

fn escape(out: &mut String, byte: u8) {
    let _ = write!(out, "%{byte:02X}");
}

/// A name or a value of `Content-Location` : a byte which is no ASCII as the character of that number, in UTF-8.
fn written_back(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len());
    for &byte in bytes {
        if unreserved(byte) {
            out.push(char::from(byte));
        } else if byte.is_ascii() {
            escape(&mut out, byte);
        } else {
            let mut utf8 = [0_u8; 2];
            for part in char::from(byte).encode_utf8(&mut utf8).as_bytes() {
                escape(&mut out, *part);
            }
        }
    }
    out
}

/// Bytes percent-encoded but for letters, digits and `-_.~`.
fn percent_encoded(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len());
    for &byte in bytes {
        if unreserved(byte) {
            out.push(char::from(byte));
        } else {
            escape(&mut out, byte);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each request asked of PostgREST 16.7, and its `Content-Location` (17 Dec 2026).
    #[test]
    fn a_read_says_where_its_rows_are_as_postgrest_says_it() {
        for (table, query, said) in [
            ("notes", "id=eq.1", "/notes?id=eq.1"),
            ("notes", "order=id&limit=1", "/notes?limit=1&order=id"),
            ("tasks", "select=estimate.sum()", "/tasks?select=estimate.sum%28%29"),
            ("tasks", "select=total:count()", "/tasks?select=total%3Acount%28%29"),
            ("projects", "select=meta->>score::int.sum()", "/projects?select=meta-%3E%3Escore%3A%3Aint.sum%28%29"),
            ("clients", "select=*,id.count()&order=id", "/clients?order=id&select=%2A%2Cid.count%28%29"),
            (
                "projects",
                "select=name,tasks!inner(estimate.sum())&tasks.done=is.true&order=id",
                "/projects?order=id&select=name%2Ctasks%21inner%28estimate.sum%28%29%29&tasks.done=is.true",
            ),
            (
                "tasks",
                "select=estimate.sum(),%20points.max()",
                "/tasks?select=estimate.sum%28%29%2C%20points.max%28%29",
            ),
            ("notes", "id=gt.1&id=lt.3", "/notes?id=gt.1,lt.3"),
            ("notes", "note=eq.a+b", "/notes?note=eq.a%20b"),
            ("notes", "note=eq.%C3%A9t%C3%A9", "/notes?note=eq.%C3%83%C2%A9t%C3%83%C2%A9"),
            ("notes", "note=eq.~x'y", "/notes?note=eq.~x%27y"),
            ("notes", "select", "/notes?select="),
            ("notes", "", "/notes"),
            ("notes", "&id=eq.1&", "/notes?=&id=eq.1"),
            ("notes", "note=eq.%41%2a", "/notes?note=eq.A%2A"),
            ("notes", "select=id&order=id&limit=1&offset=0", "/notes?limit=1&offset=0&order=id&select=id"),
            ("notes", "id=in.(1,2)", "/notes?id=in.%281%2C2%29"),
            ("notes", "note=like.*x*", "/notes?note=like.%2Ax%2A"),
            ("notes", "id=eq.1;note=eq.one", "/notes?id=eq.1&note=eq.one"),
            ("notes", "note=eq.a;b", "/notes?b=&note=eq.a"),
            ("odd name", "id=eq.5", "/odd name?id=eq.5"),
            (
                "tasks",
                "select=title,project:projects(name)&projects.name=eq.Rocket&order=id",
                "/tasks?order=id&projects.name=eq.Rocket&select=title%2Cproject%3Aprojects%28name%29",
            ),
        ] {
            assert_eq!(content_location(table, query), said, "{table}?{query}");
        }
    }

    /// What PostgREST 16.7 answered a `POST` of one row with `return=headers-only` (17 Dec 2026).
    #[test]
    fn a_written_row_is_located_by_its_key() {
        let key = |pairs: &[(&str, &str)]| -> Vec<(String, String)> {
            pairs.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect()
        };
        assert_eq!(location("items", &key(&[("id", "3")])), "/items?id=eq.3");
        assert_eq!(location("pairs", &key(&[("a", "10"), ("b", "20")])), "/pairs?a=eq.10&b=eq.20");
        assert_eq!(location("odd name", &key(&[("id", "5")])), "/odd name?id=eq.5");
        assert_eq!(location("tags", &key(&[("name", "a b/c&d?é")])), "/tags?name=eq.a%20b%2Fc%26d%3F%C3%A9");
        assert_eq!(
            location("tags", &key(&[("name", "-_.~!*'()+%=,;:@$&/?#[] é")])),
            "/tags?name=eq.-_.~%21%2A%27%28%29%2B%25%3D%2C%3B%3A%40%24%26%2F%3F%23%5B%5D%20%C3%A9"
        );
    }

    /// The warnings PostgREST 16.7 answered (17 Dec 2026).
    #[test]
    fn a_deprecated_name_is_warned_of_as_postgrest_warns_of_it() {
        let pair = |name: &str, alias: &str| (name.to_owned(), alias.to_owned());
        assert_eq!(renamed_warning(&[]), None);
        assert_eq!(
            renamed_warning(&[pair("projects", "project"), pair("projects", "project")]).as_deref(),
            Some(
                "299 PostgRESTv16.7 \"Embedded resource was referenced by relation name even though it has an alias. This is deprecated and will stop working in a future release. Update `projects` to `project` in query string filters, orders or limits.\""
            )
        );
        for pairs in [
            [pair("projects", "project"), pair("task_people", "who")],
            [pair("task_people", "who"), pair("projects", "project")],
        ] {
            assert_eq!(
                renamed_warning(&pairs).as_deref(),
                Some(
                    "299 PostgRESTv16.7 \"Embedded resource was referenced by relation name even though it has an alias. This is deprecated and will stop working in a future release. Update `task_people` to `who`, `projects` to `project` in query string filters, orders or limits.\""
                )
            );
        }
    }
}
