//! The schema of a table : what its columns are, and what follows from that for a request.
//!
//! A schema is stored as `properties` : every column with its type, as a name (`"string"`), as an object with
//! `__type` and more (validations, the table a value refers to), or as a nested object or a list of one of those.

use am_value::js::number::string_to_number;
use am_value::js::value::{as_number, is_empty, is_truthy};
use am_value::json5::number_value;
use bson::{Bson, Document, oid::ObjectId};

use crate::engine::Family;
use crate::error::{Outcome, Thrown};
use crate::messages::{message, message_with};

/// What a schema says about a path like `address.city` (`GetValueFromSchema`). A list in the schema stands for
/// its items.
#[must_use]
pub fn value_at<'a>(properties: &'a Bson, path: &str) -> Option<&'a Bson> {
    let Bson::Document(object) = properties else { return None };
    value_in(object, path)
}

/// [`value_at`] in an object.
#[must_use]
pub fn value_in<'a>(object: &'a Document, path: &str) -> Option<&'a Bson> {
    let mut object = object;
    let mut steps = path.split('.').peekable();
    loop {
        let step = steps.next()?;
        let mut current = am_value::js::value::get_in(object, step)?;
        if let Bson::Array(items) = current {
            current = items.first()?;
        }
        if steps.peek().is_none() {
            return Some(current);
        }
        let Bson::Document(next) = current else { return None };
        object = next;
    }
}

/// The name of the primary key of a table (`getPrimaryKeyFieldName`) : the one the schema was saved with, else
/// the column marked as primary key, else `_id`, else `id`.
#[must_use]
pub fn primary_key(schema: &Document) -> Option<String> {
    if let Ok(calculated) = schema.get_document("calculated")
        && let Ok(key) = calculated.get_str("primaryKey")
        && !key.is_empty()
    {
        return Some(key.to_owned());
    }
    let properties = schema.get_document("properties").ok()?;
    for (name, property) in properties {
        if let Bson::Document(property) = property
            && property.get("isPrimaryKey").is_some_and(is_truthy)
        {
            return Some(name.clone());
        }
    }
    ["_id", "id"].into_iter().find(|name| properties.get(*name).is_some_and(is_truthy)).map(str::to_owned)
}

/// The columns of the key of a table : [`primary_key`], and the others which are marked as one with it (`PRIMARY KEY (team_id,
/// user_id)`). One of them alone is the value of several rows : a row is found by all of them. Empty for a table without a key.
#[must_use]
pub fn key_columns(schema: &Document) -> Vec<String> {
    let Some(first) = primary_key(schema) else { return Vec::new() };
    let mut columns = vec![first];
    let properties = schema.get_document("properties").ok().into_iter().flatten();
    for (name, property) in properties {
        let is_marked =
            property.as_document().is_some_and(|property| property.get("isPrimaryKey").is_some_and(is_truthy));
        if is_marked && *name != columns[0] {
            columns.push(name.clone());
        }
    }
    columns
}

/// The column of a table its database counts (`AUTO_INCREMENT`, `IDENTITY`), as its schema says it.
#[must_use]
pub fn counted_column(schema: &Document) -> Option<&str> {
    let mut properties = schema.get_document("properties").ok()?.iter();
    let is_counted = |property: &Bson| {
        property.as_document().is_some_and(|property| property.get("isAutoIncrementByDB").is_some_and(is_truthy))
    };
    properties.find(|(_, property)| is_counted(property)).map(|(name, _)| name.as_str())
}

/// Every path of a schema a query can select (`ProjectionFromSchema`). With `parents`, an object or a list
/// with something below it is itself in the result, also as `path.$**`.
#[must_use]
pub fn all_paths(schema: &Document, parents: bool) -> Vec<String> {
    let mut paths = Paths::default();
    if let Ok(properties) = schema.get_document("properties") {
        collect_paths(properties, parents, None, &mut paths);
    }
    paths.list
}

/// The paths of a schema in their order, each once : the set says which are there already.
#[derive(Default)]
struct Paths {
    list: Vec<String>,
    seen: crate::FastSet<String>,
}

fn add_path(paths: &mut Paths, path: String) {
    if !paths.seen.contains(&path) {
        paths.seen.insert(path.clone());
        paths.list.push(path);
    }
}

fn collect_paths(properties: &Document, parents: bool, prefix: Option<&str>, paths: &mut Paths) {
    for (key, value) in properties {
        let path = prefix.map_or_else(|| key.clone(), |prefix| format!("{prefix}.{key}"));
        match value {
            Bson::String(_) => add_path(paths, path),
            Bson::Array(items) => {
                if parents {
                    add_path(paths, path.clone());
                    add_path(paths, format!("{path}.$**"));
                }
                match items.first() {
                    Some(Bson::Document(item)) if item.get("__type").is_some_and(is_truthy) => {
                        if !item.get("isVirtualField").is_some_and(is_truthy) {
                            add_path(paths, path);
                        }
                    }
                    Some(Bson::String(_)) => add_path(paths, path),
                    Some(Bson::Document(item)) => collect_paths(item, parents, Some(&path), paths),
                    _ => {}
                }
            }
            Bson::Document(object) => {
                if object.get("__type").is_some_and(is_truthy) {
                    if !object.get("isVirtualField").is_some_and(is_truthy) {
                        add_path(paths, path);
                    }
                } else {
                    if parents {
                        add_path(paths, path.clone());
                        add_path(paths, format!("{path}.$**"));
                    }
                    collect_paths(object, parents, Some(&path), paths);
                }
            }
            _ => {}
        }
    }
}

/// `name,-age` as `{name: 1, age: 0}` (`makeSelectObjFromString`).
#[must_use]
pub fn selection_of_names(select: &str) -> Document {
    let mut selected = Document::new();
    for field in select.trim().split(',') {
        let excluded = field.trim_start_matches(' ').starts_with('-');
        let name = field.trim_start_matches(' ').trim_start_matches('-').trim();
        selected.insert(name, i32::from(!excluded));
    }
    selected
}

/// Whether a selection only leaves columns out (`isAllZero`) : it names some, and none with `1`.
#[must_use]
pub fn is_all_zero(selected: &Document) -> bool {
    !selected.is_empty() && !selected.values().any(|value| as_number(value) == Some(1.0))
}

