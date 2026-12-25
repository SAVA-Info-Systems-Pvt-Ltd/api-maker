//! The query string of an API, read into a query.
//!
//! `?find={"age":{"$gt":5}}&name=/^a/i&city!=x,y&sort=-age&limit=10&select=name,age` becomes a filter, a sort
//! order, a limit and a selection. The Node.js backend uses the `api-query-params` package for it, with its own
//! steps around it (`AQPUtils`) : both are followed here, value by value.

use am_value::js::date;
use am_value::js::number::string_to_number;
use am_value::js::value::{is_empty, is_truthy, regex, to_text, type_of};
use am_value::json5;
use bson::{Bson, Document, doc};

use crate::engine::Family;
use crate::error::{Outcome, Thrown};
use crate::messages::message;
use crate::validation;

/// The names of the query string with a meaning of their own.
const FIND: &str = "find";
const SKIP: &str = "skip";
const LIMIT: &str = "limit";
const SORT: &str = "sort";
const SELECT: &str = "select";
const POPULATION: &str = "$$$$_deep";
const DEEP: &str = "deep";
const DEEP_LIST: &str = "deep[]";
const GROUP_BY: &str = "groupBy";
const GET_TOTAL_COUNT: &str = "getTotalCount";
const NAMED: [&str; 10] = [FIND, SKIP, LIMIT, SORT, SELECT, POPULATION, DEEP, DEEP_LIST, GROUP_BY, GET_TOTAL_COUNT];

/// What the settings and the request add to the reading.
#[derive(Debug, Clone, Copy)]
pub struct Context {
    /// The database of the instance, when the request has one.
    pub family: Option<Family>,
    /// The most rows one read returns ([`crate::consts::MAX_ROWS_RETURN`]).
    pub max_rows: f64,
}

/// Reads a query string (`AQPUtils.getAQPObject`). The result has `find`, `skip`, `limit`, `sort` and `select`,
/// then the names of `keep` as they were sent, then `deep`, `groupBy` and `getTotalCount` when they were sent.
/// The query is changed the way the Node.js backend changes it : `find`, `select` and `sort` are tidied in place.
///
/// # Errors
///
/// Errors for the client when the query is not valid.
pub fn read(query: &mut Document, keep: &[&str], context: Context) -> Outcome<Document> {
    // Most requests send no query string, and what is read of none is always the same.
    if query.is_empty() && keep.is_empty() {
        return Ok(doc! {
            FIND: {},
            SKIP: 0,
            LIMIT: json5::number_value(context.max_rows),
            SORT: Bson::Undefined,
            SELECT: Bson::Undefined,
        });
    }
    read_what_was_sent(query, keep, context)
}

