//! Whether an expression gives a value on. What holds a secret is asked here : `secret`, `{ key: secret.key }` and
//! `JSON.stringify(secret)` do, a client which was built with it (`new Payments(secret)`), a comparison with it
//! (`secret === sent`) and what a call made of it (`client.orders.create({ amount })`) do not.
//!
//! Nothing is typed : a function is known by its name. One which is not known makes something else of what it gets.
//!
//! The text a caller sends is followed by the same steps, the other way round ([`stays_a_text`]) : a function nobody knows
//! gives on what it gets, as what is missed there is a hole nobody hears of.

use std::ops::Range;

use super::lexer::Kind;
use super::reader::{ACCESSORS, Chain, Source, TRANSPARENT, Tail, is_link, norm};

/// Functions whose result holds what they are given : a text of it, a list or an object with it.
const GIVES_ITS_ARGUMENT: [&str; 32] = [
    "all",
    "array",
    "assign",
    "atob",
    "btoa",
    "clone",
    "concat",
    "copy",
    "deepclone",
    "deserialize",
    "encodeuri",
    "encodeuricomponent",
    "entries",
    "flatmap",
    "format",
    "freeze",
    "fromentries",
    "json",
    "list",
    "map",
    "merge",
    "parse",
    "replace",
    "resolve",
    "serialize",
    "some",
    "string",
    "stringify",
    "structuredclone",
    "tojson",
    "trim",
    "valueof",
];

/// Methods which give what they are called on, or a part or a text of it, besides the ones the reader reads through.
const GIVES_ITS_RECEIVER: [&str; 28] = [
    "at",
    "catch",
    "charat",
    "concat",
    "entries",
    "filter",
    "find",
    "flatmap",
    "items",
    "join",
    "normalize",
    "padend",
    "padstart",
    "replace",
    "replaceall",
    "reverse",
    "slice",
    "split",
    "substr",
    "substring",
    "then",
    "tojson",
    "tolowercase",
    "touppercase",
    "trim",
    "trimend",
    "trimstart",
    "values",
];

/// What a part of a value says nothing of it with : its length.
const SAYS_HOW_MANY: [&str; 4] = ["length", "size", "count", "len"];

/// Whether the value of a range holds what one of `names` ([`norm`]) stands for, or what one of the chains `is_origin`
/// says gives : as it is, as a part of it, or inside a text, a list or an object. `is_left_out` names the parts of it which
/// do not count (`s3.bucket` of the secret `s3`).
pub(super) fn holds(
    source: &Source<'_>,
    range: &Range<usize>,
    names: &[String],
    is_origin: &dyn Fn(&Chain) -> bool,
    is_left_out: &dyn Fn(&str) -> bool,
) -> bool {
    let of_code = source.chains_in(range).iter().any(|chain| {
        let start = chain.tokens.start;
        if is_origin(chain) {
            return goes_out(source, range, start, chain.tokens.end, is_left_out);
        }
        let is_called = matches!(&chain.tail, Tail::Call { .. }) && chain.written.is_empty();
        !is_called
            && names.contains(&norm(&source.tokens[start].text))
            && !names_a_key(source, start)
            && goes_out(source, range, start, start + 1, is_left_out)
    });
    of_code
        || range.clone().any(|at| {
            source.tokens[at].holes.iter().any(|hole| {
                let inner = source.of_hole(hole);
                holds(&inner, &(0..inner.tokens.len()), names, is_origin, is_left_out)
            }) && goes_out(source, range, at, at + 1, is_left_out)
        })
}

/// Whether the name at `at` is a key and no value : `{ key: … }`, `create(key = …)`.
pub(super) fn names_a_key(source: &Source<'_>, at: usize) -> bool {
    let after = source.significant(at + 1);
    let Some(after) = source.at(after) else { return false };
    let before = source.significant_before(at).and_then(|before| source.at(before));
    after.is("=") || (after.is(":") && before.is_none_or(|before| before.is("{") || before.is(",")))
}

/// Whether what the tokens `start..end` stand for is still in the value of the whole range : through its parts, the
/// operators beside it and the brackets around it.
fn goes_out(
    source: &Source<'_>,
    range: &Range<usize>,
    start: usize,
    end: usize,
    is_left_out: &dyn Fn(&str) -> bool,
) -> bool {
    let (mut start, Some(mut end)) = (start, past_links(source, end, is_left_out)) else { return false };
    loop {
        if !is_the_value(source, range, start, end) {
            return false;
        }
        let depth = source.tokens[start].depth;
        let Some(open) = bracket_around(source, range, start, depth) else { return true };
        let Some(from) = through_bracket(source, open) else { return false };
        let Some(after) = past_links(source, source.closing(open) + 1, is_left_out) else { return false };
        (start, end) = (from, after);
    }
}

