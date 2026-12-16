//! The query string of a web socket connection as the Node.js backend reads it (`qs.parse` 6.15, its defaults) :
//! `a[b]=1` is an object, `a[]=1&a[]=2` and `a=1&a=2` are lists, a list past 20 items is an object of its
//! positions, the names of what every JavaScript object has (`toString`, `__proto__`) are left out.
//!
//! The values reach the code of the account (`g.req.query` of `canUserConnectViaWSCode`), and the tokens are
//! read from it.

use bson::{Bson, Document};

/// How deep the brackets of a name go (`depth`).
const DEPTH: usize = 5;
/// The most items of a list (`arrayLimit`).
const ARRAY_LIMIT: usize = 20;
/// The most pairs read (`parameterLimit`).
const PARAMETER_LIMIT: usize = 1000;
/// What every JavaScript object has : a name of these is left out (`has.call(Object.prototype, name)`).
const PROTOTYPE: [&str; 12] = [
    "constructor",
    "__defineGetter__",
    "__defineSetter__",
    "hasOwnProperty",
    "__lookupGetter__",
    "__lookupSetter__",
    "isPrototypeOf",
    "propertyIsEnumerable",
    "toString",
    "valueOf",
    "__proto__",
    "toLocaleString",
];

/// A value while the query is read : a list keeps its holes until the end, an object made of a list past its
/// limit knows its highest position (`markOverflow`).
#[derive(Debug, Clone, PartialEq)]
enum Value {
    Text(String),
    List(Vec<Option<Value>>),
    Object(Vec<(String, Value)>, Option<u64>),
}

impl Value {
    fn is_object(&self) -> bool {
        matches!(self, Self::List(_) | Self::Object(..))
    }

    /// JavaScript's truthiness of what a query holds : only an empty text is falsy.
    fn is_truthy(&self) -> bool {
        !matches!(self, Self::Text(text) if text.is_empty())
    }

    fn overflow(&self) -> Option<u64> {
        match self {
            Self::Object(_, overflow) => *overflow,
            _ => None,
        }
    }
}

/// `qs.parse(query)`.
#[must_use]
pub fn parse(query: &str) -> Document {
    if query.is_empty() {
        return Document::new();
    }
    let pairs = values(query);
    let mut out = Value::Object(Vec::new(), None);
    for key in js_keys(&pairs) {
        let (name, value) = &pairs[key];
        if let Some(made) = parse_keys(name, value.clone()) {
            out = merge(out, made);
        }
    }
    match into_bson(out) {
        Bson::Document(document) => document,
        _ => Document::new(),
    }
}

/// `parseValues` : the pairs of the query, a name given twice with the list of its values.
fn values(query: &str) -> Vec<(String, Value)> {
    let clean = replace_ignoring_case(&replace_ignoring_case(query, "%5B", "["), "%5D", "]");
    let mut pairs: Vec<(String, Value)> = Vec::new();
    for part in clean.split('&').take(PARAMETER_LIMIT) {
        let at = match part.find("]=") {
            Some(bracket) => Some(bracket + 1),
            None => part.find('='),
        };
        let (key, value) = match at {
            None => (decode(part), String::new()),
            Some(at) => (decode(&part[..at]), decode(&part[at + 1..])),
        };
        let value = Value::Text(value);
        match pairs.iter_mut().find(|(known, _)| *known == key) {
            Some((_, existing)) => *existing = combine(existing.clone(), value),
            None => pairs.push((key, value)),
        }
    }
    pairs
}

/// `str.replace(/<pattern>/gi, with)` for a pattern of ASCII.
fn replace_ignoring_case(text: &str, pattern: &str, with: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) =
        rest.as_bytes().windows(pattern.len()).position(|window| window.eq_ignore_ascii_case(pattern.as_bytes()))
    {
        out.push_str(&rest[..at]);
        out.push_str(with);
        rest = &rest[at + pattern.len()..];
    }
    out.push_str(rest);
    out
}