fn read_what_was_sent(query: &mut Document, keep: &[&str], context: Context) -> Outcome<Document> {
    // For SQL an empty value means "is empty", not "exists" : such names are filtered by their value as it is.
    let mut as_sent: Vec<String> = Vec::new();
    if context.family == Some(Family::Sql) {
        let special = |key: &str| key.contains(['>', '<', '!', '/']);
        for (key, value) in query.iter() {
            if keep.contains(&key.as_str()) || NAMED.contains(&key.as_str()) || special(key) {
                continue;
            }
            if matches!(value, Bson::Undefined | Bson::Null) || matches!(value, Bson::String(text) if text.is_empty()) {
                as_sent.push(key.clone());
            }
        }
    }

    if let Some(find) = query.get(FIND).filter(|find| is_truthy(find)) {
        let parsed = json5::parse(&to_text(find)).map_err(|_| Thrown::bad_request(message("AM_00060", &[])))?;
        query.insert(FIND, am_value::json::to_string(&parsed));
    }
    for name in [SELECT, SORT] {
        // A selection or a sort order can be an object, or a plain list of names : what is not JSON5 stays.
        if let Some(value) = query.get(name).filter(|value| is_truthy(value))
            && let Ok(parsed) = json5::parse(&to_text(value))
        {
            let replacement = match parsed {
                Bson::Document(_) | Bson::Array(_) => parsed,
                other => Bson::String(am_value::json::to_string(&other)),
            };
            query.insert(name, replacement);
        }
        if let Some(Bson::String(names)) = query.get(name) {
            let tidy = tidy_names(names);
            query.insert(name, tidy);
        }
    }

    // An object is not read by api-query-params : it is put back afterwards.
    let sort_object = take_object(query, SORT);
    let select_object = take_object(query, SELECT);

    let mut blacklist: Vec<&str> = vec![DEEP, DEEP_LIST, GROUP_BY, GET_TOTAL_COUNT];
    blacklist.extend_from_slice(keep);
    blacklist.extend(as_sent.iter().map(String::as_str));
    let mut out = api_query_params(query, &blacklist)?;
    if let Some(sort) = sort_object {
        out.sort = Some(sort);
    }
    if let Some(select) = select_object {
        out.projection = Some(select);
    }

    let mut find = out.filter;
    for name in &as_sent {
        find.insert(name.clone(), query.get(name).cloned().unwrap_or(Bson::Undefined));
    }
    let limit_sent = out.limit.clone();
    let mut result = Document::new();
    result.insert(FIND, out.other_filter.unwrap_or(Bson::Document(find)));
    result.insert(SKIP, out.skip.filter(is_truthy).unwrap_or(Bson::Int32(0)));
    result.insert(LIMIT, out.limit.unwrap_or(Bson::Undefined));
    result.insert(SORT, out.sort.unwrap_or(Bson::Undefined));
    result.insert(SELECT, out.projection.unwrap_or(Bson::Undefined));
    for name in keep {
        result.insert(*name, query.get(*name).cloned().unwrap_or(Bson::Undefined));
    }

    if let Some(deep) = query.get(DEEP).filter(|deep| is_truthy(deep)) {
        let deep = match deep {
            Bson::String(text) => json5::parse(text).unwrap_or_else(|_| names_of(text)),
            other => other.clone(),
        };
        result.insert(DEEP, without_empty_items(deep));
    }
    if let Some(Bson::String(deep)) = query.get(DEEP_LIST)
        && !deep.is_empty()
    {
        let item = json5::parse(deep).map_err(|error| Thrown::exception(error.to_string()))?;
        result.insert(DEEP, vec![item]);
    }
    if let Some(group_by) = query.get(GROUP_BY).filter(|group_by| is_truthy(group_by)) {
        result.insert(GROUP_BY, group_by.clone());
    }
    if let Some(total) = query.get(GET_TOTAL_COUNT).filter(|total| !matches!(total, Bson::Undefined)) {
        result.insert(GET_TOTAL_COUNT, to_boolean(total));
    }

    validation::validate_owned("CrudGenAqp", Bson::Document(result.clone()), true).map_err(Thrown::validation)?;

    let limit = limit_sent
        .as_ref()
        .filter(|limit| is_truthy(limit))
        .and_then(am_value::js::value::as_number)
        .map_or(context.max_rows, |limit| limit.min(context.max_rows));
    result.insert(LIMIT, json5::number_value(limit));
    Ok(result)
}

/// Reads only what an API for one row takes : `select` and `deep` (`getAqpObjectOnlySelectAndDeep`).
///
/// # Errors
///
/// Errors for the client when the query is not valid.
pub fn read_select_and_deep(query: &Bson, context: Context) -> Outcome<Document> {
    let sent = query.as_document();
    let get = |name: &str| sent.and_then(|sent| sent.get(name)).cloned();
    let mut only = Document::new();
    only.insert(SELECT, get(SELECT).filter(is_truthy).unwrap_or_else(|| Bson::String(String::new())));
    only.insert(DEEP, get(DEEP).unwrap_or(Bson::Undefined));
    only.insert(DEEP_LIST, get(DEEP_LIST).unwrap_or(Bson::Undefined));

    let mut result = read(&mut only, &["throwErrorIfRecordNotFound"], context)?;
    let throw = get("throwErrorIfRecordNotFound").unwrap_or(Bson::Undefined);
    result.insert("throwErrorIfRecordNotFound", to_boolean(&throw));
    Ok(result)
}