/// The bracket of a range the token at `start` is in.
fn bracket_around(source: &Source<'_>, range: &Range<usize>, start: usize, depth: u32) -> Option<usize> {
    (range.start..start).rev().find(|at| {
        let token = &source.tokens[*at];
        token.depth < depth && (token.is("(") || token.is("[") || token.is("{"))
    })
}

/// What stands after a value.
enum After {
    /// Nothing which reads a part of it : where the value ends.
    End(usize),
    /// What gives the value itself, or a part of it whose name the code makes (`secret!`, `row[key]`) : where it ends.
    Through(usize),
    /// A part of it by its name (`.key`, `["key"]`) : the name, and where it ends.
    Part(String, usize),
    /// A method called on it : its name ([`norm`]), and the `(` of the call.
    Method(String, usize),
    /// What reads as none of these.
    Other,
}

/// What stands at `at`, after a value.
fn after_value(source: &Source<'_>, at: usize) -> After {
    // `secret!.key` : the value itself.
    if source.at(at).is_some_and(|token| token.is("!")) {
        return After::Through(at + 1);
    }
    let by_key = |open: usize| {
        let close = source.closing(open);
        match source.literal(&(open + 1..close)) {
            Some(key) => After::Part(key.to_owned(), close + 1),
            None => After::Through(close + 1),
        }
    };
    let on = source.significant(at);
    let Some(token) = source.at(on) else { return After::End(at) };
    if token.is("[") && on == at {
        return by_key(on);
    }
    if !is_link(token) {
        return After::End(at);
    }
    let Some(name) = source.at(on + 1) else { return After::End(at) };
    // `?.[key]`
    if name.is("[") {
        return by_key(on + 1);
    }
    if name.kind != Kind::Ident {
        return After::Other;
    }
    match source.open_of_call(on + 2) {
        Some(open) => After::Method(norm(&name.text), open),
        None => After::Part(name.text.clone(), on + 2),
    }
}

/// The parts read of a value from `at` on (`.key`, `["key"]`, `.trim()`) : where they end. `None` when one of them
/// makes something else of it, or is one of the parts left out.
fn past_links(source: &Source<'_>, at: usize, is_left_out: &dyn Fn(&str) -> bool) -> Option<usize> {
    let mut at = at;
    loop {
        at = match after_value(source, at) {
            After::End(at) => return Some(at),
            After::Through(at) => at,
            After::Part(name, _) if SAYS_HOW_MANY.contains(&norm(&name).as_str()) || is_left_out(&name) => return None,
            After::Part(_, at) => at,
            After::Method(method, open) => {
                let method = method.as_str();
                let is_accessor = ACCESSORS.contains(&method);
                let gives = GIVES_ITS_RECEIVER.contains(&method) || TRANSPARENT.contains(&method) || is_accessor;
                // `secret.get('bucket')`
                let args = source.arguments(open);
                let part = args.first().and_then(|key| source.literal(key)).filter(|_| is_accessor);
                if !gives || SAYS_HOW_MANY.contains(&method) || part.is_some_and(is_left_out) {
                    return None;
                }
                source.closing(open) + 1
            }
            After::Other => return None,
        };
    }
}

/// Functions which make a number, a flag or a moment of what they are given, or an id of a fixed form.
const MAKES_NO_TEXT: [&str; 18] = [
    "abs",
    "bigint",
    "boolean",
    "ceil",
    "date",
    "floor",
    "isarray",
    "isfinite",
    "isinteger",
    "isnan",
    "max",
    "min",
    "number",
    "objectid",
    "parsefloat",
    "parseint",
    "round",
    "trunc",
];
/// Methods which say something of the text or the list they are called on, or given.
const SAYS_NO_TEXT: [&str; 12] = [
    "endswith",
    "every",
    "has",
    "hasownproperty",
    "includes",
    "indexof",
    "lastindexof",
    "localecompare",
    "search",
    "some",
    "startswith",
    "test",
];

/// Functions which leave the last name of a path : no `/` and no way out of a folder.
pub(super) const CLEANS_A_PATH: &[&str] = &["basename", "sanitizefilename", "slugify"];
/// Functions which leave nothing in a text that ends the host of an address.
pub(super) const CLEANS_AN_ADDRESS: &[&str] = &["encodeuricomponent"];
/// Functions which make one word of a text for a shell.
pub(super) const CLEANS_A_COMMAND: &[&str] = &["quote", "shellescape", "shellquote"];

