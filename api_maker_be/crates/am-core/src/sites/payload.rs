//! Example bodies of APIs, for the page which tries them
//! (`GeneratePayloadForAPIUtils`, `GetJSONFromDbSchema`, `POST /api/sites/instances/generate-payload-for-api`).
//!
//! A row of a schema gets a value for each column, made up by `@faker-js/faker` (7.6) in the Node.js backend : the
//! name of the column is compared with the names of the functions of faker (`string-similarity`), and the first which
//! is close enough and gives a value of the type of the column gives it. Which functions there are, in which order,
//! what each gives and values it gave are in `assets/faker_table.json` (read from faker 7.6.0 itself) : the same
//! function is picked here, and one of its values. The values are made at random in both backends.

use std::sync::Arc;

use bson::{Bson, Document, doc, oid::ObjectId};

use am_value::js::value::{is_truthy, to_number, to_text};

use crate::app::App;
use crate::error::Thrown;
use crate::request::ApiRequest;
use crate::sites::hooks::common::{js_error, read_of_nothing};

/// What a call of a function of faker without arguments gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Text,
    Number,
    Date,
    InvalidDate,
    /// A list (`betweens` : three dates).
    List,
    Object,
    Boolean,
    Nothing,
    /// An error, which `GetJSONFromDbSchema` catches.
    Throws,
}

/// A function of a module of faker.
#[derive(Debug)]
struct Function {
    key: String,
    kind: Kind,
    samples: Vec<Bson>,
}

/// The modules of faker, in the order of `assets/faker_table.json` : kept while payloads are made ([`crate::kept`]).
static FAKER: crate::kept::Kept<Vec<(String, Vec<Function>)>> = crate::kept::Kept::new(|| {
    let table: serde_json::Value =
        serde_json::from_str(&am_packed::packed!("assets/faker_table.json").text()).unwrap_or_default();
    let mut modules = Vec::new();
    if let Some(serde_json::Value::Object(listed)) = table.get("modules") {
        for (name, functions) in listed {
            let functions = functions
                .as_array()
                .map(|functions| {
                    functions
                        .iter()
                        .map(|function| Function {
                            key: function.get("key").and_then(serde_json::Value::as_str).unwrap_or_default().to_owned(),
                            kind: match function.get("kind").and_then(serde_json::Value::as_str).unwrap_or_default() {
                                "string" => Kind::Text,
                                "number" => Kind::Number,
                                "date" => Kind::Date,
                                "invalid-date" => Kind::InvalidDate,
                                "array" => Kind::List,
                                "object" => Kind::Object,
                                "boolean" => Kind::Boolean,
                                "throws" => Kind::Throws,
                                _ => Kind::Nothing,
                            },
                            samples: function
                                .get("samples")
                                .and_then(serde_json::Value::as_array)
                                .map(|samples| samples.iter().map(sample_value).collect())
                                .unwrap_or_default(),
                        })
                        .collect()
                })
                .unwrap_or_default();
            modules.push((name.clone(), functions));
        }
    }
    modules
});

/// A value of the table : a text, a number or a boolean.
fn sample_value(value: &serde_json::Value) -> Bson {
    match value {
        serde_json::Value::String(text) => Bson::String(text.clone()),
        serde_json::Value::Number(number) => am_value::json5::number_value(number.as_f64().unwrap_or_default()),
        serde_json::Value::Bool(flag) => Bson::Boolean(*flag),
        _ => Bson::Null,
    }
}

/// The modules a column of text or of numbers looks into (`fakerObjects`).
const FAKER_OBJECTS: [&str; 13] = [
    "name", "address", "company", "commerce", "database", "finance", "hacker", "helpers", "image", "internet",
    "system", "lorem", "phone",
];
/// The rows of a list when the request says no number (`GENERATE_OBJECTS_IN_ARRAY`).
const ROWS_OF_A_LIST: f64 = 2.0;

/// `Math.floor(Math.random() * length)`
fn random_index(length: usize) -> usize {
    #[expect(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "an index of a short list"
    )]
    let at = (crate::chance::math_random() * length as f64).floor() as usize;
    at.min(length.saturating_sub(1))
}

/// A value a function of faker gave.
fn sample(module: &str, key: &str) -> Bson {
    let faker = FAKER.value();
    let function = faker
        .iter()
        .find(|(name, _)| name == module)
        .and_then(|(_, functions)| functions.iter().find(|function| function.key == key));
    match function {
        Some(function) if !function.samples.is_empty() => {
            function.samples[random_index(function.samples.len())].clone()
        }
        _ => Bson::String(String::new()),
    }
}

/// `faker.datatype.number({ min, max })` : a whole number from `min` (0) to `max` (`min + 99999`).
fn number(min: Option<f64>, max: Option<f64>) -> Result<f64, Thrown> {
    let min = min.unwrap_or(0.0);
    let max = max.unwrap_or(min + 99999.0);
    if max < min {
        return Err(js_error(
            "FakerError",
            format!("Max {} should be greater than min {}.", js_number(max), js_number(min)),
        ));
    }
    Ok((crate::chance::math_random() * (max + 1.0 - min) + min).floor())
}