fn take_object(query: &mut Document, name: &str) -> Option<Bson> {
    if query.get(name).is_some_and(|value| type_of(value) == "object" && !matches!(value, Bson::Null)) {
        return query.insert(name, Bson::Undefined);
    }
    None
}

/// `a , -b,, c` as `a,-b,c` (`ProcessSortForAQPUtils`).
pub(crate) fn tidy_names(names: &str) -> String {
    let mut tidy: Vec<String> = Vec::new();
    for item in names.split(',') {
        let item = item.trim();
        if item.is_empty() {
            continue;
        }
        match item.strip_prefix('-') {
            Some(field) if field.trim().is_empty() => {}
            Some(field) => tidy.push(format!("-{}", field.trim())),
            None => tidy.push(item.to_owned()),
        }
    }
    tidy.join(",")
}

/// `a, b` as `["a", "b"]` (`getDeepArrayFromString`).
fn names_of(text: &str) -> Bson {
    Bson::Array(text.split(',').map(str::trim).filter(|name| !name.is_empty()).map(Bson::from).collect())
}

/// lodash `_.filter(value, item => !_.isEmpty(item))` : the items which hold something.
fn without_empty_items(value: Bson) -> Bson {
    let items: Vec<Bson> = match value {
        Bson::Array(items) => items,
        Bson::Document(object) => object.into_iter().map(|(_, value)| value).collect(),
        _ => Vec::new(),
    };
    Bson::Array(items.into_iter().filter(|item| !is_empty(item)).collect())
}

/// `convertStringToBoolean` : everything is true, except nothing and the texts `false`, `no` and `0`.
#[must_use]
pub fn to_boolean(value: &Bson) -> bool {
    match value {
        Bson::Boolean(flag) => *flag,
        Bson::String(text) => {
            if text.is_empty() {
                return false;
            }
            if text.chars().count() >= 6 {
                return true;
            }
            !matches!(text.to_lowercase().trim(), "false" | "no" | "0")
        }
        other => is_truthy(other),
    }
}

#[derive(Debug, Default)]
struct Read {
    filter: Document,
    /// `find` when it is not an object.
    other_filter: Option<Bson>,
    skip: Option<Bson>,
    limit: Option<Bson>,
    sort: Option<Bson>,
    projection: Option<Bson>,
}

/// The `api-query-params` package, for a query which is parsed already.
fn api_query_params(params: &Document, blacklist: &[&str]) -> Outcome<Read> {
    let mut read = Read::default();
    let value_of = |name: &str| params.get(name).filter(|value| is_truthy(value));

    if let Some(projection) = value_of(SELECT) {
        read.projection = Some(Bson::Document(projection_of(&to_text(projection))));
    }
    if let Some(sort) = value_of(SORT) {
        read.sort = Some(Bson::Document(unaries(&to_text(sort), 1, -1)));
    }
    if let Some(skip) = value_of(SKIP) {
        read.skip = Some(json5::number_value(string_to_number(&to_text(skip))));
    }
    if let Some(limit) = value_of(LIMIT) {
        read.limit = Some(json5::number_value(string_to_number(&to_text(limit))));
    }

    let mut filter = match value_of(FIND) {
        Some(Bson::Document(filter)) => filter.clone(),
        Some(find) => match am_value::json::parse(&to_text(find)) {
            Ok(Bson::Document(filter)) => filter,
            // A list or a single value is no filter : it is handed on as it is, and refused by the validation.
            Ok(other) if is_truthy(&other) => {
                read.other_filter = Some(other);
                return Ok(read);
            }
            _ => return Err(Thrown::exception(format!("Invalid JSON string: {}", to_text(find)))),
        },
        None => Document::new(),
    };

    let own = [POPULATION, SELECT, SORT, SKIP, LIMIT, FIND];
    for (name, value) in params {
        let join = if is_truthy(value) { format!("{name}={}", to_text(value)) } else { name.clone() };
        let Some((negated, key, operator, value)) = split(&join) else {
            return Err(Thrown::exception(
                "object null is not iterable (cannot read property Symbol(Symbol.iterator))",
            ));
        };
        if own.contains(&key) || blacklist.contains(&key) {
            continue;
        }
        let value = parse_value(value);
        add_condition(&mut filter, negated, key, operator, value)?;
    }
    read.filter = filter;
    Ok(read)
}