/// Whether what the chain starting at `start` gives can be in the value of a range as the text it is. Not what is only
/// compared or tested (`kind === 'a' ? x : y`), what picks one of several values (`TABLES[kind]`), what is counted or
/// made a number, and what one of the functions `cleans` was given.
pub(super) fn stays_a_text(source: &Source<'_>, range: &Range<usize>, start: usize, cleans: &[&str]) -> bool {
    let (mut start, Some(mut end)) = (start, past_parts_of_a_text(source, start + 1, cleans)) else { return false };
    loop {
        if !is_the_value(source, range, start, end) || is_made_a_number(source, range, start) {
            return false;
        }
        let depth = source.tokens[start].depth;
        let Some(open) = bracket_around(source, range, start, depth) else { return true };
        let Some(from) = out_of_bracket(source, open, cleans) else { return false };
        let Some(after) = past_parts_of_a_text(source, source.closing(open) + 1, cleans) else { return false };
        (start, end) = (from, after);
    }
}

/// The property which says how long a text or a list is.
pub(super) const LENGTH: &str = "length";

/// Whether the part which ends at `last` is a field the caller fills, whatever its name : `g.req.body.length`,
/// `row["length"]`.
fn is_a_field(source: &Source<'_>, last: usize) -> bool {
    let holder = source.significant_before(last).and_then(|link| source.significant_before(link));
    source.tokens[last].is("]")
        || holder.is_some_and(|holder| {
            ["body", "query", "params", "headers"].contains(&norm(&source.tokens[holder].text).as_str())
        })
}

/// The parts read of a text, or of a value with a text in it, from `at` on : where they end. `None` when one of them leaves
/// nothing of the text.
fn past_parts_of_a_text(source: &Source<'_>, at: usize, cleans: &[&str]) -> Option<usize> {
    let mut at = at;
    // `clean(text)` : what is called by the name the value has.
    if let Some(open) = source.open_of_call(at) {
        at = source.closing(open) + 1;
    }
    loop {
        at = match after_value(source, at) {
            After::End(at) => return Some(at),
            After::Through(at) => at,
            After::Part(name, end) if norm(&name) == LENGTH && !is_a_field(source, end - 1) => return None,
            After::Part(_, at) => at,
            After::Method(method, open) => {
                let method = method.as_str();
                if SAYS_NO_TEXT.contains(&method) || SAYS_HOW_MANY.contains(&method) || cleans.contains(&method) {
                    return None;
                }
                source.closing(open) + 1
            }
            After::Other => return Some(at),
        };
    }
}

/// Whether the value which starts at `start` is made a number before anything is done with it : `+limit`, and no
/// `text + limit`.
fn is_made_a_number(source: &Source<'_>, range: &Range<usize>, start: usize) -> bool {
    let before = |at: usize| source.significant_before(at).filter(|at| *at >= range.start);
    let Some(sign) = before(start).filter(|at| source.tokens[*at].is("+")) else { return false };
    before(sign).is_none_or(|at| {
        let token = &source.tokens[at];
        token.kind == Kind::Punct && ![")", "]", "}"].iter().any(|close| token.is(close))
    })
}

/// Where the value a bracket is a part of starts, for a text inside it. `None` when nothing of the text is in that value :
/// an index, a condition, a function which makes a number of it or cleans it.
fn out_of_bracket(source: &Source<'_>, open: usize, cleans: &[&str]) -> Option<usize> {
    let Some(before) = source.significant_before(open) else { return Some(open) };
    let token = &source.tokens[before];
    let bracket = &source.tokens[open];
    let is_name = token.kind == Kind::Ident && !VALUES_AFTER.contains(&token.text.as_str());
    if bracket.is("{") {
        return Some(if is_name { chain_start(source, before) } else { open });
    }
    if bracket.is("[") {
        // `TABLES[kind]` : one of the values of the code.
        let is_index = is_name || token.is(")") || token.is("]") || token.is("?.");
        return (!is_index).then_some(open);
    }
    if CONDITIONS.iter().any(|word| token.is_name(word)) {
        return None;
    }
    let name_at = if is_name {
        before
    } else if token.is(">") {
        match before_the_type(source, before) {
            Some(name) => name,
            None => return Some(open),
        }
    } else {
        return Some(open);
    };
    let name = norm(&source.tokens.get(name_at)?.text);
    let name = name.as_str();
    let leaves_nothing = MAKES_NO_TEXT.contains(&name) || SAYS_NO_TEXT.contains(&name) || cleans.contains(&name);
    (!leaves_nothing).then(|| chain_start(source, name_at))
}