/// The operator of MongoDB a selection shapes a list with, when that is what a selected column is given :
/// `{ $slice: 2 }` (so many of its items), `{ $elemMatch: { qty: 5 } }` (its first item which matches).
#[must_use]
pub fn shaping(value: &Bson) -> Option<&str> {
    let Bson::Document(operator) = value else { return None };
    let mut names = operator.keys();
    match (names.next(), names.next()) {
        (Some(name), None) if name == "$slice" || name == "$elemMatch" => Some(name.as_str()),
        _ => None,
    }
}

/// Whether a selection names nothing but lists with the item of each which matches (`$elemMatch`). MongoDB
/// answers such a selection with those lists alone, where a list which is cut (`$slice`) leaves the other
/// columns in.
fn only_matched(selected: &Document) -> bool {
    !selected.is_empty() && selected.values().all(|value| shaping(value) == Some("$elemMatch"))
}

/// A number `$slice` is given : a text of a query string which writes one counts as it.
fn count_of(value: &Bson) -> Option<Bson> {
    match value {
        Bson::String(text) => Some(to_number(text)).filter(|number| number.is_finite()).map(number_value),
        other => as_number(other).filter(|number| number.is_finite()).map(|_| other.clone()),
    }
}

/// What a selection shapes a list of a table with a schema with, as MongoDB is told it.
///
/// MongoDB reads a `$slice` which is given anything but numbers as an expression, and an expression reads every
/// column of the row (`{ $slice: ["$salary", 1] }`) : a caller would read with it what its groups do not let it
/// read. So `$slice` takes how many items (from the end, below zero), or `[skip, limit]`, and nothing else.
///
/// # Errors
///
/// An error for the client, when the operator is given something else than it takes.
fn shaped_with(path: &str, operator: &str, operand: &Bson) -> Outcome<Bson> {
    let shaped = match (operator, operand) {
        ("$elemMatch", Bson::Document(_)) => Some(operand.clone()),
        ("$elemMatch", _) => {
            return Err(Thrown::bad_request(format!("Please provide $elemMatch of '{path}' in select as an object.")));
        }
        (_, Bson::Array(pair)) => match pair.as_slice() {
            [skip, limit] => match (count_of(skip), count_of(limit)) {
                // Without a limit of its own MongoDB takes the pair for an expression.
                (Some(skip), Some(limit)) if as_number(&limit).is_some_and(|limit| limit >= 1.0) => {
                    Some(Bson::Array(vec![skip, limit]))
                }
                _ => None,
            },
            _ => None,
        },
        (_, count) => count_of(count),
    };
    let Some(shaped) = shaped else {
        return Err(Thrown::bad_request(format!(
            "Please provide $slice of '{path}' in select as a number, or as [skip, limit] with a limit of 1 or more."
        )));
    };
    let mut told = Document::new();
    told.insert(operator, shaped);
    Ok(Bson::Document(told))
}

/// Whether a column is a list which is shaped, or one of the columns of its items.
fn is_shaped(shaped: &Document, column: &str) -> bool {
    let holds = |rest: &str| rest.is_empty() || rest.starts_with('.');
    shaped.keys().any(|path| column.strip_prefix(path.as_str()).is_some_and(holds))
}

/// Selects a column an answer needs besides what was asked for : the key of its rows, a column a reference is
/// read from. A list which is shaped stays as it was asked for, and a column comes with the list or the object
/// which holds it : MongoDB refuses a column which is selected next to what holds it.
pub fn select_also(projection: &mut Document, column: &str) {
    if projection.get(column).is_some_and(|value| shaping(value).is_some()) {
        return;
    }
    let selects = |value: &Bson| {
        shaping(value).is_some() || matches!(value, Bson::Boolean(true)) || as_number(value) == Some(1.0)
    };
    let mut holder = column;
    while let Some((above, _)) = holder.rsplit_once('.') {
        if projection.get(above).is_some_and(selects) {
            return;
        }
        holder = above;
    }
    projection.insert(column, 1);
}