/// `/(!?)([^><!=]+)([><]=?|!?=|)(.*)/` : an optional `!`, a name, an operator and a value.
fn split(join: &str) -> Option<(bool, &str, &'static str, &str)> {
    let is_operator_char = |c: char| matches!(c, '>' | '<' | '!' | '=');
    // The name starts at the first character which can be part of one. A `!` right before it negates.
    let name_start = join.find(|c: char| !is_operator_char(c))?;
    let negated = join[..name_start].ends_with('!');
    let rest = &join[name_start..];
    let name_end = rest.find(is_operator_char).unwrap_or(rest.len());
    let (name, after) = rest.split_at(name_end);
    let (operator, value) = if let Some(value) = after.strip_prefix(">=") {
        ("$gte", value)
    } else if let Some(value) = after.strip_prefix("<=") {
        ("$lte", value)
    } else if let Some(value) = after.strip_prefix('>') {
        ("$gt", value)
    } else if let Some(value) = after.strip_prefix('<') {
        ("$lt", value)
    } else if let Some(value) = after.strip_prefix("!=") {
        ("$ne", value)
    } else if let Some(value) = after.strip_prefix('=') {
        ("$eq", value)
    } else {
        ("$exists", after)
    };
    Some((negated, name, operator, value))
}

/// The value of a text of the query string : a number, a boolean, a date, a regular expression, a list, or the
/// text itself.
fn parse_value(value: &str) -> Bson {
    // name(value) : the value read as the named type.
    if let Some((name, inner)) = value.strip_suffix(')').and_then(|value| value.split_once('('))
        && !inner.contains(')')
    {
        match name {
            "boolean" => return Bson::Boolean(inner == "true"),
            "date" => return date_value(inner),
            "null" => return Bson::Null,
            "number" => return json5::number_value(string_to_number(inner)),
            "regex" => return regex(inner, ""),
            "string" => return Bson::String(inner.to_owned()),
            "lowercase" => return Bson::String(inner.to_lowercase()),
            "int" => return parse_int(inner),
            _ => {}
        }
    }

    // Several values : regular expressions one after the other, or texts separated by commas.
    let regexes = regex_literals(value);
    let parts: Vec<&str> = if regexes.is_empty() { value.split(',').collect() } else { regexes };
    if parts.len() > 1 {
        return Bson::Array(parts.into_iter().map(parse_value).collect());
    }

    if let Some((pattern, flags)) = whole_regex_literal(value) {
        return regex(pattern, flags);
    }
    match value {
        "true" => return Bson::Boolean(true),
        "false" => return Bson::Boolean(false),
        "null" => return Bson::Null,
        _ => {}
    }

    // A number, unless it is beyond what a number holds exactly or written with leading zeros.
    let number = string_to_number(value);
    let leading_zeros =
        value.as_bytes().first() == Some(&b'0') && value.as_bytes().get(1).is_some_and(u8::is_ascii_digit);
    if !number.is_nan() && number.abs() <= 9_007_199_254_740_991.0 && !leading_zeros {
        return json5::number_value(number);
    }

    if looks_like_date(value) {
        return date_value(value);
    }
    Bson::String(value.to_owned())
}