/// Whether the tokens `start..end` are a value here, and not what is compared or tested.
fn is_the_value(source: &Source<'_>, range: &Range<usize>, start: usize, end: usize) -> bool {
    const TESTS: [&str; 11] = ["==", "!=", "===", "!==", "<", ">", "<=", ">=", "<=>", "&&", "?"];
    let mut before = source.significant_before(start);
    while let Some(at) = before.filter(|at| *at >= range.start) {
        let token = &source.tokens[at];
        if token.is_name("await") || token.is("...") || token.is("&") || token.is("*") || token.is_name("mut") {
            before = source.significant_before(at);
            continue;
        }
        let is_test = token.kind == Kind::Punct && TESTS[..9].contains(&token.text.as_str());
        let is_asked = token.is("!")
            || token.is("!!")
            || ["typeof", "not", "if", "elif", "while", "is", "in", "instanceof", "void"]
                .iter()
                .any(|word| token.is_name(word));
        if is_test || is_asked {
            return false;
        }
        break;
    }
    let after = source.significant(end);
    let Some(token) = source.at(after).filter(|_| after < range.end) else { return true };
    let is_test = token.kind == Kind::Punct && TESTS.contains(&token.text.as_str());
    let is_asked = ["instanceof", "is", "in", "and", "not"].iter().any(|word| token.is_name(word));
    !(is_test || is_asked)
}

/// Words with a condition between brackets after them.
const CONDITIONS: [&str; 9] = ["if", "while", "for", "switch", "when", "match", "catch", "elif", "typeof"];
/// Words a value stands after : no names of functions.
const VALUES_AFTER: [&str; 12] =
    ["return", "await", "yield", "throw", "in", "or", "and", "not", "else", "case", "new", "to"];

/// Where the value a bracket is a part of starts : of the list, the object or the group it opens, of the call it holds
/// the arguments of. `None` when what is inside is not in that value : the arguments of a function which makes something
/// else of them, an index, the body of a function, a condition.
fn through_bracket(source: &Source<'_>, open: usize) -> Option<usize> {
    let Some(before) = source.significant_before(open) else { return Some(open) };
    let token = &source.tokens[before];
    let is_name = token.kind == Kind::Ident && !VALUES_AFTER.contains(&token.text.as_str());
    let bracket = &source.tokens[open];
    if bracket.is("{") {
        // `=> {`, `-> {`, `) {` : the body of a function, whose `return` counts by itself.
        let is_body = token.is("=>") || token.is("->") || token.is(")") || token.is("|");
        let is_block = ["else", "try", "do", "finally"].iter().any(|word| token.is_name(word));
        // `new Map<string, object> {…}` : the type of the value is a part of it.
        let of_type = if is_name { Some(before) } else { before_the_type(source, before).filter(|_| token.is(">")) };
        let start = of_type.map_or(open, |name| chain_start(source, name));
        return (!is_body && !is_block).then_some(start);
    }
    if bracket.is("[") {
        let is_index = is_name || token.is(")") || token.is("]") || token.kind == Kind::Str;
        return (!is_index).then_some(open);
    }
    if CONDITIONS.iter().any(|word| token.is_name(word)) {
        return None;
    }
    let name_at = if is_name {
        before
    } else if token.is(">") {
        match before_the_type(source, before) {
            Some(name) => name,
            None => return Some(open),
        }
    } else if token.is(")") || token.is("]") || is_link(token) {
        return None;
    } else {
        return Some(open);
    };
    let name = norm(&source.tokens.get(name_at)?.text);
    let start = chain_start(source, name_at);
    let of = source.significant_before(name_at).filter(|at| is_link(&source.tokens[*at]));
    let of = of.and_then(|link| source.significant_before(link)).map(|at| norm(&source.tokens[at].text));
    let gives = match (name.as_str(), of.as_deref()) {
        ("from", Some(of)) => ["buffer", "array", "uint8array", "object", "string", "value"].contains(&of),
        ("of", Some(of)) => ["map", "list", "set", "array", "optional", "stream"].contains(&of),
        ("encode" | "decode", Some(of)) => ["textencoder", "textdecoder", ")"].contains(&of),
        (name, _) => GIVES_ITS_ARGUMENT.contains(&name),
    };
    gives.then_some(start)
}