/// What a query selects, as the projection for the database (`GetProjectForQuery`, without the columns its
/// `deep` needs).
///
/// With a schema only its columns can be selected, and the primary key always is. Without one the selection is
/// handed on as it is. `key` is the column the rows are found by, when that is not the primary key : it is
/// selected instead.
///
/// A list of MongoDB can be shaped where it is selected : `{ tags: { $slice: 2 } }`, `{ orders: { $elemMatch:
/// { qty: 5 } } }`. With a schema the list comes as it is shaped, next to the columns which are named or left in,
/// as MongoDB answers the same selection : a list which is cut leaves the other columns in, and lists which are
/// matched come alone. The Node.js backend selected the whole list. (What `$elemMatch` is given is converted to
/// the types of the columns by [`super::to_schema::selection`].) A table of an SQL database has no lists : there
/// such a column is selected as it is, as before.
///
/// # Errors
///
/// When a selected column is not in the schema, or a list is shaped with something its operator does not take.
pub fn projection(
    select: &Bson,
    schema: Option<&Document>,
    family: Family,
    grouped: bool,
    key: Option<&str>,
) -> Outcome<Document> {
    let mut selected = match select {
        Bson::String(names) if !names.is_empty() => selection_of_names(names),
        Bson::Document(selected) => selected.clone(),
        _ => Document::new(),
    };
    let documents = family == Family::Documents;
    // What MongoDB has besides the columns : how well a row matches a search (`{ score: { $meta: "textScore" } }`), and the item
    // of a list `find` found the row by (`{ "scores.$": 1 }`).
    let mut scores = Document::new();
    let mut found_by: Vec<String> = Vec::new();
    if documents && schema.is_some() {
        let is_score = |value: &Bson| {
            value.as_document().is_some_and(|of| of.len() == 1 && of.get_str("$meta").is_ok_and(|of| of == "textScore"))
        };
        for (name, _) in selected.clone().iter().filter(|(_, value)| is_score(value)) {
            scores.extend(selected.remove(name).map(|score| (name.clone(), score)));
        }
        for (path, value) in selected.clone() {
            if let (Some(list), true) = (path.strip_suffix(".$"), is_truthy(&value)) {
                selected.remove(&path);
                selected.insert(list, 1);
                found_by.push(list.to_owned());
            }
        }
    }
    let has_select = is_truthy(select) && !(selected.is_empty() && !scores.is_empty());

    // The lists which are shaped, as MongoDB is told them.
    let mut shaped = Document::new();
    if documents && schema.is_some() {
        for (path, value) in &selected {
            if let (Some(operator), Bson::Document(given)) = (shaping(value), value) {
                let operand = given.get(operator).unwrap_or(&Bson::Undefined);
                shaped.insert(path.clone(), shaped_with(path, operator, operand)?);
            }
        }
    }
    // Lists which are matched are all that is asked for, as columns which are named are.
    let named = documents && only_matched(&selected);
    // An object which shapes no list selects the column, so there has to be one.
    let computed: Vec<String> = selected
        .iter()
        .filter(|(_, value)| matches!(value, Bson::Document(_) | Bson::Array(_)) && shaping(value).is_none())
        .map(|(name, _)| name.clone())
        .collect();

    // Only excluded columns : everything else is selected.
    let one = |value: &Bson| as_number(value) == Some(1.0);
    if is_all_zero(&selected)
        && !named
        && let Some(schema) = schema
    {
        let excluded =
            |name: &str| selected.get(name).and_then(as_number).is_some_and(|value| value == 0.0 || value == -1.0);
        // A list which is shaped comes as one : the columns of its items are not named next to it.
        selected = all_paths(schema, false)
            .into_iter()
            .filter(|path| !excluded(path) && !is_shaped(&shaped, path))
            .map(|path| (path, Bson::Int32(1)))
            .collect();
        selected.extend(shaped.clone());
    }
    for (_, value) in selected.iter_mut() {
        if as_number(value).is_some_and(|number| number < 0.0) {
            *value = Bson::Int32(0);
        }
    }

    let Some(schema) = schema else {
        // Without a schema everything is selected unless the caller says otherwise. The column the rows are
        // found by must be among what comes back.
        if let Some(key) = key.filter(|key| !key.is_empty() && !grouped) {
            let only_excludes = is_all_zero(&selected) && !named;
            if only_excludes {
                selected.remove(key);
            } else if !(is_empty(select) && key == "_id") {
                select_also(&mut selected, key);
            }
        }
        return Ok(selected);
    };

    let wanted: Vec<&String> = selected
        .iter()
        .filter(|(_, value)| one(value) || matches!(value, Bson::Document(_) | Bson::Array(_)))
        .map(|(key, _)| key)
        .chain(computed.iter().filter(|name| !selected.contains_key(name.as_str())))
        .collect();
    let known = all_paths(schema, family == Family::Documents);
    let known_set: crate::FastSet<&str> = known.iter().map(String::as_str).collect();
    let unknown: Vec<&str> = wanted.iter().map(|name| name.as_str()).filter(|name| !known_set.contains(name)).collect();
    if !unknown.is_empty() {
        let name = |field: &str| schema.get_str(field).unwrap_or_default();
        return Err(Thrown::exception(format!(
            "Unable to find [{}] columns in schema of [{} → {} → {}].",
            unknown.join(", "),
            name("instanceName"),
            name("databaseName"),
            name("collectionName"),
        )));
    }

    let mut project = Document::new();
    if has_select {
        let wanted_set: crate::FastSet<&str> = wanted.iter().map(|name| name.as_str()).collect();
        for path in known.iter().filter(|path| wanted_set.contains(path.as_str())) {
            let value = match shaped.get(path) {
                Some(shaped) => shaped.clone(),
                // What a grouped query selects is an expression of the builder of SQL. MongoDB groups nothing
                // here, and would take an expression for one of its own, which reads every column of the row.
                None if grouped && !documents => selected.get(path).cloned().unwrap_or(Bson::Int32(1)),
                None => Bson::Int32(1),
            };
            project.insert(path.clone(), value);
        }
    } else {
        for path in all_paths(schema, false) {
            project.insert(path, 1);
        }
    }
    let key = key.filter(|key| !key.is_empty()).map(str::to_owned).or_else(|| primary_key(schema));
    if !grouped && let Some(key) = key {
        select_also(&mut project, &key);
    }
    for list in found_by {
        if project.remove(&list).is_some() {
            project.insert(format!("{list}.$"), 1);
        }
    }
    project.extend(scores);
    Ok(project)
}

/// The id of a row, as the type its column has (`getIdWithType`).
///
/// With a schema the primary key says what it is. Without one (MongoDB) an id which looks like an object id is
/// one, one which is a number is a number, and anything else is a text.
///
/// # Errors
///
/// Errors for the client : no id, an id which is not of the type of the column.
pub fn typed_id(
    id: Option<&str>,
    schema: Option<&Document>,
    primary_key_override: Option<&str>,
    family: Family,
) -> Outcome<Bson> {
    let Some(id) = id.filter(|id| !id.is_empty()) else {
        return Err(Thrown::bad_request(message("AM_00012", &[])));
    };
    let key = primary_key_override
        .filter(|key| !key.is_empty())
        .map(str::to_owned)
        .or_else(|| {
            schema.and_then(|schema| {
                schema.get_document("calculated").ok()?.get_str("primaryKey").ok().map(str::to_owned)
            })
        })
        .filter(|key| !key.is_empty());

    if let (Some(key), Some(schema)) = (&key, schema) {
        let property = schema.get_document("properties").ok().and_then(|properties| properties.get(key));
        let Some(property) = property.filter(|property| !matches!(property, Bson::Undefined)) else {
            return Err(Thrown::bad_request(message_with("AM_00051", &[("field", key)])));
        };
        let kind = match property {
            Bson::String(kind) => kind.as_str(),
            Bson::Document(property) => property.get_str("__type").unwrap_or_default(),
            _ => "",
        };
        return match kind {
            "number" => {
                let number = to_number(id);
                if number.is_nan() {
                    Err(Thrown::bad_request(message_with("AM_00052", &[("value", id)])))
                } else {
                    Ok(number_value(number))
                }
            }
            "string" => Ok(Bson::String(id.to_owned())),
            "objectId" => match object_id(id) {
                Some(id) => Ok(Bson::ObjectId(id)),
                None => Err(Thrown::bad_request(message_with("AM_00053", &[("value", id)]))),
            },
            other => Err(Thrown::bad_request(message_with("AM_00054", &[("type", other), ("field", key)]))),
        };
    }

    if schema.is_none() || family == Family::Documents {
        if let Some(id) = object_id(id) {
            return Ok(Bson::ObjectId(id));
        }
        let number = to_number(id);
        return Ok(if number.is_nan() { Bson::String(id.to_owned()) } else { number_value(number) });
    }
    let name = |field: &str| schema.and_then(|schema| schema.get_str(field).ok()).unwrap_or_default();
    Err(Thrown::bad_request(message_with(
        "AM_00055",
        &[
            ("instanceName", name("instanceName")),
            ("databaseName", name("databaseName")),
            ("collectionName", name("collectionName")),
        ],
    )))
}