fn date_value(text: &str) -> Bson {
    // What JavaScript can not read is an invalid date, which is written as null.
    date::parse(text).map_or(Bson::Null, |millis| Bson::DateTime(bson::DateTime::from_millis(millis)))
}

/// `parseInt(text, 10)`
fn parse_int(text: &str) -> Bson {
    let text = text.trim_start_matches(am_value::js::number::is_js_white_space);
    let (sign, digits) = match text.as_bytes().first() {
        Some(b'-') => (-1.0, &text[1..]),
        Some(b'+') => (1.0, &text[1..]),
        _ => (1.0, text),
    };
    let length = digits.bytes().take_while(u8::is_ascii_digit).count();
    if length == 0 {
        return Bson::Double(f64::NAN);
    }
    json5::number_value(sign * digits[..length].parse::<f64>().unwrap_or(f64::NAN))
}

/// `value.match(/\/.*?\/(?:[igm]*)/g)` : every `/.../flags` in the text.
fn regex_literals(value: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(start) = value[from..].find('/').map(|at| at + from) {
        let Some(end) = value[start + 1..].find('/').map(|at| at + start + 1) else { break };
        let flags = value[end + 1..].bytes().take_while(|byte| matches!(byte, b'i' | b'g' | b'm')).count();
        found.push(&value[start..=end + flags]);
        from = end + 1 + flags;
    }
    found
}

/// `/^\/(.*)\/([igm]*)$/` : the text is one regular expression.
fn whole_regex_literal(value: &str) -> Option<(&str, &str)> {
    let inner = value.strip_prefix('/')?;
    let end = inner.rfind('/')?;
    let flags = &inner[end + 1..];
    flags.bytes().all(|byte| matches!(byte, b'i' | b'g' | b'm')).then_some((&inner[..end], flags))
}

/// The date texts `api-query-params` reads as dates : `2024-02`, `2024-02-29`, with a time after `T` or a space,
/// with `Z` or `+05:30`.
fn looks_like_date(value: &str) -> bool {
    let bytes = value.as_bytes();
    let digit = |at: usize| bytes.get(at).is_some_and(u8::is_ascii_digit);
    let two = |at: usize, low: u32, high: u32| -> bool {
        digit(at)
            && digit(at + 1)
            && (low..=high).contains(&(u32::from(bytes[at] - b'0') * 10 + u32::from(bytes[at + 1] - b'0')))
    };
    if !(matches!(bytes.first(), Some(b'1' | b'2')) && digit(1) && digit(2) && digit(3)) {
        return false;
    }
    if bytes.get(4) != Some(&b'-') || !two(5, 1, 12) {
        return false;
    }
    let mut at = 7;
    if bytes.get(at) == Some(&b'-') && two(at + 1, 1, 31) {
        at += 3;
    }
    if matches!(bytes.get(at), Some(b'T' | b' ')) {
        at += 1;
    }
    if two(at, 0, 23) && bytes.get(at + 2) == Some(&b':') && two(at + 3, 0, 59) {
        at += 5;
        if bytes.get(at) == Some(&b':') && two(at + 1, 0, 59) {
            at += 3;
            if bytes.get(at) == Some(&b'.') && digit(at + 1) {
                at += 1;
                while digit(at) {
                    at += 1;
                }
            }
        }
        if bytes.get(at) == Some(&b'Z') {
            at += 1;
        } else if matches!(bytes.get(at), Some(b'+' | b'-'))
            && digit(at + 1)
            && digit(at + 2)
            && bytes.get(at + 3) == Some(&b':')
            && digit(at + 4)
            && digit(at + 5)
        {
            at += 6;
        }
    }
    at == bytes.len()
}