/// `utils.decode` : `+` is a space, then `decodeURIComponent`, which leaves the text as it is when it fails.
fn decode(text: &str) -> String {
    let spaced = text.replace('+', " ");
    decode_component(&spaced).unwrap_or(spaced)
}

/// `decodeURIComponent` : `None` where it throws (a `%` without two hexadecimal digits, bytes which are no UTF-8).
fn decode_component(text: &str) -> Option<String> {
    if !text.contains('%') {
        return Some(text.to_owned());
    }
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'%' {
            let digit = |offset: usize| bytes.get(at + offset).and_then(|byte| char::from(*byte).to_digit(16));
            let (high, low) = (digit(1)?, digit(2)?);
            out.push(u8::try_from(high << 4 | low).ok()?);
            at += 3;
        } else {
            out.push(bytes[at]);
            at += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// `utils.combine(a, b, arrayLimit)` : both as one list, an object of positions past the limit, added to an
/// object of positions.
fn combine(first: Value, second: Value) -> Value {
    if let Value::Object(mut entries, Some(highest)) = first {
        let next = highest + 1;
        entries.push((next.to_string(), second));
        return Value::Object(entries, Some(next));
    }
    let mut items = concat_items(first);
    items.extend(concat_items(second));
    limited(items)
}

/// What `[].concat(value)` adds : the items of a list, else the value.
fn concat_items(value: Value) -> Vec<Option<Value>> {
    match value {
        Value::List(items) => items,
        other => vec![Some(other)],
    }
}

/// A list, or the object of its positions when it is longer than the limit.
fn limited(items: Vec<Option<Value>>) -> Value {
    if items.len() > ARRAY_LIMIT {
        let highest = items.len() as u64 - 1;
        return Value::Object(positions(items), Some(highest));
    }
    Value::List(items)
}

/// `arrayToObject` : the items of a list under their positions, without the holes.
fn positions(items: Vec<Option<Value>>) -> Vec<(String, Value)> {
    items.into_iter().enumerate().filter_map(|(at, item)| item.map(|item| (at.to_string(), item))).collect()
}

/// `splitKeyIntoSegments` then `parseObject` : the value of a name with brackets, as the objects and lists they
/// say. `None` for a name which is left out.
fn parse_keys(name: &str, value: Value) -> Option<Value> {
    if name.is_empty() {
        return None;
    }
    let segments = segments_of(name)?;
    Some(parse_object(&segments, value))
}

/// The parts of a name : what comes before the first bracket, then up to five `[…]`, then the rest in brackets.
fn segments_of(name: &str) -> Option<Vec<String>> {
    let found = brackets(name);
    let parent = match found.first() {
        Some((start, _)) => &name[..*start],
        None => name,
    };
    let mut segments = Vec::new();
    if !parent.is_empty() {
        if PROTOTYPE.contains(&parent) {
            return None;
        }
        segments.push(parent.to_owned());
    }
    for (start, end) in found.iter().take(DEPTH) {
        if PROTOTYPE.contains(&&name[start + 1..end - 1]) {
            return None;
        }
        segments.push(name[*start..*end].to_owned());
    }
    if let Some((start, _)) = found.get(DEPTH) {
        segments.push(format!("[{}]", &name[*start..]));
    }
    Some(segments)
}

/// The places of the groups `/\[[^[\]]*]/g` : a `[`, anything without brackets, a `]`.
fn brackets(name: &str) -> Vec<(usize, usize)> {
    let bytes = name.as_bytes();
    let mut found = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'[' {
            let mut end = at + 1;
            while end < bytes.len() && bytes[end] != b'[' && bytes[end] != b']' {
                end += 1;
            }
            if end < bytes.len() && bytes[end] == b']' {
                found.push((at, end + 1));
                at = end + 1;
                continue;
            }
        }
        at += 1;
    }
    found
}

/// A position of a list, written as JavaScript writes the number (`String(parseInt(root)) === root`).
fn position_of(text: &str) -> Option<u64> {
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) || (text.len() > 1 && text.starts_with('0')) {
        return None;
    }
    text.parse::<u64>().ok().filter(|position| *position < (1 << 53))
}