/// `convertStringToNumber` : a text of white space is not a number.
fn to_number(text: &str) -> f64 {
    if text.trim_matches(am_value::js::number::is_js_white_space).is_empty() {
        f64::NAN
    } else {
        string_to_number(text)
    }
}

/// Every column of a schema, the ones below an object or in the items of a list by their path (`address.city`) : as the
/// panel lists them for a group.
#[must_use]
pub(crate) fn column_paths(schema: &Document) -> Vec<String> {
    fn add(path: &str, property: &Bson, paths: &mut Vec<String>) {
        let described = match property {
            Bson::Array(items) => match items.first() {
                Some(first) => first,
                None => return,
            },
            other => other,
        };
        paths.push(path.to_owned());
        if let Bson::Document(below) = described
            && !below.get("__type").is_some_and(is_truthy)
        {
            for (key, property) in below {
                add(&format!("{path}.{key}"), property, paths);
            }
        }
    }
    let mut paths = Vec::new();
    for (key, property) in schema.get_document("properties").into_iter().flatten() {
        add(key, property, &mut paths);
    }
    paths
}

/// The type of a column of free data (`EType.json`) : an object or a list, whatever is in it.
const JSON: &str = "json";

/// Whether a property of a schema is a column of free data ([`JSON`]).
#[must_use]
pub(crate) fn is_json(property: &Bson) -> bool {
    match property {
        Bson::String(kind) => kind == JSON,
        Bson::Document(property) => property.get_str("__type").is_ok_and(|kind| kind == JSON),
        _ => false,
    }
}

/// The columns of a table which hold free data, by their names : what a schema keeps of them in `calculated.jsonColumns`
/// ([`crate::sites::hooks`]), so that a read of a table without one looks for nothing.
#[must_use]
pub(crate) fn json_columns(properties: &Document) -> Vec<Bson> {
    let is_column = |property: &Bson| {
        is_json(property)
            && !property.as_document().and_then(|property| property.get("isVirtualField")).is_some_and(is_truthy)
    };
    properties.iter().filter(|(_, property)| is_column(property)).map(|(name, _)| Bson::from(name.as_str())).collect()
}

/// The column of free data a path goes into : `meta` for `meta.color`. `None` for the path of a column itself.
#[must_use]
pub(crate) fn json_column_of<'p>(properties: Option<&Bson>, path: &'p str) -> Option<&'p str> {
    let mut node = properties?;
    let mut end = 0;
    for step in path.split('.') {
        end += step.len() + usize::from(end > 0);
        // A list : what is said of its items, whichever of them the path names.
        let mut of_item = node;
        if let Bson::Array(items) = node {
            of_item = items.first()?;
            if !step.is_empty() && step.bytes().all(|byte| byte.is_ascii_digit()) {
                node = of_item;
                continue;
            }
        }
        node = of_item.as_document()?.get(step)?;
        let is_free = is_json(node) || matches!(node, Bson::Array(items) if items.first().is_some_and(is_json));
        if is_free {
            return (end < path.len()).then(|| &path[..end]);
        }
    }
    None
}

/// A text of 24 hexadecimal digits, as the id it writes.
#[must_use]
pub fn object_id(text: &str) -> Option<ObjectId> {
    if text.len() == 24 && text.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        ObjectId::parse_str(text).ok()
    } else {
        None
    }
}

/// Whether a selection selects nothing in particular (`SGeneralUtils.isEmpty`).
#[must_use]
pub fn is_blank(value: &Bson) -> bool {
    is_empty(value)
}

#[cfg(test)]
mod tests {
    use bson::{bson, doc};

    use super::*;

    /// The columns of a schema by their paths are the ones the panel lists for a group.
    #[test]
    fn free_data_is_a_column_of_its_own_whatever_is_in_it() {
        let properties = doc! {
            "meta": { "__type": "json" }, "tags": "json", "lists": ["json"], "title": "string",
            "notes": { "__type": "json", "isVirtualField": true },
            "address": { "extra": { "__type": "json" } }, "items": [{ "more": "json" }],
        };
        assert_eq!(super::json_columns(&properties), [Bson::from("meta"), Bson::from("tags")]);
        let properties = Bson::Document(properties);
        let of = |path: &str| super::json_column_of(Some(&properties), path).map(str::to_owned);
        for (path, column) in [
            ("meta.color", Some("meta")),
            ("tags.0.a", Some("tags")),
            ("lists.0", Some("lists")),
            ("address.extra.a.b", Some("address.extra")),
            ("items.0.more.a", Some("items.0.more")),
            ("items.more.a", Some("items.more")),
            ("meta", None),
            ("title.a", None),
            ("metal.color", None),
            ("address.city", None),
        ] {
            assert_eq!(of(path).as_deref(), column, "{path}");
        }
        assert_eq!(super::json_column_of(None, "meta.a"), None);
    }

    #[test]
    fn the_columns_of_a_schema_by_their_paths() {
        let schema = doc! { "properties": {
            "_id": "objectId",
            "address": { "city": "string", "place": { "x": { "__type": "number" } } },
            "items": [{ "name": "string", "price": { "__type": "number" } }],
            "tags": ["string"],
            "codes": [{ "__type": "string" }],
            "none": [],
        } };
        let paths = column_paths(&schema);
        assert_eq!(
            paths,
            [
                "_id",
                "address",
                "address.city",
                "address.place",
                "address.place.x",
                "items",
                "items.name",
                "items.price",
                "tags",
                "codes"
            ]
        );
        fn add(items: &[Bson], paths: &mut Vec<String>) {
            for item in items.iter().filter_map(Bson::as_document) {
                paths.push(item.get_str("path").expect("a path").to_owned());
                add(item.get_array("items").map(Vec::as_slice).unwrap_or_default(), paths);
            }
        }
        let none = Bson::Undefined;
        let properties = schema.get("properties").expect("properties");
        let tree =
            crate::sites::instances::schema_code::tree_of_properties(properties, &none, &none, &none).expect("a tree");
        let mut listed = Vec::new();
        add(&tree, &mut listed);
        assert_eq!(paths, listed);
    }