fn add_condition(filter: &mut Document, negated: bool, key: &str, operator: &str, value: Bson) -> Outcome<()> {
    // A name which holds nothing yet, or something which counts as nothing, starts as an empty condition.
    match filter.get(key) {
        Some(existing) if is_truthy(existing) => {
            if let Bson::String(text) = existing {
                let text = text.clone();
                filter.insert(key, doc! { "$eq": text });
            }
        }
        _ => {
            filter.insert(key, Document::new());
        }
    }
    let Some(Bson::Document(condition)) = filter.get_mut(key) else {
        // The package writes a property on a number or a boolean here, which JavaScript refuses.
        let existing = filter.get(key).map(to_text).unwrap_or_default();
        return Err(Thrown::exception(format!(
            "Cannot create property '{operator}' on {} '{existing}'",
            type_of_name(filter.get(key))
        )));
    };

    if let Bson::Array(_) = value {
        condition.insert(if operator == "$ne" { "$nin" } else { "$in" }, value);
    } else if operator == "$exists" {
        condition.insert(operator, !negated);
    } else if operator == "$eq" && condition.is_empty() {
        filter.insert(key, value);
    } else if operator == "$ne" && type_of(&value) == "object" && !matches!(value, Bson::Null) {
        condition.insert("$not", value);
    } else {
        condition.insert(operator, value);
    }
    Ok(())
}

fn type_of_name(value: Option<&Bson>) -> &'static str {
    value.map_or("undefined", type_of)
}

/// `+a,-b,c` as `{a: plus, b: minus, c: plus}`.
fn unaries(text: &str, plus: i32, minus: i32) -> Document {
    let mut result = Document::new();
    for unary in text.split(',') {
        let (value, name) = match unary.as_bytes().first() {
            Some(b'-') => (minus, &unary[1..]),
            Some(b'+') => (plus, &unary[1..]),
            _ => (plus, unary),
        };
        // `.` of the pattern does not cross a line.
        let name = name.split(['\n', '\r', '\u{2028}', '\u{2029}']).next().unwrap_or_default();
        result.insert(name.trim_matches(am_value::js::number::is_js_white_space), value);
    }
    result
}

/// The selection : an object as JSON, or `a,-b`. Including and excluding at once keeps the excluded ones only,
/// `_id` aside.
fn projection_of(text: &str) -> Document {
    let mut fields = match am_value::json::parse(text) {
        Ok(Bson::Document(fields)) => fields,
        Ok(Bson::Array(items)) if !items.is_empty() => {
            items.into_iter().enumerate().map(|(index, item)| (index.to_string(), item)).collect()
        }
        _ => unaries(text, 1, 0),
    };
    let is = |value: &Bson, number: f64| am_value::js::value::as_number(value) == Some(number);
    let includes = fields.iter().any(|(key, value)| key != "_id" && is(value, 1.0));
    let excludes = fields.iter().any(|(key, value)| key != "_id" && is(value, 0.0));
    if includes && excludes {
        let included: Vec<String> =
            fields.iter().filter(|(_, value)| is(value, 1.0)).map(|(key, _)| key.clone()).collect();
        for key in included {
            fields.remove(&key);
        }
    }
    fields
}

#[cfg(test)]
mod tests {
    use bson::bson;

    use super::*;

    fn context() -> Context {
        Context { family: Some(Family::Documents), max_rows: 1e14 }
    }

    fn read_query(query: Document) -> Outcome<Document> {
        let mut query = query;
        read(&mut query, &[], context())
    }

    #[test]
    fn no_query_is_read_as_the_whole_way_reads_it() {
        for family in [None, Some(Family::Documents), Some(Family::Sql)] {
            for max_rows in [1.0, 100.0, 2_147_483_648.0, 1e14] {
                let context = Context { family, max_rows };
                let at_once = read(&mut Document::new(), &[], context).expect("nothing to refuse");
                let whole = read_what_was_sent(&mut Document::new(), &[], context).expect("nothing to refuse");
                // The texts say the order of the names and the types of the values too.
                assert_eq!(format!("{at_once:?}"), format!("{whole:?}"));
            }
        }
    }