fn js_number(value: f64) -> String {
    am_value::js::number::number_to_string(value)
}

/// A number of a column as JSON keeps it : a whole number when it is one.
fn number_value(value: f64) -> Bson {
    am_value::json5::number_value(value)
}

/// A date : `JSON.stringify` writes it as its text, `typeof` says `object`.
fn iso(millis: i64) -> Bson {
    Bson::DateTime(bson::DateTime::from_millis(millis))
}

/// `Invalid Date` : an object, which JSON writes as `null`.
fn invalid_date() -> Bson {
    Bson::DateTime(bson::DateTime::from_millis(i64::MAX))
}

fn now() -> i64 {
    bson::DateTime::now().timestamp_millis()
}

const DAY: f64 = 24.0 * 3600.0 * 1000.0;

/// What a function of the dates of faker gives, called without arguments.
fn date_of(key: &str) -> Result<Bson, Thrown> {
    #[expect(clippy::cast_possible_truncation, reason = "milliseconds")]
    let moved = |range: f64| -> Result<i64, Thrown> { Ok(number(Some(1000.0), Some(range))? as i64) };
    Ok(match key {
        "past" => iso(now() - moved(365.0 * DAY)?),
        "future" => iso(now() + moved(365.0 * DAY)?),
        "recent" => iso(now() - moved(DAY)?),
        "soon" => iso(now() + moved(DAY)?),
        // An age from 18 to 80 years.
        "birthdate" => {
            #[expect(clippy::cast_possible_truncation, reason = "milliseconds")]
            let back = number(Some(18.0 * 365.25 * DAY), Some(80.0 * 365.25 * DAY))? as i64;
            iso(now() - back)
        }
        // Between now and now.
        "between" => iso(now()),
        "betweens" => Bson::Array(vec![iso(now()), iso(now()), iso(now())]),
        _ => iso(now()),
    })
}

/// `faker.lorem.sentence(words)` : the words with a capital letter and a full stop.
fn sentence(words: f64) -> String {
    let mut out = Vec::new();
    let mut count = 0.0;
    while count < words {
        out.push(to_text(&sample("lorem", "word")));
        count += 1.0;
    }
    let text = out.join(" ");
    let mut chars = text.chars();
    let first = chars.next().map(|first| first.to_uppercase().collect::<String>()).unwrap_or_default();
    format!("{first}{}.", chars.as_str())
}

/// `faker.phone.phoneNumber('9#########')`
fn phone_of_digits() -> String {
    let mut text = String::from("9");
    for _ in 0..9 {
        text.push(char::from(b'0' + u8::try_from(random_index(10)).unwrap_or(0)));
    }
    text
}

/// `compareTwoStrings` of `string-similarity` (4.0) : the share of the pairs of letters two texts have in common.
fn similarity(first: &str, second: &str) -> f64 {
    let first: Vec<u16> =
        first.chars().filter(|c| !am_value::js::value::is_space(*c)).collect::<String>().encode_utf16().collect();
    let second: Vec<u16> =
        second.chars().filter(|c| !am_value::js::value::is_space(*c)).collect::<String>().encode_utf16().collect();
    if first == second {
        return 1.0;
    }
    if first.len() < 2 || second.len() < 2 {
        return 0.0;
    }
    let mut pairs: std::collections::HashMap<(u16, u16), usize> = std::collections::HashMap::new();
    for pair in first.windows(2) {
        *pairs.entry((pair[0], pair[1])).or_default() += 1;
    }
    let mut common = 0_usize;
    for pair in second.windows(2) {
        if let Some(count) = pairs.get_mut(&(pair[0], pair[1]))
            && *count > 0
        {
            *count -= 1;
            common += 1;
        }
    }
    #[expect(clippy::cast_precision_loss, reason = "lengths of names")]
    let share = 2.0 * common as f64 / (first.len() + second.len() - 2) as f64;
    share
}

/// `String.prototype.toLowerCase` and `indexOf` of a name and the name of a function.
fn close(column: &str, function: &str) -> bool {
    similarity(column, function) >= 0.5 || column.contains(function) || function.contains(column)
}

/// The type of a value as the column wants it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wanted {
    Text,
    Number,
    Date,
}