    fn customers() -> Document {
        doc! {
            "instanceName": "mongodb", "databaseName": "inventory", "collectionName": "customers",
            "properties": {
                "_id": "objectId",
                "customer_id": { "__type": "number", "validations": { "required": true } },
                "first_name": { "__type": "string" },
                "address": { "city": "string", "pin": { "__type": "number" } },
                "tags": ["string"],
                "orders": [{ "order_id": "number", "items": [{ "__type": "string" }] }],
                "total": { "__type": "number", "isVirtualField": true },
            },
            "calculated": { "primaryKey": "_id" },
        }
    }

    #[test]
    fn the_schema_knows_its_paths() {
        assert_eq!(
            all_paths(&customers(), false),
            [
                "_id",
                "customer_id",
                "first_name",
                "address.city",
                "address.pin",
                "tags",
                "orders.order_id",
                "orders.items"
            ]
        );
        assert_eq!(
            all_paths(&customers(), true),
            [
                "_id",
                "customer_id",
                "first_name",
                "address",
                "address.$**",
                "address.city",
                "address.pin",
                "tags",
                "tags.$**",
                "orders",
                "orders.$**",
                "orders.order_id",
                "orders.items",
                "orders.items.$**"
            ]
        );
    }

    #[test]
    fn values_of_the_schema_are_found_by_path() {
        let schema = customers();
        let properties = schema.get("properties").expect("properties");
        assert_eq!(value_at(properties, "_id"), Some(&bson!("objectId")));
        assert_eq!(value_at(properties, "address.pin"), Some(&bson!({ "__type": "number" })));
        assert_eq!(value_at(properties, "orders.order_id"), Some(&bson!("number")));
        assert_eq!(value_at(properties, "tags"), Some(&bson!("string")));
        assert_eq!(value_at(properties, "nope"), None);
        assert_eq!(value_at(properties, "first_name.x"), None);
    }

    #[test]
    fn the_primary_key_is_the_one_of_the_schema() {
        assert_eq!(primary_key(&customers()).as_deref(), Some("_id"));
        assert_eq!(
            primary_key(
                &doc! { "properties": { "a": "string", "code": { "__type": "string", "isPrimaryKey": true } } }
            )
            .as_deref(),
            Some("code")
        );
        assert_eq!(primary_key(&doc! { "properties": { "a": "string", "id": "number" } }).as_deref(), Some("id"));
        assert_eq!(primary_key(&doc! { "properties": { "a": "string" } }), None);
    }

    #[test]
    fn a_key_can_have_several_columns() {
        let marked = |more: &str| {
            let mut property = doc! { "__type": "number", "isPrimaryKey": true };
            if !more.is_empty() {
                property.insert(more, true);
            }
            property
        };
        assert_eq!(key_columns(&customers()), ["_id"]);
        assert!(key_columns(&doc! { "properties": { "a": "string" } }).is_empty());
        let mut members = doc! {
            "properties": { "note": "string", "team_id": marked(""), "at": "date", "user_id": marked(""), "address": { "city": "string" } },
            "calculated": { "primaryKey": "team_id" },
        };
        assert_eq!(key_columns(&members), ["team_id", "user_id"]);
        // The one a schema was saved with is the first one, wherever it stands.
        members.insert("calculated", doc! { "primaryKey": "user_id" });
        assert_eq!(key_columns(&members), ["user_id", "team_id"]);
        // A column which is only called as a key is one alone.
        let named = doc! { "properties": { "id": "number", "code": "string" }, "calculated": { "primaryKey": "id" } };
        assert_eq!(key_columns(&named), ["id"]);
    }

    #[test]
    fn the_schema_says_which_column_its_database_counts() {
        assert_eq!(counted_column(&customers()), None);
        let numbered = doc! { "properties": {
            "id": { "__type": "string", "isPrimaryKey": true, "isAutoIncrementByDB": false },
            "seq": { "__type": "number", "isAutoIncrementByDB": true },
        } };
        assert_eq!(counted_column(&numbered), Some("seq"));
    }

    #[test]
    fn a_selection_with_a_schema_is_checked_and_gets_the_primary_key() {
        let schema = customers();
        let project =
            projection(&bson!({ "first_name": 1 }), Some(&schema), Family::Documents, false, None).expect("valid");
        assert_eq!(project, doc! { "first_name": 1, "_id": 1 });

        let project =
            projection(&bson!("first_name,address"), Some(&schema), Family::Documents, false, None).expect("valid");
        assert_eq!(project, doc! { "first_name": 1, "address": 1, "_id": 1 });

        let Err(Thrown::Exception(exception)) =
            projection(&bson!({ "nope": 1, "first_name": 1 }), Some(&schema), Family::Documents, false, None)
        else {
            panic!("refused")
        };
        assert_eq!(exception.message, "Unable to find [nope] columns in schema of [mongodb → inventory → customers].");

        // Nothing selected : every column.
        let project = projection(&Bson::Undefined, Some(&schema), Family::Documents, false, None).expect("valid");
        assert_eq!(project.keys().count(), 8);
    }

    #[test]
    fn excluding_columns_selects_the_others() {
        let schema = customers();
        let project =
            projection(&bson!({ "first_name": 0, "tags": -1 }), Some(&schema), Family::Documents, false, None)
                .expect("valid");
        assert_eq!(
            project.keys().map(String::as_str).collect::<Vec<_>>(),
            ["_id", "customer_id", "address.city", "address.pin", "orders.order_id", "orders.items"]
        );
    }

    #[test]
    fn the_column_rows_are_found_by_is_selected() {
        let schema = customers();
        let mongo = Family::Documents;
        let project = projection(&bson!({ "first_name": 1 }), Some(&schema), mongo, false, Some("customer_id"));
        assert_eq!(project.expect("valid"), doc! { "first_name": 1, "customer_id": 1 });

        // Without a schema : selected with what is selected, not excluded with what is excluded.
        let project = projection(&bson!({ "a": 1 }), None, mongo, false, Some("ref"));
        assert_eq!(project.expect("valid"), doc! { "a": 1, "ref": 1 });
        let project = projection(&bson!({ "a": 0, "ref": 0 }), None, mongo, false, Some("ref"));
        assert_eq!(project.expect("valid"), doc! { "a": 0 });
        // Nothing selected is everything : only a key which is not the id has to be named.
        assert_eq!(projection(&Bson::Undefined, None, mongo, false, Some("_id")).expect("valid"), doc! {});
        assert_eq!(projection(&Bson::Undefined, None, mongo, false, Some("ref")).expect("valid"), doc! { "ref": 1 });
        // A grouped query selects what it groups.
        assert_eq!(projection(&bson!({ "a": 1 }), None, mongo, true, Some("ref")).expect("valid"), doc! { "a": 1 });
    }