fn parse_object(segments: &[String], value: Value) -> Value {
    let mut leaf = value;
    for root in segments.iter().rev() {
        leaf = if root == "[]" {
            if leaf.overflow().is_some() { leaf } else { combine(Value::List(Vec::new()), leaf) }
        } else {
            let clean = root.strip_prefix('[').and_then(|inner| inner.strip_suffix(']')).unwrap_or(root);
            let position = if clean == root { None } else { position_of(clean) };
            match position {
                Some(position) if position < ARRAY_LIMIT as u64 => {
                    let mut items: Vec<Option<Value>> = vec![None; usize::try_from(position).unwrap_or(0)];
                    items.push(Some(leaf));
                    Value::List(items)
                }
                Some(position) => Value::Object(vec![(position.to_string(), leaf)], Some(position)),
                None if clean == "__proto__" => Value::Object(Vec::new(), None),
                None => Value::Object(vec![(clean.to_owned(), leaf)], None),
            }
        };
    }
    leaf
}

/// The places of the keys of an object in the order JavaScript lists them : the positions first, by their
/// value, then the others in the order they came.
fn js_keys<T>(entries: &[(String, T)]) -> Vec<usize> {
    let index = |key: &str| position_of(key).filter(|position| *position < u64::from(u32::MAX));
    let mut positions: Vec<(u64, usize)> =
        entries.iter().enumerate().filter_map(|(at, (key, _))| index(key).map(|position| (position, at))).collect();
    positions.sort_unstable();
    let mut order: Vec<usize> = positions.into_iter().map(|(_, at)| at).collect();
    order.extend(entries.iter().enumerate().filter(|(_, (key, _))| index(key).is_none()).map(|(at, _)| at));
    order
}

/// `utils.merge(target, source)` with `strictMerge`.
fn merge(target: Value, source: Value) -> Value {
    if !source.is_truthy() {
        return target;
    }
    if !source.is_object() {
        return match target {
            Value::List(mut items) => {
                let next = items.len();
                if next > ARRAY_LIMIT {
                    items.push(Some(source));
                    return Value::Object(positions(items), Some(next as u64));
                }
                items.push(Some(source));
                Value::List(items)
            }
            Value::Object(mut entries, Some(highest)) => {
                let next = highest + 1;
                entries.push((next.to_string(), source));
                Value::Object(entries, Some(next))
            }
            other => Value::List(vec![Some(other), Some(source)]),
        };
    }
    if !target.is_object() {
        if let Value::Object(entries, Some(highest)) = source {
            let mut shifted = vec![("0".to_owned(), target)];
            for (key, value) in entries {
                let old = key.parse::<u64>().unwrap_or(0);
                shifted.push(((old + 1).to_string(), value));
            }
            return Value::Object(shifted, Some(highest + 1));
        }
        let mut items = vec![Some(target)];
        items.extend(concat_items(source));
        return if items.len() > ARRAY_LIMIT {
            let highest = items.len() as u64 - 1;
            Value::Object(positions(items), Some(highest))
        } else {
            Value::List(items)
        };
    }
    match (target, source) {
        (Value::List(mut items), Value::List(given)) => {
            // `forEach` passes over the holes.
            for (at, item) in given.into_iter().enumerate() {
                let Some(item) = item else { continue };
                match items.get_mut(at) {
                    Some(Some(existing)) => {
                        if existing.is_object() && item.is_object() {
                            let merged = merge(existing.clone(), item);
                            *existing = merged;
                        } else {
                            items.push(Some(item));
                        }
                    }
                    _ => {
                        if items.len() <= at {
                            items.resize(at + 1, None);
                        }
                        items[at] = Some(item);
                    }
                }
            }
            Value::List(items)
        }
        (target, Value::Object(given, source_overflow)) => {
            let (mut entries, mut overflow) = match target {
                Value::List(items) => (positions(items), None),
                Value::Object(entries, overflow) => (entries, overflow),
                Value::Text(_) => (Vec::new(), None),
            };
            for at in js_keys(&given) {
                let (key, value) = given[at].clone();
                match entries.iter().position(|(known, _)| *known == key) {
                    Some(existing) => {
                        let merged = merge(entries[existing].1.clone(), value);
                        entries[existing].1 = merged;
                    }
                    None => entries.push((key.clone(), value)),
                }
                if overflow.is_none()
                    && let Some(highest) = source_overflow
                {
                    overflow = Some(highest);
                }
                if let (Some(highest), Some(position)) = (overflow, position_of(&key))
                    && position > highest
                {
                    overflow = Some(position);
                }
            }
            Value::Object(entries, overflow)
        }
        (Value::Object(entries, overflow), Value::List(given)) => {
            // An object takes the items of a list under their positions.
            merge(Value::Object(entries, overflow), Value::Object(positions(given), None))
        }
        (target, _) => target,
    }
}