/// `getStringValueFromFakerObjects` : the value of a column of text, of numbers or of dates.
fn faker_value(
    modules: &[&str],
    column: &str,
    validations: &Document,
    generator: Option<&Document>,
    wanted: Wanted,
) -> Result<Bson, Thrown> {
    if wanted == Wanted::Text {
        if validations.get("email").is_some_and(is_truthy) {
            return Ok(sample("internet", "email"));
        }
        match generator
            .and_then(|generator| generator.get("valueGeneratorType"))
            .filter(|kind| is_truthy(kind))
            .map(to_text)
            .as_deref()
        {
            Some("ObjectID") => return Ok(Bson::String(ObjectId::new().to_hex())),
            Some("GUID_UUID") => return Ok(Bson::String(uuid::Uuid::new_v4().to_string())),
            Some("ULID") => return Ok(Bson::String(crate::instance::to_row::ulid())),
            Some("ShortUUID") => return Ok(Bson::String(crate::instance::to_row::short_id())),
            _ => {}
        }
    }
    // The first function whose name is close to the name of the column and gives a value of its type.
    let mut value = Bson::Undefined;
    let faker = FAKER.value();
    for module in modules {
        if is_truthy(&value) {
            break;
        }
        let Some((_, functions)) = faker.iter().find(|(name, _)| name == module) else { continue };
        for function in functions {
            if !close(column, &function.key.to_lowercase()) {
                continue;
            }
            value = match (function.kind, wanted) {
                (Kind::Text, Wanted::Text) | (Kind::Number, Wanted::Number) => sample(module, &function.key),
                (Kind::Date | Kind::List, Wanted::Date) => date_of(&function.key)?,
                (Kind::InvalidDate, Wanted::Date) => invalid_date(),
                (Kind::Object, Wanted::Date) => Bson::Null,
                _ => Bson::Undefined,
            };
            if is_truthy(&value) {
                break;
            }
        }
    }
    // What none gave.
    if !is_truthy(&value) {
        value = match wanted {
            Wanted::Text => {
                let mut made = Bson::Undefined;
                if column.contains("name") {
                    made = sample("name", "firstName");
                } else if column.contains("mobile") || column.contains("phone") {
                    made = sample("phone", "phoneNumber");
                } else if column.contains("email") {
                    made = sample("internet", "email");
                }
                if is_truthy(&made) { made } else { sample("lorem", "word") }
            }
            Wanted::Number => {
                let mut made = Bson::Undefined;
                if column.contains("mobile") || column.contains("phone") {
                    made = Bson::String(phone_of_digits());
                }
                if is_truthy(&made) {
                    made
                } else {
                    let bound = |key: &str| {
                        validations
                            .get(key)
                            .filter(|value| !matches!(value, Bson::Null | Bson::Undefined))
                            .map(to_number)
                    };
                    number_value(number(bound("min"), bound("max"))?)
                }
            }
            Wanted::Date => date_of("recent")?,
        };
    }
    // What the validations of the column ask.
    if is_truthy(&value) {
        match wanted {
            Wanted::Text => {
                let original = to_text(&value);
                let length = original.encode_utf16().count();
                let min_length = validations.get("minLength").filter(|value| is_truthy(value)).map(to_number);
                let max_length = validations.get("maxLength").filter(|value| is_truthy(value)).map(to_number);
                #[expect(
                    clippy::cast_precision_loss,
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "lengths of texts"
                )]
                {
                    if let Some(min_length) = min_length.filter(|min_length| (length as f64) < *min_length) {
                        value = Bson::String(prefix(&sentence(min_length / 3.0), min_length.max(0.0) as usize));
                    }
                    if let Some(max_length) = max_length.filter(|max_length| (length as f64) > *max_length) {
                        value = Bson::String(prefix(&original, max_length.max(0.0) as usize));
                    }
                }
            }
            Wanted::Number => {
                let current = to_number(&value);
                let bound = |key: &str| validations.get(key).filter(|value| is_truthy(value)).map(to_number);
                let (min, max) = (bound("min"), bound("max"));
                if max.is_some_and(|max| current > max) || min.is_some_and(|min| current < min) {
                    // `Math.min(v.min || null, v.max || null)`
                    let (low, high) = (min.unwrap_or(0.0), max.unwrap_or(0.0));
                    value = number_value(number(Some(low.min(high)), Some(low.max(high)))?);
                }
            }
            Wanted::Date => {
                let bound = |key: &str| {
                    validations.get(key).filter(|value| is_truthy(value)).and_then(am_value::moment::parse_iso)
                };
                let current = match &value {
                    Bson::DateTime(date) if date.timestamp_millis() != i64::MAX => Some(date.timestamp_millis()),
                    _ => None,
                };
                if let Some(current) = current {
                    let (min, max) = (bound("min"), bound("max"));
                    if max.is_some_and(|max| current > max) || min.is_some_and(|min| current < min) {
                        let from = min.unwrap_or_else(now);
                        let to = max.unwrap_or_else(now);
                        // `faker.date.between` : an error when the end comes first, which is caught and logged.
                        #[expect(
                            clippy::cast_precision_loss,
                            clippy::cast_possible_truncation,
                            reason = "milliseconds"
                        )]
                        if to >= from
                            && let Ok(moved) = number(None, Some((to - from) as f64))
                        {
                            value = iso(from + moved as i64);
                        }
                    }
                }
            }
        }
    }
    Ok(value)
}

/// `substr(0, length)` : the first UTF-16 units of a text.
fn prefix(text: &str, length: usize) -> String {
    let units: Vec<u16> = text.encode_utf16().take(length).collect();
    String::from_utf16_lossy(&units)
}