    #[test]
    fn a_selection_without_a_schema_is_handed_on() {
        let project =
            projection(&bson!({ "first_name": 1, "_id": 0 }), None, Family::Documents, false, None).expect("valid");
        assert_eq!(project, doc! { "first_name": 1, "_id": 0 });
        let project = projection(&bson!({ "a": -1 }), None, Family::Documents, false, None).expect("valid");
        assert_eq!(project, doc! { "a": 0 });
        assert_eq!(selection_of_names("a, -b ,c"), doc! { "a": 1, "b": 0, "c": 1 });
    }

    /// What a selection becomes for a table of MongoDB with a schema.
    fn selected(select: &Bson) -> Document {
        projection(select, Some(&customers()), Family::Documents, false, None).expect("valid")
    }

    fn names(project: &Document) -> Vec<&str> {
        project.keys().map(String::as_str).collect()
    }

    /// The message a selection is refused with : an error of a bad request.
    fn refused(select: &Bson) -> String {
        match projection(select, Some(&customers()), Family::Documents, false, None) {
            Err(Thrown::Errors(errors)) => {
                assert_eq!(errors[0].get_i32("code").ok(), Some(400), "{select}");
                errors[0].get_str("message").unwrap_or_default().to_owned()
            }
            other => panic!("{select} is refused, not {other:?}"),
        }
    }

    #[test]
    fn a_list_is_shaped_next_to_the_columns_which_are_named() {
        assert_eq!(
            selected(&bson!({ "first_name": 1, "tags": { "$slice": 2 } })),
            doc! { "first_name": 1, "tags": { "$slice": 2 }, "_id": 1 }
        );
        assert_eq!(
            selected(&bson!({ "first_name": 1, "orders": { "$elemMatch": { "order_id": { "$gt": 5 } } } })),
            doc! { "first_name": 1, "orders": { "$elemMatch": { "order_id": { "$gt": 5 } } }, "_id": 1 }
        );
        // Both, a list in an object and a list in the items of a list, with what `$slice` takes.
        assert_eq!(
            selected(&bson!({
                "customer_id": 1, "tags": { "$slice": [1, 2] }, "orders.items": { "$slice": -1 },
                "orders.order_id": 1, "address.city": 1,
            })),
            doc! {
                "customer_id": 1, "address.city": 1, "tags": { "$slice": [1, 2] }, "orders.order_id": 1,
                "orders.items": { "$slice": -1 }, "_id": 1,
            }
        );
        // A column which is left out says nothing next to columns which are named, as before.
        assert_eq!(
            selected(&bson!({ "first_name": 1, "customer_id": 0, "tags": { "$slice": 0 } })),
            doc! { "first_name": 1, "tags": { "$slice": 0 }, "_id": 1 }
        );
    }

    #[test]
    fn a_list_which_is_cut_leaves_the_other_columns_in() {
        // `$slice` alone : MongoDB answers with every column, and so does a table with a schema.
        let project = selected(&bson!({ "tags": { "$slice": 2 } }));
        assert_eq!(
            names(&project),
            [
                "_id",
                "customer_id",
                "first_name",
                "address.city",
                "address.pin",
                "tags",
                "orders.order_id",
                "orders.items"
            ]
        );
        assert_eq!(project.get("tags"), Some(&bson!({ "$slice": 2 })));
        assert!(project.iter().all(|(path, value)| path == "tags" || value == &bson!(1)));

        // A list of objects comes as one : MongoDB refuses the columns of its items next to it.
        let project = selected(&bson!({ "orders": { "$slice": [1, 2] } }));
        assert_eq!(
            names(&project),
            ["_id", "customer_id", "first_name", "address.city", "address.pin", "tags", "orders"]
        );
        assert_eq!(project.get("orders"), Some(&bson!({ "$slice": [1, 2] })));

        // A list in the items of a list : the other columns of the items stay.
        let project = selected(&bson!({ "orders.items": { "$slice": -1 } }));
        assert_eq!(
            names(&project),
            [
                "_id",
                "customer_id",
                "first_name",
                "address.city",
                "address.pin",
                "tags",
                "orders.order_id",
                "orders.items"
            ]
        );
        assert_eq!(project.get("orders.items"), Some(&bson!({ "$slice": -1 })));
        assert_eq!(project.get("orders.order_id"), Some(&bson!(1)));

        // With columns which are left out.
        let project = selected(&bson!({ "first_name": 0, "tags": { "$slice": 1 }, "address.pin": -1 }));
        assert_eq!(names(&project), ["_id", "customer_id", "address.city", "tags", "orders.order_id", "orders.items"]);
        assert_eq!(project.get("tags"), Some(&bson!({ "$slice": 1 })));
    }

    #[test]
    fn lists_which_are_matched_come_alone() {
        // `$elemMatch` alone : MongoDB answers with the list and the id of the row.
        assert_eq!(
            selected(&bson!({ "orders": { "$elemMatch": { "order_id": 5 } } })),
            doc! { "orders": { "$elemMatch": { "order_id": 5 } }, "_id": 1 }
        );
        assert_eq!(
            selected(&bson!({ "orders": { "$elemMatch": {} }, "tags": { "$elemMatch": { "$eq": "a" } } })),
            doc! { "tags": { "$elemMatch": { "$eq": "a" } }, "orders": { "$elemMatch": {} }, "_id": 1 }
        );
        // Next to a list which is cut, or to a column which is left out, the other columns are left in.
        let project = selected(&bson!({ "orders": { "$elemMatch": { "order_id": 5 } }, "tags": { "$slice": 1 } }));
        assert_eq!(
            names(&project),
            ["_id", "customer_id", "first_name", "address.city", "address.pin", "tags", "orders"]
        );
        assert_eq!(project.get("orders"), Some(&bson!({ "$elemMatch": { "order_id": 5 } })));
        assert_eq!(project.get("tags"), Some(&bson!({ "$slice": 1 })));
        let project = selected(&bson!({ "first_name": 0, "orders": { "$elemMatch": {} } }));
        assert_eq!(names(&project), ["_id", "customer_id", "address.city", "address.pin", "tags", "orders"]);
    }