    #[test]
    fn values_are_read_as_what_they_look_like() {
        assert_eq!(parse_value("5"), bson!(5));
        assert_eq!(parse_value("5.5"), bson!(5.5));
        assert_eq!(parse_value(""), bson!(0));
        assert_eq!(parse_value("007"), bson!("007"));
        assert_eq!(parse_value("9007199254740993"), bson!("9007199254740993"));
        assert_eq!(parse_value("true"), bson!(true));
        assert_eq!(parse_value("null"), bson!(null));
        assert_eq!(parse_value("abc"), bson!("abc"));
        assert_eq!(parse_value("a,5,true"), bson!(["a", 5, true]));
        assert_eq!(parse_value("string(5)"), bson!("5"));
        assert_eq!(parse_value("int(12abc)"), bson!(12));
        assert_eq!(parse_value("lowercase(ABC)"), bson!("abc"));
        assert_eq!(parse_value("boolean(yes)"), bson!(false));
        assert_eq!(parse_value("/^a/i"), regex("^a", "i"));
        assert_eq!(parse_value("2024-02-29"), Bson::DateTime(bson::DateTime::from_millis(1_709_164_800_000)));
        assert_eq!(parse_value("2024-02-29T10:20:30Z"), Bson::DateTime(bson::DateTime::from_millis(1_709_202_030_000)));
        assert_eq!(parse_value("2024-13-45"), bson!("2024-13-45"));
        let Bson::Array(regexes) = parse_value("/a/i,/b/") else { panic!("two regular expressions") };
        assert_eq!(regexes.len(), 2);
    }

    #[test]
    fn names_carry_their_operator() {
        assert_eq!(split("a=5"), Some((false, "a", "$eq", "5")));
        assert_eq!(split("a>=5"), Some((false, "a", "$gte", "5")));
        assert_eq!(split("a>5"), Some((false, "a", "$gt", "5")));
        assert_eq!(split("a<=5"), Some((false, "a", "$lte", "5")));
        assert_eq!(split("a!=5"), Some((false, "a", "$ne", "5")));
        assert_eq!(split("a"), Some((false, "a", "$exists", "")));
        assert_eq!(split("!a"), Some((true, "a", "$exists", "")));
        assert_eq!(split("a.b=x=y"), Some((false, "a.b", "$eq", "x=y")));
        assert_eq!(split("="), None);
    }

    #[test]
    fn a_query_string_becomes_a_query() {
        let result = read_query(doc! {
            "find": "{age:{$gt:5}}", "name": "/^a/i", "city!": "x,y", "zip>5": "", "pin>": "7", "active": "true", "!gone": "",
            "sort": " -age , name", "limit": "10", "skip": "20", "select": "name, -age",
        })
        .expect("a valid query");
        assert_eq!(
            result.get_document("find").expect("find"),
            &doc! {
                "age": { "$gt": 5 },
                "name": regex("^a", "i"),
                "city": { "$nin": ["x", "y"] },
                "zip": { "$gt": 5 },
                "pin": { "$gte": 7 },
                "active": true,
                "gone": { "$exists": false },
            }
        );
        assert_eq!(result.get("sort"), Some(&bson!({ "age": -1, "name": 1 })));
        assert_eq!(result.get("limit"), Some(&bson!(10)));
        assert_eq!(result.get("skip"), Some(&bson!(20)));
        // Including and excluding at once : what is excluded stays.
        assert_eq!(result.get("select"), Some(&bson!({ "age": 0 })));
    }