/// `getTypeAndValidation`
fn type_and_validations(property: &Bson) -> (Bson, Document, Option<Document>) {
    match property {
        Bson::String(kind) => (Bson::String(kind.clone()), Document::new(), None),
        Bson::Document(property) => {
            let kind = match property.get("__type") {
                Some(Bson::Array(kinds)) if !kinds.is_empty() => kinds[0].clone(),
                Some(kind) => kind.clone(),
                None => Bson::Undefined,
            };
            let validations = property.get_document("validations").cloned().unwrap_or_default();
            let generator = property.get_document("isAutoGenerateByAM").ok().cloned();
            (kind, validations, generator)
        }
        _ => (Bson::Undefined, Document::new(), None),
    }
}

/// `getValueOfType`
fn value_of_type(
    column: &str,
    kind: &Bson,
    validations: &Document,
    generator: Option<&Document>,
) -> Result<Bson, Thrown> {
    if let Some(Bson::Array(values)) =
        validations.get("enum").filter(|values| matches!(values, Bson::Array(list) if !list.is_empty()))
    {
        return Ok(values[random_index(values.len())].clone());
    }
    let lower = column.to_lowercase();
    Ok(match kind.as_str() {
        Some("string") => faker_value(&FAKER_OBJECTS, &lower, validations, generator, Wanted::Text)?,
        Some("number") => faker_value(&FAKER_OBJECTS, &lower, validations, generator, Wanted::Number)?,
        Some("boolean") => Bson::Boolean(random_index(2) == 1),
        Some("objectId") => Bson::ObjectId(ObjectId::new()),
        Some("date") => faker_value(&["date"], &lower, validations, generator, Wanted::Date)?,
        Some("file" | "files") => Bson::Null,
        Some("json") => Bson::Document(doc! { "color": "red", "sizes": [1, 2] }),
        _ => Bson::Undefined,
    })
}

/// `setValueInJsonObj` : every column gets a value.
fn set_value(column: &str, property: &Bson, row: &mut Document, in_list: bool) -> Result<(), Thrown> {
    let (kind, validations, generator) = type_and_validations(property);
    let value = if in_list {
        if matches!(kind.as_str(), Some("file" | "files")) {
            Bson::Null
        } else {
            #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "from 2 to 6")]
            let size = number(Some(2.0), Some(6.0))? as usize;
            let mut values = Vec::with_capacity(size);
            for _ in 0..size {
                values.push(value_of_type(column, &kind, &validations, generator.as_ref())?);
            }
            Bson::Array(values)
        }
    } else {
        value_of_type(column, &kind, &validations, generator.as_ref())?
    };
    row.insert(column, value);
    Ok(())
}

/// The keys of an object in the order of JavaScript : the indexes of a list first.
fn keys_of(properties: &Bson) -> Vec<(String, Bson)> {
    let pairs: Vec<(String, Bson)> = match properties {
        Bson::Document(properties) => properties.iter().map(|(key, value)| (key.clone(), value.clone())).collect(),
        Bson::Array(items) => items.iter().enumerate().map(|(at, value)| (at.to_string(), value.clone())).collect(),
        Bson::String(text) => {
            text.chars().enumerate().map(|(at, c)| (at.to_string(), Bson::String(c.to_string()))).collect()
        }
        _ => Vec::new(),
    };
    let (mut indexes, others): (Vec<_>, Vec<_>) =
        pairs.into_iter().partition(|(key, _)| am_value::json::array_index(key).is_some());
    indexes.sort_by_key(|(key, _)| am_value::json::array_index(key));
    indexes.into_iter().chain(others).collect()
}

/// Whether a property of a schema is a column which gets no value (made by the database or by API Maker, or
/// virtual).
fn skipped(property: &Document) -> bool {
    ["isAutoIncrementByDB", "isAutoIncrementByAM", "isVirtualField"]
        .iter()
        .any(|key| property.get(*key).is_some_and(is_truthy))
}

/// `fillJsonObject`
fn fill(properties: &Bson, row: &mut Document) -> Result<(), Thrown> {
    for (column, property) in keys_of(properties) {
        match &property {
            Bson::Array(list) => {
                let Some(first) = list.first().filter(|first| is_truthy(first)) else { continue };
                match first {
                    Bson::Document(inner) if inner.get("__type").is_some_and(is_truthy) => {
                        if skipped(inner) {
                            continue;
                        }
                        set_value(&column, first, row, true)?;
                    }
                    Bson::Document(_) | Bson::Array(_) => {
                        let mut inner = Document::new();
                        fill(first, &mut inner)?;
                        row.insert(column, Bson::Array(vec![Bson::Document(inner)]));
                    }
                    other => set_value(&column, other, row, true)?,
                }
            }
            Bson::Null => return Err(read_of_nothing("null", "__type")),
            Bson::Document(inner) if !inner.get("__type").is_some_and(is_truthy) => {
                let mut nested = Document::new();
                fill(&property, &mut nested)?;
                row.insert(column, nested);
            }
            Bson::Document(inner) => {
                if skipped(inner) {
                    continue;
                }
                set_value(&column, &property, row, false)?;
            }
            other => set_value(&column, other, row, false)?,
        }
    }
    Ok(())
}