    #[test]
    fn slice_takes_numbers_and_nothing_which_reads_another_column() {
        let cut = |with: Bson| selected(&bson!({ "first_name": 1, "tags": { "$slice": with } })).get("tags").cloned();
        // How many items : from the end below zero, none for zero. MongoDB drops what follows the point.
        for count in [bson!(2), bson!(-2), bson!(0), bson!(1.5), Bson::Int64(3)] {
            assert_eq!(cut(count.clone()), Some(bson!({ "$slice": count })));
        }
        assert_eq!(cut(bson!([1, 2])), Some(bson!({ "$slice": [1, 2] })));
        assert_eq!(cut(bson!([-3, 2])), Some(bson!({ "$slice": [-3, 2] })));
        // A query string writes numbers as texts.
        assert_eq!(cut(bson!("2")), Some(bson!({ "$slice": 2 })));
        assert_eq!(cut(bson!(["-3", " 2 "])), Some(bson!({ "$slice": [-3, 2] })));

        // Anything else MongoDB takes for an expression, which reads whatever column it names.
        for with in [
            bson!(["$first_name", 1]),
            bson!(["$orders", 1, 2]),
            bson!([[1, 2, 3], 1]),
            bson!([1]),
            bson!([]),
            bson!([1, 2, 3]),
            bson!([1, 0]),
            bson!([1, -1]),
            bson!([1, 0.5]),
            bson!([1, "x"]),
            bson!(["x", 1]),
            bson!("x"),
            bson!(""),
            bson!("$first_name"),
            bson!({}),
            bson!({ "$size": "$orders" }),
            bson!(null),
            bson!(true),
            Bson::Undefined,
            Bson::Double(f64::NAN),
            Bson::Double(f64::INFINITY),
        ] {
            assert_eq!(
                refused(&bson!({ "first_name": 1, "tags": { "$slice": with } })),
                "Please provide $slice of 'tags' in select as a number, or as [skip, limit] with a limit of 1 or more."
            );
        }
        // Alone and next to columns which are left out too.
        assert!(refused(&bson!({ "orders.items": { "$slice": ["$tags", 1] } })).contains("$slice of 'orders.items'"));
        assert!(refused(&bson!({ "first_name": 0, "tags": { "$slice": "x" } })).contains("$slice of 'tags'"));

        for with in [bson!(5), bson!("x"), bson!([{ "order_id": 1 }]), bson!(null), bson!(true)] {
            assert_eq!(
                refused(&bson!({ "orders": { "$elemMatch": with } })),
                "Please provide $elemMatch of 'orders' in select as an object."
            );
        }
    }

    #[test]
    fn the_item_a_row_was_found_by_and_how_well_it_matches_a_search_are_selected() {
        let score = || bson!({ "$meta": "textScore" });
        assert_eq!(
            selected(&bson!({ "orders.$": 1, "score": score() })),
            doc! { "_id": 1, "orders.$": 1, "score": score() }
        );
        // The score alone comes with every column, as MongoDB has it.
        let all = selected(&bson!({ "score": score() }));
        assert_eq!(all.get("score"), Some(&score()));
        assert!(all.contains_key("tags") && all.contains_key("orders.order_id"), "{all}");
        // An index says more than a column. And what is computed is no column.
        for (select, unknown) in [
            (bson!({ "key": { "$meta": "indexKey" } }), "[key]"),
            (bson!({ "twice": { "$multiply": ["$salary", 2] } }), "[twice]"),
            (bson!({ "nope.$": 1 }), "[nope]"),
        ] {
            match projection(&select, Some(&customers()), Family::Documents, false, None) {
                Err(Thrown::Exception(said)) => assert!(said.message.contains(unknown), "{}", said.message),
                other => panic!("{select} is refused, not {other:?}"),
            }
        }
    }

    #[test]
    fn what_shapes_no_list_selects_its_column_as_before() {
        // An expression of MongoDB reads any column of the row : nothing is computed, the column is selected.
        assert_eq!(
            selected(&bson!({ "first_name": { "$toUpper": "$customer_id" }, "customer_id": 1 })),
            doc! { "customer_id": 1, "first_name": 1, "_id": 1 }
        );
        // Two operators at once, a selection inside a selection, a list.
        assert_eq!(
            selected(&bson!({
                "customer_id": 1, "tags": { "$slice": 1, "$elemMatch": {} }, "address": { "city": 1 }, "orders": [1],
            })),
            doc! { "customer_id": 1, "address": 1, "tags": 1, "orders": 1, "_id": 1 }
        );
        // Alone it names no column : every column is selected.
        assert_eq!(selected(&bson!({ "first_name": { "$toUpper": "$customer_id" } })).keys().count(), 8);
        // A query which says it is grouped : MongoDB groups nothing here, and would compute what it is given.
        let schema = customers();
        let select = bson!({ "customer_id": 1, "first_name": { "$toUpper": "$customer_id" }, "tags": { "$slice": 1 } });
        assert_eq!(
            projection(&select, Some(&schema), Family::Documents, true, None).expect("valid"),
            doc! { "customer_id": 1, "first_name": 1, "tags": { "$slice": 1 } }
        );
        // A list the schema does not have.
        let Err(Thrown::Exception(exception)) =
            projection(&bson!({ "nope": { "$slice": 1 } }), Some(&schema), Family::Documents, false, None)
        else {
            panic!("refused")
        };
        assert_eq!(exception.message, "Unable to find [nope] columns in schema of [mongodb → inventory → customers].");
    }

    #[test]
    fn a_table_of_an_sql_database_has_no_lists_to_shape() {
        let schema = customers();
        let sql = |select: Bson, grouped: bool| {
            projection(&select, Some(&schema), Family::Sql, grouped, None).expect("valid")
        };
        // The column is selected as it is, and alone it names no column : as before.
        assert_eq!(
            sql(bson!({ "first_name": 1, "tags": { "$slice": 2 } }), false),
            doc! { "first_name": 1, "tags": 1, "_id": 1 }
        );
        assert_eq!(sql(bson!({ "tags": { "$slice": ["$first_name", 1] } }), false).get("tags"), Some(&bson!(1)));
        assert_eq!(sql(bson!({ "tags": { "$elemMatch": 5 } }), false).keys().count(), 8);
        // What a grouped query selects is an expression of the builder of SQL.
        assert_eq!(
            sql(bson!({ "first_name": 1, "customer_id": { "$sum": "customer_id" } }), true),
            doc! { "customer_id": { "$sum": "customer_id" }, "first_name": 1 }
        );
    }