    #[test]
    fn nothing_sent_is_everything() {
        let result = read_query(doc! {}).expect("a valid query");
        assert_eq!(result.get("find"), Some(&bson!({})));
        assert_eq!(result.get("skip"), Some(&bson!(0)));
        assert_eq!(result.get("limit"), Some(&Bson::Double(1e14)));
        assert_eq!(result.get("sort"), Some(&Bson::Undefined));
        assert!(!result.contains_key("deep"));
    }

    #[test]
    fn objects_as_json5_are_taken_for_select_and_sort() {
        let result =
            read_query(doc! { "select": "{name:1,'address.city':1}", "sort": "{age:-1}" }).expect("a valid query");
        assert_eq!(result.get("select"), Some(&bson!({ "name": 1, "address.city": 1 })));
        assert_eq!(result.get("sort"), Some(&bson!({ "age": -1 })));
    }

    #[test]
    fn deep_is_a_list_of_names_or_json5() {
        let result = read_query(doc! { "deep": "city_id, state_id" }).expect("a valid query");
        assert_eq!(result.get("deep"), Some(&bson!(["city_id", "state_id"])));
        let result = read_query(doc! { "deep": "[{s_key:'city_id',select:'name'},{}]" }).expect("a valid query");
        assert_eq!(result.get("deep"), Some(&bson!([{ "s_key": "city_id", "select": "name" }])));
        let result = read_query(doc! { "deep[]": "{s_key:'city_id'}" }).expect("a valid query");
        assert_eq!(result.get("deep"), Some(&bson!([{ "s_key": "city_id" }])));
    }

    #[test]
    fn what_is_not_valid_is_refused_with_the_words_of_the_schemas() {
        let Err(Thrown::Errors(errors)) = read_query(doc! { "find": "{age:" }) else { panic!("refused") };
        assert_eq!(errors[0].get_i32("code").ok(), Some(400));
        let Err(Thrown::Errors(errors)) = read_query(doc! { "limit": "0" }) else { panic!("refused") };
        assert_eq!(
            errors[0].get_str("message").ok(),
            Some("You can provide limit value as positive number greater than or equal to 1.")
        );
    }

    #[test]
    fn empty_values_are_filters_for_sql() {
        let mut query = doc! { "name": "", "age>": "", "city": "x" };
        let sql = Context { family: Some(Family::Sql), ..context() };
        let result = read(&mut query, &[], sql).expect("a valid query");
        assert_eq!(result.get_document("find").expect("find"), &doc! { "age": { "$gt": 0 }, "city": "x", "name": "" });

        let mut query = doc! { "name": "" };
        let result = read(&mut query, &[], context()).expect("a valid query");
        assert_eq!(result.get_document("find").expect("find"), &doc! { "name": { "$exists": true } });
    }

    #[test]
    fn one_row_takes_only_select_and_deep() {
        let query = bson!({ "select": "name", "find": "{a:1}", "limit": "5", "throwErrorIfRecordNotFound": "true" });
        let result = read_select_and_deep(&query, context()).expect("a valid query");
        assert_eq!(result.get("find"), Some(&bson!({})));
        assert_eq!(result.get("select"), Some(&bson!({ "name": 1 })));
        assert_eq!(result.get("throwErrorIfRecordNotFound"), Some(&bson!(true)));
        let result = read_select_and_deep(&Bson::Undefined, context()).expect("a valid query");
        assert_eq!(result.get("select"), Some(&Bson::Undefined));
        assert_eq!(result.get("throwErrorIfRecordNotFound"), Some(&bson!(false)));
    }

    #[test]
    fn booleans_of_texts() {
        for (text, expected) in [
            ("true", true),
            ("false", false),
            ("FALSE ", true),
            ("no", false),
            ("0", false),
            ("1", true),
            ("", false),
            (" no ", false),
        ] {
            assert_eq!(to_boolean(&Bson::String(text.to_owned())), expected, "{text:?}");
        }
        assert!(!to_boolean(&Bson::Undefined));
        assert!(to_boolean(&bson!(1)));
    }
}