/// `GetJSONFromDbSchema.main` : a row (`SINGLE`) or rows (`ARRAY`, `rows` of them, two by default) of the columns
/// of a schema, `undefined` for another kind.
pub(crate) fn rows_of(properties: Option<&Bson>, kind: &Bson, rows: &Bson) -> Result<Bson, Thrown> {
    let properties = properties.filter(|properties| is_truthy(properties));
    match kind.as_str() {
        Some("SINGLE") => {
            let mut row = Document::new();
            if let Some(properties) = properties {
                fill(properties, &mut row)?;
            }
            Ok(Bson::Document(row))
        }
        Some("ARRAY") => {
            let mut list = Vec::new();
            let Some(properties) = properties else { return Ok(Bson::Array(list)) };
            let count = if is_truthy(rows) { to_number(rows) } else { ROWS_OF_A_LIST };
            let mut made = 0.0;
            while made < count {
                let mut row = Document::new();
                fill(properties, &mut row)?;
                list.push(Bson::Document(row));
                made += 1.0;
            }
            Ok(Bson::Array(list))
        }
        _ => Ok(Bson::Undefined),
    }
}

/// `{ ...value }` : the keys of an object, or the indexes of a list.
fn spread(value: &Bson) -> Document {
    keys_of(value).into_iter().collect()
}

/// `Object.keys(value)[at] || fallback` : the `TypeError` of nothing.
fn key_at(value: &Bson, at: usize, fallback: &str) -> Result<String, Thrown> {
    if matches!(value, Bson::Null | Bson::Undefined) {
        return Err(js_error("TypeError", "Cannot convert undefined or null to object"));
    }
    Ok(keys_of(value)
        .get(at)
        .filter(|(key, _)| !key.is_empty())
        .map_or_else(|| fallback.to_owned(), |(key, _)| key.clone()))
}

/// `getDefaultJsonFromSchema` : the example body of an API of a kind.
///
/// # Errors
///
/// What JavaScript throws for a user or an API which is not there, `Unable to generate mock data` for a kind
/// without examples, an instance or a schema which can not be read.
pub(crate) async fn example(
    app: &Arc<App>,
    user: Option<&Document>,
    category: &Bson,
    api: &Bson,
    kind: &Bson,
    rows: &Bson,
) -> Result<Bson, Thrown> {
    let Some(user) = user else { return Err(read_of_nothing("null", "apiPath")) };
    let api_path = user.get("apiPath").map(to_text).unwrap_or_default();
    let field = |key: &str| -> Result<Bson, Thrown> {
        match api {
            Bson::Document(api) => Ok(api.get(key).cloned().unwrap_or(Bson::Undefined)),
            Bson::Null => Err(read_of_nothing("null", key)),
            Bson::Undefined => Err(read_of_nothing("undefined", key)),
            _ => Ok(Bson::Undefined),
        }
    };
    let category = category.as_str().unwrap_or_default();
    if category == "INSTANCES" {
        let method = field("requestMethod")?;
        if matches!(method.as_str(), Some("POST" | "PUT")) && is_truthy(&field("isHavingBody")?) {
            return instance_example(app, &api_path, &field, kind, rows).await;
        }
    }
    match category {
        "CUSTOM_APIS" => rows_of(Some(&field("reqBodySchema")?), kind, rows),
        "SYSTEM_APIS" => Ok(system_example(&field("id")?, kind)),
        "TOKEN_GENERATORS" => {
            let named = field("tokenGeneratorName")?;
            let raw = if is_truthy(&named) {
                to_text(&named)
            } else {
                let name = field("name")?;
                let name = if is_truthy(&name) { to_text(&name) } else { String::new() };
                without_label(&name)
            };
            let object = doc! { "name": if raw.is_empty() { "token_generator_name".to_owned() } else { raw }, "u": "user_name", "p": "password" };
            Ok(if kind.as_str() == Some("ARRAY") {
                Bson::Array(vec![Bson::Document(object.clone()), Bson::Document(object)])
            } else {
                Bson::Document(object)
            })
        }
        _ => Err(js_error("Error", "Unable to generate mock data")),
    }
}

/// `/\s*\([^)]*\)\s*$/` taken off a name : `"name (Label)"` is `name`.
fn without_label(name: &str) -> String {
    let trimmed = name.trim_end_matches(am_value::js::value::is_space);
    let Some(body) = trimmed.strip_suffix(')') else { return name.to_owned() };
    // The group opens at the first `(` after the last `)` before the one which closes it.
    let start = body.rfind(')').map_or(0, |at| at + 1);
    let Some(open) = body[start..].find('(').map(|at| start + at) else { return name.to_owned() };
    body[..open].trim_end_matches(am_value::js::value::is_space).to_owned()
}