/// The name before the type arguments which end at the `>` at `close` : `Dictionary<string, object>(`. `None` for a
/// comparison.
fn before_the_type(source: &Source<'_>, close: usize) -> Option<usize> {
    let depth = source.tokens[close].depth;
    let mut open_types = 1_usize;
    for at in (0..close).rev() {
        let token = &source.tokens[at];
        if token.depth != depth {
            return None;
        }
        match token.text.as_str() {
            ">" => open_types += 1,
            "<" => {
                open_types -= 1;
                if open_types == 0 {
                    return source.significant_before(at).filter(|name| source.tokens[*name].kind == Kind::Ident);
                }
            }
            "," | "." | "?" | "[" | "]" | "|" => {}
            _ if token.kind == Kind::Ident => {}
            _ => return None,
        }
    }
    None
}

/// Where the chain of the name at `at` starts : the `JSON` of `JSON.stringify`.
fn chain_start(source: &Source<'_>, at: usize) -> usize {
    let mut start = at;
    while let Some(link) = source.significant_before(start).filter(|at| is_link(&source.tokens[*at])) {
        let Some(mut before) = source.significant_before(link) else { break };
        // `list().map(…)`, `rows[0].concat(…)` : what is called, or read.
        while source.tokens[before].is(")") || source.tokens[before].is("]") {
            let depth = source.tokens[before].depth;
            let opener = |at: &usize| {
                source.tokens[*at].depth == depth && (source.tokens[*at].is("(") || source.tokens[*at].is("["))
            };
            let Some(open) = (0..before).rev().find(opener) else { return start };
            match source.significant_before(open) {
                Some(name) if source.tokens[name].kind == Kind::Ident => before = name,
                Some(close) if source.tokens[close].is(")") || source.tokens[close].is("]") => before = close,
                _ => return open,
            }
        }
        start = before;
    }
    // `new String(…)` is one value.
    match source.significant_before(start) {
        Some(before) if source.tokens[before].is_name("new") => before,
        _ => start,
    }
}

#[cfg(test)]
mod tests {
    use am_sandbox::Family;

    use super::*;

    /// Whether the value after the last `return` of a code holds `secret`, or what `getSecret` gives.
    fn gives(code: &str, family: Family) -> bool {
        let source = Source::read(code, family);
        let range = source.returned().pop().expect("a return");
        holds(
            &source,
            &range,
            &["secret".to_owned()],
            &|chain| matches!(&chain.tail, Tail::Call { method, .. } if method == "getsecret"),
            &|part| ["bucket", "host"].contains(&part),
        )
    }

    #[test]
    fn a_value_is_given_on_as_it_is_as_a_part_and_inside_others() {
        for code in [
            "return secret;",
            "return secret.key;",
            "return secret!.key?.trim();",
            "return { key: secret.key };",
            "return { secret };",
            "return [1, secret];",
            "return { ...secret, a: 1 };",
            "return JSON.stringify(secret);",
            "return String(secret.key);",
            "return Buffer.from(secret.key).toString('base64');",
            "return 'Bearer ' + secret.key;",
            "return `Bearer ${secret.key}`;",
            "return { header: { Authorization: `Bearer ${secret.key}` } };",
            "return secret ?? 'none';",
            "return secret || {};",
            "return on ? secret : null;",
            "return (secret as any).key;",
            "return Object.assign({}, secret);",
            "return Promise.resolve(secret);",
            "return rows.map((row) => ({ ...row, key: secret.key }));",
            "return (await g.sys.system.getSecret('payments')).key;",
            "return await g.sys.system.getSecret('payments');",
            "return secret.key.slice(0, 4);",
        ] {
            assert!(gives(code, Family::JavaScript), "{code}");
        }
    }

    #[test]
    fn what_is_made_of_a_value_or_compared_with_it_is_not_the_value() {
        for code in [
            "return client.orders.create({ amount });",
            "return new Payments(secret);",
            "return new Payments(secret).orders.create({ amount });",
            "return await pay(secret.key, amount);",
            "return axios.post(url, body, { headers: { Authorization: `Bearer ${secret.key}` } });",
            "return createHmac('sha256', secret.key).update(text).digest('hex');",
            "return secret.key === given;",
            "return { ok: given === secret.key };",
            "return !secret;",
            "return !!secret.key;",
            "return typeof secret;",
            "return secret ? 1 : 0;",
            "return secret && found;",
            "return secret.key.length;",
            "return secret.key.startsWith('sk_');",
            "return { secret: 'hidden' };",
            "return table[secret.name];",
            "return rows.filter((row) => row.key === secret.key);",
            "return secretive;",
            "return row.secret;",
            "return new Payments(await g.sys.system.getSecret('payments')).balance();",
        ] {
            assert!(!gives(code, Family::JavaScript), "{code}");
        }
    }
}