    #[test]
    fn what_else_an_answer_needs_is_selected_with_what_was_asked_for() {
        let mut project = doc! { "first_name": 1, "orders": { "$slice": 1 }, "address": 1, "tags": 0 };
        // A column which is not selected yet, and one which is.
        select_also(&mut project, "customer_id");
        select_also(&mut project, "first_name");
        // A list which is shaped stays as it was asked for, and its columns come with it.
        select_also(&mut project, "orders");
        select_also(&mut project, "orders.order_id");
        select_also(&mut project, "orders.item.name");
        // A column of an object which is selected comes with the object.
        select_also(&mut project, "address.city");
        // What holds the column is left out : the column is named, as before.
        select_also(&mut project, "tags.name");
        assert_eq!(
            project,
            doc! {
                "first_name": 1, "orders": { "$slice": 1 }, "address": 1, "tags": 0, "customer_id": 1, "tags.name": 1,
            }
        );
        // A column which is left out is selected when it is needed, as before.
        let mut project = doc! { "first_name": 1, "ref": 0 };
        select_also(&mut project, "ref");
        assert_eq!(project, doc! { "first_name": 1, "ref": 1 });

        // The column the rows are found by.
        let schema = customers();
        let mongo = Family::Documents;
        let select = bson!({ "first_name": 1, "orders": { "$slice": 1 } });
        assert_eq!(
            projection(&select, Some(&schema), mongo, false, Some("orders.order_id")).expect("valid"),
            doc! { "first_name": 1, "orders": { "$slice": 1 } }
        );
        assert_eq!(
            projection(&select, Some(&schema), mongo, false, Some("customer_id")).expect("valid"),
            doc! { "first_name": 1, "orders": { "$slice": 1 }, "customer_id": 1 }
        );
    }

    #[test]
    fn without_a_schema_a_shaped_list_is_handed_on() {
        let mongo = Family::Documents;
        // As it is : nothing says which columns the table has, and no group of a caller restricts them.
        for select in [
            bson!({ "tags": { "$slice": 2 } }),
            bson!({ "name": 1, "orders": { "$elemMatch": { "qty": "5" } } }),
            bson!({ "tags": { "$slice": ["$other", 1] }, "score": { "$meta": "textScore" } }),
        ] {
            assert_eq!(Bson::Document(projection(&select, None, mongo, false, None).expect("valid")), select);
        }
        // The column the rows are found by : lists which are matched come alone, so it is named next to them.
        assert_eq!(
            projection(&bson!({ "orders": { "$elemMatch": { "qty": 5 } } }), None, mongo, false, Some("ref"))
                .expect("valid"),
            doc! { "orders": { "$elemMatch": { "qty": 5 } }, "ref": 1 }
        );
        // A list which is cut leaves the other columns in : the column comes anyway.
        assert_eq!(
            projection(&bson!({ "tags": { "$slice": 2 } }), None, mongo, false, Some("ref")).expect("valid"),
            doc! { "tags": { "$slice": 2 } }
        );
        // It is in the list which is shaped : MongoDB refuses both at once.
        assert_eq!(
            projection(&bson!({ "a": 1, "orders": { "$slice": 2 } }), None, mongo, false, Some("orders.ref"))
                .expect("valid"),
            doc! { "a": 1, "orders": { "$slice": 2 } }
        );
    }

    #[test]
    fn a_projection_which_is_made_again_stays_what_it_is() {
        for select in [
            bson!({ "tags": { "$slice": "2" } }),
            bson!({ "orders": { "$slice": [1, 2] } }),
            bson!({ "orders.items": { "$slice": -1 } }),
            bson!({ "orders": { "$elemMatch": { "order_id": 5 } } }),
            bson!({ "orders": { "$elemMatch": { "order_id": 5 } }, "tags": { "$slice": 1 } }),
            bson!({ "first_name": 0, "orders": { "$elemMatch": {} } }),
            bson!({ "first_name": 1, "tags": { "$slice": 2 } }),
        ] {
            let once = selected(&select);
            assert_eq!(selected(&Bson::Document(once.clone())), once, "{select}");
        }
    }

    #[test]
    fn an_id_gets_the_type_of_its_column() {
        let schema = customers();
        let hex = "60ae24c8c37cd955cc144162";
        assert_eq!(
            typed_id(Some(hex), Some(&schema), None, Family::Documents).expect("an id"),
            Bson::ObjectId(object_id(hex).expect("an id"))
        );
        assert_eq!(
            typed_id(Some("7"), Some(&schema), Some("customer_id"), Family::Documents).expect("an id"),
            bson!(7)
        );
        assert_eq!(
            typed_id(Some("7"), Some(&schema), Some("first_name"), Family::Documents).expect("an id"),
            bson!("7")
        );

        let message_of = |result: Outcome<Bson>| match result {
            Err(Thrown::Errors(errors)) => errors[0].get_str("message").unwrap_or_default().to_owned(),
            other => panic!("an error, not {other:?}"),
        };
        assert_eq!(
            message_of(typed_id(Some("1"), Some(&schema), None, Family::Documents)),
            "Unable to convert '1' to objectId based on your schema type."
        );
        assert_eq!(message_of(typed_id(None, Some(&schema), None, Family::Documents)), "Please provide id param value");
        assert_eq!(message_of(typed_id(Some(""), None, None, Family::Documents)), "Please provide id param value");
        assert!(message_of(typed_id(Some("x"), Some(&schema), Some("customer_id"), Family::Documents)).contains("'x'"));
        assert!(message_of(typed_id(Some("x"), Some(&schema), Some("nope"), Family::Documents)).contains("nope"));
    }

    #[test]
    fn without_a_schema_an_id_is_what_it_looks_like() {
        assert_eq!(typed_id(Some("12"), None, None, Family::Documents).expect("an id"), bson!(12));
        assert_eq!(typed_id(Some("1.5"), None, None, Family::Documents).expect("an id"), bson!(1.5));
        assert_eq!(typed_id(Some("abc"), None, None, Family::Documents).expect("an id"), bson!("abc"));
        assert!(matches!(
            typed_id(Some("60ae24c8c37cd955cc144162"), None, None, Family::Documents),
            Ok(Bson::ObjectId(_))
        ));
    }
}