/// The value as the code gets it : lists without their holes (`compact`), the keys of objects in the order
/// JavaScript lists them.
fn into_bson(value: Value) -> Bson {
    match value {
        Value::Text(text) => Bson::String(text),
        Value::List(items) => Bson::Array(items.into_iter().flatten().map(into_bson).collect()),
        Value::Object(entries, _) => {
            let order = js_keys(&entries);
            let mut slots: Vec<Option<(String, Value)>> = entries.into_iter().map(Some).collect();
            let mut document = Document::new();
            for at in order {
                if let Some((key, value)) = slots[at].take() {
                    document.insert(key, into_bson(value));
                }
            }
            Bson::Document(document)
        }
    }
}

#[cfg(test)]
mod tests {
    use bson::doc;

    use super::*;

    #[test]
    fn names_with_brackets_make_objects_and_lists() {
        assert_eq!(parse("a=1&b=x%20y+z"), doc! { "a": "1", "b": "x y z" });
        assert_eq!(parse("a=1&a=2"), doc! { "a": ["1", "2"] });
        assert_eq!(parse("a[b]=1&a[c]=2"), doc! { "a": { "b": "1", "c": "2" } });
        assert_eq!(parse("a[]=1&a[]=2"), doc! { "a": ["1", "2"] });
        assert_eq!(parse("a[1]=x&a[0]=y"), doc! { "a": ["y", "x"] });
        assert_eq!(parse("a%5Bb%5D=1"), doc! { "a": { "b": "1" } });
        assert_eq!(parse("toString=1&a[hasOwnProperty]=2&c=3"), doc! { "c": "3" });
        assert_eq!(parse("a"), doc! { "a": "" });
        assert_eq!(parse("%E0%A4%A=1"), doc! { "%E0%A4%A": "1" });
        assert_eq!(parse("b=1&0=2"), doc! { "0": "2", "b": "1" });
    }

    #[test]
    fn the_tokens_of_a_connection_are_read_as_they_were_sent() {
        let parsed = parse(
            "x-am-authorization=eyJhbGciOi.J9.sig-_&authTokenInfo=ws-local-client-sync&user-path=my%2Fshop&authorization=a%20b%2Bc",
        );
        assert_eq!(
            parsed,
            doc! { "x-am-authorization": "eyJhbGciOi.J9.sig-_", "authTokenInfo": "ws-local-client-sync", "user-path": "my/shop", "authorization": "a b+c" }
        );
        // A name sent twice is a list, a name with brackets an object : neither is a token.
        assert_eq!(parse("authorization=a&authorization=b"), doc! { "authorization": ["a", "b"] });
        assert_eq!(parse("user-path[$ne]=x"), doc! { "user-path": { "$ne": "x" } });
        assert_eq!(parse("user-path%5B%24ne%5D=x"), doc! { "user-path": { "$ne": "x" } });
    }