/// The examples of the APIs of a table which have a body.
async fn instance_example(
    app: &Arc<App>,
    api_path: &str,
    field: &(impl Fn(&str) -> Result<Bson, Thrown> + Sync),
    kind: &Bson,
    rows: &Bson,
) -> Result<Bson, Thrown> {
    let mut sample = Bson::Document(Document::new());
    if field("category")?.as_str() == Some("SCHEMA") {
        sample = schema_rows(
            app,
            api_path,
            &field("instanceName")?,
            &field("databaseName")?,
            &field("collectionName")?,
            kind,
            rows,
        )
        .await?;
    }
    let first = || key_at(&sample, 0, "sample_key1");
    let second = || key_at(&sample, 1, "sample_key2");
    let both = || -> Result<String, Thrown> { Ok(format!("{}, {}", first()?, second()?)) };
    let id = field("id")?;
    Ok(match id.as_str().unwrap_or_default() {
        "SCHEMA_UPDATE_MANY" | "GEN_UPDATE_MANY" => {
            Bson::Document(doc! { "find": spread(&sample), "updateData": spread(&sample) })
        }
        "SCHEMA_PUT_UPDATE_BY_ID" | "GEN_PUT_UPDATE_BY_ID" | "SCHEMA_PUT_REPLACE_BY_ID" | "GEN_PUT_REPLACE_BY_ID" => {
            Bson::Document(spread(&sample))
        }
        "SCHEMA_ARRAY_OPERATIONS" | "GEN_ARRAY_OPERATIONS" => Bson::Document(doc! {
            "find": spread(&sample),
            "operations": [{ "operation": "push", "path": "array_column_name.keys_name", "dataToPush": ["YELLOW", "SKY_BLUE"] }],
        }),
        "SCHEMA_POST_QUERY_DELETE" | "GEN_POST_QUERY_DELETE" => Bson::Document(doc! {
            "find": spread(&sample),
            "select": both()?,
            "limit": 1,
            "deep": [{ "s_key": "source_key", "t_col": "target_column", "t_key": "target_key" }],
        }),
        "SCHEMA_POST_AGGREGATE" | "GEN_POST_AGGREGATE" => {
            let mut order = Document::new();
            order.insert(first()?, -1);
            Bson::Array(vec![
                Bson::Document(doc! { "$match": spread(&sample) }),
                Bson::Document(doc! { "$sort": order }),
            ])
        }
        "SCHEMA_POST_COUNT" | "GEN_POST_COUNT" | "SCHEMA_POST_DISTINCT_QUERY" | "GEN_POST_DISTINCT_QUERY" => {
            Bson::Document(doc! { "find": spread(&sample) })
        }
        "SCHEMA_POST_QUERY" | "SCHEMA_POST_QUERY_STREAM" | "GEN_POST_QUERY" | "GEN_POST_QUERY_STREAM" => {
            Bson::Document(doc! {
                "find": spread(&sample),
                "limit": 10,
                "skip": 2,
                "select": both()?,
                "sort": first()?,
                "deep": [{
                    "s_key": "SOURCE_COLLECTION_COLUMN_NAME",
                    "t_instance": "TARGET_INSTANCE_NAME",
                    "t_db": "TARGET_DATABASE_NAME",
                    "t_col": "TARGET_COLLECTION_NAME",
                    "t_key": "TARGET_COLLECTION_COLUMN_NAME",
                    "isMultiple": true,
                }],
                "getTotalCount": false,
                "groupBy": "COLUMN_NAME",
            })
        }
        "SCHEMA_POST_BULK_INSERT" | "SCHEMA_MASTER_SAVE" => sample,
        "GEN_POST_BULK_INSERT" | "GEN_MASTER_SAVE" => match kind.as_str() {
            Some("SINGLE") => Bson::Document(Document::new()),
            Some("ARRAY") => Bson::Array(Vec::new()),
            _ => Bson::Undefined,
        },
        _ => Bson::Undefined,
    })
}

/// `getMockJsonFromInstanceApiInternal` : rows of the schema of the table of an API.
async fn schema_rows(
    app: &Arc<App>,
    api_path: &str,
    instance: &Bson,
    database: &Bson,
    table: &Bson,
    kind: &Bson,
    rows: &Bson,
) -> Result<Bson, Thrown> {
    let environment_db = to_text(database);
    // The list of errors `getSchema` throws reaches `generatePayloadForAPI` as it is, which answers `[e]` : one error
    // whose fields are the errors of the list.
    let schema = crate::instance::context::schema(app, api_path, &to_text(instance), &environment_db, &to_text(table))
        .await
        .map_err(|thrown| match thrown {
            Thrown::Errors(errors) => Thrown::Errors(vec![
                errors.into_iter().enumerate().map(|(at, error)| (at.to_string(), Bson::Document(error))).collect(),
            ]),
            other => other,
        })?;
    rows_of(schema.as_ref().and_then(|schema| schema.get("properties")), kind, rows)
}