    #[test]
    fn what_a_query_says_without_saying_much() {
        assert_eq!(parse(""), Document::new());
        assert_eq!(parse("&&a=1&&"), doc! { "a": "1" });
        assert_eq!(parse("a="), doc! { "a": "" });
        assert_eq!(parse("=1"), Document::new());
        assert_eq!(parse("a=1=2"), doc! { "a": "1=2" });
        assert_eq!(parse("a.b=1"), doc! { "a.b": "1" });
        assert_eq!(parse("a=1+2%2B3"), doc! { "a": "1 2+3" });
        // What is no encoding stays as it was written.
        assert_eq!(parse("a=%zz&b=100%"), doc! { "a": "%zz", "b": "100%" });
        assert_eq!(parse("a=%FF"), doc! { "a": "%FF" });
    }

    #[test]
    fn names_nest_five_deep_and_lists_end_at_their_limit() {
        assert_eq!(parse("a[b][c][d][e][f]=x"), doc! { "a": { "b": { "c": { "d": { "e": { "f": "x" } } } } } });
        // Past five brackets the rest is one name.
        assert_eq!(
            parse("a[b][c][d][e][f][g][h]=x"),
            doc! { "a": { "b": { "c": { "d": { "e": { "f": { "[g][h]": "x" } } } } } } }
        );
        // A position far past the limit is a name of an object, not a place in a list.
        assert_eq!(parse("a[100]=x"), doc! { "a": { "100": "x" } });
        assert_eq!(parse("a[1]=x"), doc! { "a": ["x"] });
        assert_eq!(parse("a[01]=x"), doc! { "a": { "01": "x" } });
        // No more pairs than the limit are read.
        let many: Vec<String> = (0..PARAMETER_LIMIT + 5).map(|at| format!("k{at}=1")).collect();
        assert_eq!(parse(&many.join("&")).len(), PARAMETER_LIMIT);
    }

    #[test]
    fn the_names_every_object_has_are_left_out() {
        for name in PROTOTYPE {
            assert_eq!(parse(&format!("{name}=1&ok=2")), doc! { "ok": "2" }, "{name}");
            assert_eq!(parse(&format!("a[{name}]=1&ok=2")), doc! { "ok": "2" }, "a[{name}]");
        }
    }

    #[test]
    fn the_parts_of_a_name() {
        assert_eq!(brackets("a[b][c]"), [(1, 4), (4, 7)]);
        assert_eq!(brackets("a[b"), []);
        assert_eq!(brackets("a[[b]]"), [(2, 5)]);
        assert_eq!(brackets("[]"), [(0, 2)]);
        assert_eq!(segments_of("a[b][]"), Some(vec!["a".to_owned(), "[b]".to_owned(), "[]".to_owned()]));
        assert_eq!(segments_of("[b]"), Some(vec!["[b]".to_owned()]));
        assert_eq!(segments_of("plain"), Some(vec!["plain".to_owned()]));
        assert_eq!(segments_of("toString[b]"), None);
        assert_eq!(segments_of("a[__proto__]"), None);
        for (text, position) in [
            ("0", Some(0)),
            ("7", Some(7)),
            ("20", Some(20)),
            ("007", None),
            ("", None),
            ("-1", None),
            ("1.5", None),
            ("x", None),
            ("9007199254740992", None),
        ] {
            assert_eq!(position_of(text), position, "{text:?}");
        }
        assert_eq!(replace_ignoring_case("a%5bb%5D%5B", "%5B", "["), "a[b%5D[");
        assert_eq!(replace_ignoring_case("none", "%5B", "["), "none");
        assert_eq!(decode_component("a%20b"), Some("a b".to_owned()));
        assert_eq!(decode_component("%E2%82%AC"), Some("€".to_owned()));
        assert_eq!(decode_component("plain"), Some("plain".to_owned()));
        for broken in ["%", "%2", "%zz", "%FF", "%E2%82"] {
            assert_eq!(decode_component(broken), None, "{broken}");
        }
        assert_eq!(decode("a+b%2Bc"), "a b+c");
        assert_eq!(decode("100%+sure"), "100% sure");
    }
}