/// `setDefaultJsonForSystemAPIInEditor` : the example of a system API, `undefined` when it has none of that kind.
fn system_example(id: &Bson, kind: &Bson) -> Bson {
    let single = kind.as_str() == Some("SINGLE");
    let array = kind.as_str() == Some("ARRAY");
    let pick = |one: Bson, many: Bson| {
        if single {
            one
        } else if array {
            many
        } else {
            Bson::Undefined
        }
    };
    let twice = |one: Document| {
        pick(Bson::Document(one.clone()), Bson::Array(vec![Bson::Document(one.clone()), Bson::Document(one)]))
    };
    let table = || doc! { "instance": "instance_name", "database": "database_name", "collection": "table_name" };
    let types = crate::sites::hooks::instances::KINDS.join("|");
    let valid_row = || {
        doc! {
            "instance": "instance_name", "database": "database_name", "collection": "collection_name",
            "data": { "contact_email": "example@example.com", "customer_id": 1, "last_name": "Marley", "phone": 123_456_000_089_i64, "last_update": "2006-02-14T23:04:33.000Z" },
        }
    };
    match id.as_str().unwrap_or_default() {
        "GET_TABLE_META" | "GET_INDEXES" | "RESET_REDIS_CACHE_DB" => twice(table()),
        "CREATE_INDEXES" => Bson::Document(doc! {
            "indexes": [{
                "instance": "instance_name", "database": "database_name", "collection": "table_name",
                "fields": [{ "name": "column_name" }, { "name": "other_column", "order": "DESC" }],
                "unique": false,
            }],
            "ifNotExists": true,
            "continueOnError": true,
            "skipUnindexable": true,
        }),
        "DROP_INDEXES" => twice(
            doc! { "instance": "instance_name", "database": "database_name", "collection": "table_name", "indexes": ["index_name"], "ifExists": true },
        ),
        "RESET_REDIS_CACHE_CUSTOM_APIS" | "RESET_REDIS_CACHE_SYSTEM_APIS" => twice(doc! { "name": "api_name" }),
        "SET_REDIS_KEY" => {
            if array {
                Bson::Array(vec![Bson::Document(doc! { "key": "Key_Name", "value": "Set_Value", "ttl": 1000 })])
            } else {
                Bson::Undefined
            }
        }
        "GET_REDIS_KEY" => pick(
            Bson::Document(doc! { "keys": "Key_Name" }),
            Bson::Document(doc! { "keys": ["Key_Name_1", "Key_Name_2"] }),
        ),
        "REMOVE_REDIS_KEY" => {
            if array {
                Bson::Document(doc! { "keys": ["Key_Name_1", "Key_Name_2"] })
            } else {
                Bson::Undefined
            }
        }
        "GET_SECRET" => pick(
            Bson::Document(doc! { "keys": "common.encryptionAlgorithm" }),
            Bson::Document(doc! { "keys": ["common.encryptionAlgorithm", "common.encryptionAlgorithm"] }),
        ),
        "CALL_EXTERNAL_API" => pick(
            Bson::Document(doc! {
                "url": "full_url_here",
                "method": "POST",
                "timeout": 5000,
                "body": { "first_name": "James", "last_name": "Bond" },
                "queryParams": { "select": "first_name" },
                "headers": { "x-am-meta": true },
                "id": "saveCountryId",
                "preProcess": [{ "from": "saveCountryId.output.id", "to": "body.orderId" }],
                "postProcess": [{ "from": "saveCountryId.output.id", "to": "body.orderId" }],
                "output": "any",
            }),
            Bson::Array(vec![
                Bson::Document(doc! { "url": "https://www.google.com/", "method": "GET" }),
                Bson::Document(
                    doc! { "type": "sequential", "data": [{ "url": "https://www.google.com/", "method": "GET" }, { "url": "https://www.google.com/", "method": "GET" }] },
                ),
                Bson::Document(
                    doc! { "type": "parallel", "data": [{ "url": "https://www.google.com/", "method": "GET" }, { "url": "https://www.google.com/", "method": "GET" }] },
                ),
            ]),
        ),
        "GET_TOKEN" => pick(
            Bson::Document(doc! { "u": "user_name", "p": "password", "expiresInSeconds": 259_200 }),
            Bson::Array(vec![
                Bson::Document(doc! { "u": "user_name", "p": "password", "expiresInSeconds": 259_200 }),
                Bson::Document(doc! { "name": "token_generator_name", "u": "user_name", "p": "password" }),
                Bson::Document(doc! { "name": "token_generator_name", "refresh_token": "refresh_token_value" }),
            ]),
        ),
        "HASH_DATA" | "ENCRYPT_DATA" => {
            if single {
                Bson::Document(doc! { "data": "API Maker" })
            } else {
                Bson::Undefined
            }
        }
        "DECRYPT_DATA" => {
            if single {
                Bson::Document(doc! { "data": "encrypted_string" })
            } else {
                Bson::Undefined
            }
        }
        "EMIT_EVENT" => pick(
            Bson::Document(
                doc! { "name": "event_name", "eventData": { "some": "data" }, "executeListeners": ["listener_name"] },
            ),
            Bson::Array(vec![
                Bson::Document(
                    doc! { "name": "event_name_1", "eventData": { "some": "data" }, "executeListeners": ["listener_name"] },
                ),
                Bson::Document(
                    doc! { "name": "event_name_2", "eventData": { "some": "data" }, "executeListeners": ["listener_name"] },
                ),
            ]),
        ),
        "EMIT_EVENT_WS" => pick(
            Bson::Document(doc! { "name": "ws_event_name", "eventData": { "some": "data" } }),
            Bson::Array(vec![
                Bson::Document(doc! { "name": "ws_event_name_1", "eventData": { "some": "data" } }),
                Bson::Document(doc! { "name": "ws_event_name_2", "eventData": { "some": "data" } }),
            ]),
        ),
        "IS_VALID_DATA_FOR_TABLE" => pick(
            Bson::Document(valid_row()),
            Bson::Array(vec![Bson::Document(valid_row()), Bson::Document(valid_row())]),
        ),
        "IS_VALID_DATA_FOR_CUSTOM_API" => pick(
            Bson::Document(doc! { "name": "custom_api_name", "type": "BODY", "data": { "some": "data" } }),
            Bson::Array(vec![
                Bson::Document(doc! { "name": "custom_api_name", "type": "BODY", "data": { "some": "data" } }),
                Bson::Document(doc! { "name": "custom_api_name", "type": "QUERY_PARAMS", "data": { "some": "data" } }),
            ]),
        ),
        "IS_VALID_CONNECTION_STRING" => twice(doc! { "connectionString": "mongodb://", "instanceType": types }),
        _ => Bson::Undefined,
    }
}

/// `POST /api/sites/instances/generate-payload-for-api` (`generatePayloadForAPI`).
///
/// The account whose tables and APIs the example is made for is the one the body names (`adminId`) : for a person of
/// the panel its own.
///
/// # Errors
///
/// What [`example`] throws, a body which is none, an id of an administrator which is no id, `403` for the account of
/// somebody else.
pub(crate) async fn generate(
    app: &Arc<App>,
    request: &ApiRequest,
    asker: &crate::sites::reach::Asker,
) -> Result<Bson, Thrown> {
    let body = match &request.body {
        Bson::Document(body) => body.clone(),
        Bson::Null => return Err(read_of_nothing("null", "adminId")),
        Bson::Undefined => return Err(read_of_nothing("undefined", "adminId")),
        _ => Document::new(),
    };
    let given = |key: &str| body.get(key).cloned().unwrap_or(Bson::Undefined);
    asker.admit_account(body.get("adminId"))?;
    let filter =
        crate::sites::generic::cast_filter(crate::sites::models::Model::Users, &doc! { "_id": given("adminId") })?;
    let user = app.find_one(crate::app::collection::USERS, filter).await?;
    example(app, user.as_deref(), &given("categoryId"), &given("api"), &given("type"), &given("rowsCount")).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_compared_as_string_similarity_compares_them() {
        assert!((similarity("healed", "sealed") - 0.8).abs() < 1e-9);
        assert!((similarity("first name", "firstname") - 1.0).abs() < 1e-9);
        assert_eq!(similarity("a", "ab"), 0.0);
        assert!(close("city", "city") && close("customer_city", "city") && !close("zzz", "city"));
    }

    #[test]
    fn rows_are_made_of_the_columns_of_a_schema() {
        let properties = Bson::Document(doc! {
            "_id": { "__type": "objectId", "isAutoIncrementByAM": true },
            "first_name": { "__type": "string", "validations": { "required": true } },
            "email": { "__type": "string", "validations": { "email": true } },
            "age": { "__type": "number", "validations": { "min": 18, "max": 20 } },
            "status": { "__type": "string", "validations": { "enum": ["A", "B"] } },
            "tags": [{ "__type": "string" }],
            "address": { "city": "string", "lines": [{ "line": "string" }] },
            "born": "date",
            "photo": "file",
        });
        let Bson::Document(row) =
            rows_of(Some(&properties), &Bson::String("SINGLE".to_owned()), &Bson::Undefined).expect("row")
        else {
            panic!("a row")
        };
        assert_eq!(
            row.keys().collect::<Vec<_>>(),
            ["first_name", "email", "age", "status", "tags", "address", "born", "photo"]
        );
        assert!(row.get_str("email").is_ok_and(|email| email.contains('@')));
        let age = to_number(row.get("age").unwrap_or(&Bson::Null));
        assert!((18.0..=20.0).contains(&age));
        assert!(matches!(row.get_str("status"), Ok("A" | "B")));
        assert!(row.get_array("tags").is_ok_and(|tags| (2..=6).contains(&tags.len())));
        assert!(
            row.get_document("address")
                .is_ok_and(|address| address.contains_key("city") && address.get_array("lines").is_ok())
        );
        assert_eq!(row.get("photo"), Some(&Bson::Null));
        let three = rows_of(Some(&properties), &Bson::String("ARRAY".to_owned()), &Bson::Int32(3)).expect("rows");
        assert_eq!(three.as_array().map(Vec::len), Some(3));
        assert_eq!(
            rows_of(None, &Bson::String("ARRAY".to_owned()), &Bson::Undefined).ok(),
            Some(Bson::Array(Vec::new()))
        );
        assert_eq!(
            rows_of(Some(&properties), &Bson::String("X".to_owned()), &Bson::Undefined).ok(),
            Some(Bson::Undefined)
        );
    }

    #[test]
    fn labels_are_taken_off_names() {
        assert_eq!(without_label("users (Database)"), "users");
        assert_eq!(without_label("users"), "users");
        assert_eq!(without_label("a (b (c)  "), "a");
        assert_eq!(without_label("a (b) (c)"), "a (b)");
    }
}
