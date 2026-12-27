//! Values of a request, as the types the schema gives their columns (`ConvertObjectToSchema`).
//!
//! A request writes everything as JSON : the id of a row is a text, and so is a date. The schema of a table says
//! what a column holds, so the values of a query are converted before the database sees them, and a column the
//! schema does not have is refused.
//!
//! This is the conversion of a query. What it does to a value is what the Node.js backend does, oddities
//! included : queries stored in the code of an account and in its saved requests rely on them.
//!
//! A query is written as MongoDB writes a filter, and every operator of MongoDB is taken for what it is : what
//! an operator is given is a value of its column (`$gt`, `$in`), operators of the column again (`$not`,
//! `$elemMatch` of a list of values), or something which is no value of the column at all (`$exists`, `$type`,
//! `$size`, `null`). Only the first two are converted. That is where this conversion leaves the Node.js
//! backend, which takes whatever follows an operator for a value of the column.
//!
//! `$like` is the pattern of `LIKE` in every database : MongoDB is asked with the regular expression which
//! matches the same texts ([`like_of`]). The Node.js backend had the ends of the pattern the other way round
//! there (`Bob%` ended with `Bob`).

use std::borrow::Cow;

use am_value::js::number::{number_to_string, string_to_number};
use am_value::js::object;
use am_value::js::value::{as_number, is_empty, is_truthy, to_text, type_of};
use am_value::json5::number_value;
use am_value::moment;
use bson::{Bson, Document, doc, oid::ObjectId};

use super::convert::{add_pattern, like_of, options_in_one_place, regex_of};
use super::flat::{are_operators, is_logical, is_operator};
use super::path::values_at;
use crate::consts::status;
use crate::engine::Family;
use crate::error::{Outcome, ResponseError, Thrown};
use crate::messages::message;

/// What is known about the table whose query is converted.
#[derive(Debug, Clone, Copy)]
pub struct Table<'a> {
    /// The schema of the table.
    pub schema: &'a Document,
    /// The kind of database it is in.
    pub family: Family,
}

/// Converts the values of a query to the types of their columns, in place (`main` with `ESendingTo.QUERY`).
///
/// # Errors
///
/// Errors for the client : a column the schema does not have, a value which is not of the type of its column.
pub fn query(table: Table<'_>, find: &mut Bson) -> Outcome<()> {
    let properties = table.schema.get("properties");
    if properties.is_none_or(is_empty) {
        let text = message("AM_00058", &[]);
        return Err(Thrown::Errors(vec![doc! { "type": "max", "message": text }]));
    }
    let mut run = Run { table, errors: Vec::new() };
    match find {
        Bson::Array(queries) => {
            for one in queries {
                run.process(properties, one)?;
            }
        }
        one => run.process(properties, one)?,
    }
    if run.errors.is_empty() { Ok(()) } else { Err(Thrown::Errors(run.errors)) }
}

/// Converts what the lists of a projection are matched by (`$elemMatch` in `select`) to the types of the columns
/// of their items, as [`query`] converts the same words of a `find` : the id of an item is an id, its date a date.
///
/// # Errors
///
/// See [`query`].
pub fn selection(table: Table<'_>, projection: &mut Document) -> Outcome<()> {
    for (path, shaped) in projection.iter_mut() {
        if super::schema::shaping(shaped) != Some("$elemMatch") {
            continue;
        }
        let mut find = Bson::Document(doc! { path.clone(): shaped.clone() });
        query(table, &mut find)?;
        if let Bson::Document(mut find) = find
            && let Some(matched) = find.remove(path.as_str())
        {
            *shaped = matched;
        }
    }
    Ok(())
}

struct Run<'a> {
    table: Table<'a>,
    errors: Vec<ResponseError>,
}

/// The types a column can have whose values are converted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Number,
    Boolean,
    Date,
    ObjectId,
}

/// What JavaScript throws when a property of nothing is read.
fn type_error(of: &str, reading: &str) -> Thrown {
    Thrown::exception(format!("Cannot read properties of {of} (reading '{reading}')"))
}

/// `node[key]` of a part of the schema.
fn child<'s>(node: Option<&'s Bson>, key: &str) -> Outcome<Option<Cow<'s, Bson>>> {
    match node {
        None | Some(Bson::Undefined) => Err(type_error("undefined", key)),
        Some(Bson::Null) => Err(type_error("null", key)),
        Some(node) => Ok(object::get(node, key)),
    }
}

/// Whether a part of the schema describes one column : an object with `__type`.
fn has_type(node: &Bson) -> bool {
    matches!(node, Bson::Document(property) if property.get("__type").is_some_and(is_truthy))
}

/// Whether a part of the schema is what JavaScript calls an object (`typeof node === 'object'`).
fn is_object(node: &Bson) -> bool {
    type_of(node) == "object"
}

impl Run<'_> {
    fn invalid(&mut self, field: &str, id: &str, data: &[(&str, &Bson)]) {
        let text = message(id, data);
        self.errors.push(doc! { "type": "invalidValue", "field": field, "message": text, "code": status::BAD_REQUEST });
    }

    fn invalid_field(&mut self, nested: &[String], id: &str) {
        let field = nested.join(".");
        let value = Bson::String(field.clone());
        self.invalid(&field, id, &[("field", &value)]);
    }

    fn not_found(&mut self, field: &str, text: String) {
        self.errors.push(doc! {
            "type": "schemaKeyNotFound", "field": field, "message": text, "code": status::BAD_REQUEST,
        });
    }

    fn process(&mut self, properties: Option<&Bson>, data: &mut Bson) -> Outcome<()> {
        self.check_keys(properties, data, &mut Vec::new());
        if !self.errors.is_empty() {
            return Ok(());
        }
        self.convert_keys(properties, data, None, &mut Vec::new())
    }

    /// Every column of the query must be one of the schema (`removeKeys`).
    fn check_keys(&mut self, properties: Option<&Bson>, data: &Bson, nested: &mut Vec<String>) {
        if !self.errors.is_empty() || matches!(data, Bson::ObjectId(_)) {
            return;
        }
        match properties {
            Some(Bson::String(_)) => return,
            Some(node) if has_type(node) => return,
            _ => {}
        }
        for key in object::keys(data) {
            let Some(value) = object::get(data, &key) else { continue };
            nested.push(key.clone());
            if is_logical(&key) {
                if let Bson::Array(queries) = value.as_ref() {
                    for one in queries {
                        self.check_keys(properties, one, nested);
                    }
                } else {
                    self.invalid_field(nested, "AM_00020");
                }
            } else if !is_operator(&key) {
                // A query can name a nested column with dots, and an item of a list by its position.
                let found = properties.is_some_and(|node| {
                    at_positions(node, &key).is_some_and(is_truthy)
                        || values_at(node, &key).first().is_some_and(|first| is_truthy(first))
                }) || self.is_in_free_data(properties, &key);
                if !found {
                    // `${schema.collectionName}` : a schema without the name writes `undefined`.
                    let table = self.table.schema.get("collectionName").map_or_else(|| "undefined".to_owned(), to_text);
                    self.not_found(&key, format!("'{key}' property not found in '{table}' schema in find query."));
                    nested.pop();
                    return;
                }
                let property = properties.and_then(|node| object::get(node, &key));
                match (value.as_ref(), property.as_deref()) {
                    (Bson::Array(items), Some(Bson::Array(of_items))) => {
                        for item in items {
                            self.check_keys(of_items.first(), item, nested);
                        }
                    }
                    (Bson::Array(_), _) => {}
                    (value, Some(property)) if is_object(value) && is_object(property) && !has_type(property) => {
                        self.check_keys(Some(property), value, nested);
                    }
                    _ => {}
                }
            }
            nested.pop();
        }
    }

    /// Converts the values of an object of the query (`convertKeys`).
    fn convert_keys(
        &mut self,
        properties: Option<&Bson>,
        data: &mut Bson,
        previous_key: Option<&str>,
        nested: &mut Vec<String>,
    ) -> Outcome<()> {
        let Bson::Document(object) = data else { return Ok(()) };
        let keys: Vec<String> = object.keys().cloned().collect();
        for key in keys {
            let Some(value) = object.get_mut(&key) else { continue };
            nested.push(key.clone());

            if is_logical(&key) {
                if let Bson::Array(queries) = value {
                    for one in queries {
                        self.convert_keys(properties, one, previous_key, nested)?;
                    }
                } else {
                    self.invalid_field(nested, "AM_00009");
                }
                nested.pop();
                continue;
            }
            if is_operator(&key) {
                if key == "$expr" {
                    expression(properties, value);
                } else if key == "$elemMatch" {
                    if let Some(Bson::Array(of_items)) = properties {
                        self.convert_keys(of_items.first(), value, previous_key, nested)?;
                    } else {
                        // The operator is used for a column which is no list.
                        let field = previous_key.map_or(Bson::Null, |key| Bson::String(key.to_owned()));
                        self.invalid(&nested.join("."), "AM_00112", &[("field", &field)]);
                    }
                } else if matches!(properties, Some(Bson::Array(_))) {
                    // The other operators of a list of objects which hold queries of its items.
                    match (key.as_str(), value) {
                        ("$not", operators @ Bson::Document(_)) => {
                            self.convert_keys(properties, operators, previous_key, nested)?;
                        }
                        ("$all", Bson::Array(items)) => {
                            for item in items.iter_mut().filter(|item| matches!(item, Bson::Document(_))) {
                                self.convert_keys(properties, item, previous_key, nested)?;
                            }
                        }
                        ("$size", size @ Bson::String(_)) => as_a_number(size),
                        _ => {}
                    }
                }
                nested.pop();
                continue;
            }

            // What the schema says about the column is read for a list and for an object only : a plain value
            // is looked up by its path below.
            let property = if is_object(value) { child(properties, &key)? } else { None };
            if let Bson::Array(items) = value {
                if let Some(Bson::Array(of_items)) = property.as_deref() {
                    let first = of_items.first();
                    let plain = first.is_some_and(|first| {
                        matches!(first, Bson::String(_))
                            || matches!(first, Bson::Document(property) if property.contains_key("__type"))
                    });
                    if plain {
                        // A list of values : each one is of the type of the list.
                        let (kind, virtual_field) = match first {
                            Some(Bson::Document(property)) => {
                                let kind = match property.get("__type") {
                                    Some(Bson::Array(kinds)) if !kinds.is_empty() => kinds.first(),
                                    other => other,
                                };
                                (kind.cloned(), property.get("isVirtualField").is_some_and(is_truthy))
                            }
                            other => (other.cloned(), false),
                        };
                        let kind = kind.unwrap_or(Bson::Undefined);
                        for item in items.iter_mut() {
                            let converted = self.convert(&kind, std::mem::take(item), &key, nested);
                            *item = converted;
                        }
                        if virtual_field {
                            object.remove(&key);
                        }
                    } else {
                        // A list of objects : each one is converted with what the schema says about the items.
                        let wanted = first.map_or("undefined", type_of);
                        for item in items.iter_mut() {
                            if type_of(item) == wanted {
                                self.convert_keys(first, item, Some(&key), nested)?;
                            } else if !matches!(item, Bson::Undefined) {
                                self.invalid_field(nested, "AM_00087");
                            }
                        }
                    }
                } else {
                    // Many values for a column which holds one : a text can be compared with a list.
                    let kind = match property.as_deref() {
                        Some(Bson::String(kind)) => Some(Bson::String(kind.clone())),
                        Some(Bson::Document(property)) => property.get("__type").cloned(),
                        Some(Bson::Null) => return Err(type_error("null", "__type")),
                        None | Some(Bson::Undefined) => return Err(type_error("undefined", "__type")),
                        Some(_) => None,
                    };
                    let is_free = self.table.family == Family::Documents
                        && property.as_deref().is_some_and(super::schema::is_json);
                    if matches!(&kind, Some(Bson::String(kind)) if kind == "string") {
                        let converted = self.converted_value(property.as_deref(), std::mem::take(value), &key, nested);
                        *value = converted;
                    } else if !is_free {
                        self.invalid_field(nested, "AM_00087");
                    }
                }
            } else if is_object(value)
                && let Some(property) = property.as_deref().filter(|property| is_object(property))
            {
                if matches!(property, Bson::Null) {
                    return Err(type_error("null", "__type"));
                }
                if has_type(property) {
                    self.convert_at_path(properties, object, &key, nested);
                } else if let Some(kind) = kind_of_values(property)
                    && matches!(value, Bson::Document(operators) if !operators.is_empty() && are_operators(operators))
                {
                    // A list of values asked with operators (`{ scores: { $gt: 5 } }`, `{ tags: { $all: [...] } }`) :
                    // what they are given are values of the list.
                    let converted = self.convert(&kind, std::mem::take(value), &key, nested);
                    *value = converted;
                } else {
                    self.convert_keys(Some(property), value, Some(&key), nested)?;
                }
            } else {
                self.convert_at_path(properties, object, &key, nested);
            }
            nested.pop();
        }
        Ok(())
    }

    /// Whether a path goes into a column of free data (`meta.color`) of a database of documents : the schema says nothing of
    /// what is in it, and nothing of it is converted.
    fn is_in_free_data(&self, properties: Option<&Bson>, path: &str) -> bool {
        self.table.family == Family::Documents && super::schema::json_column_of(properties, path).is_some()
    }

    /// Converts the value of a column which is found in the schema by its path.
    fn convert_at_path(&mut self, properties: Option<&Bson>, object: &mut Document, key: &str, nested: &[String]) {
        // `orders.0.qty` : the position of an item is a step of the row, the schema has none for it.
        if self.is_in_free_data(properties, key) {
            return;
        }
        let positioned = properties.and_then(|node| at_positions(node, key));
        let found = match positioned {
            Some(_) => Vec::new(),
            None => properties.map(|node| values_at(node, key)).unwrap_or_default(),
        };
        let property = positioned.or_else(|| found.first().map(AsRef::as_ref));
        let Some(value) = object.get_mut(key) else { return };
        let converted = self.converted_value(property, std::mem::take(value), key, nested);
        *value = converted;
        if matches!(property, Some(Bson::Document(property)) if property.get("isVirtualField").is_some_and(is_truthy)) {
            object.remove(key);
        }
    }

    /// The value as the type its column has (`getConvertedValue`).
    fn converted_value(&mut self, property: Option<&Bson>, value: Bson, key: &str, nested: &[String]) -> Bson {
        let Some(property) = property.filter(|property| is_truthy(property)) else {
            let text = if is_operator(key) {
                format!("Operator '{key}' is not supported.")
            } else {
                format!("Property not found in schema for key '{key}'.")
            };
            self.not_found(key, text);
            return Bson::Undefined;
        };
        let kind = match property {
            Bson::Document(property) => property.get("__type").cloned().unwrap_or(Bson::Undefined),
            other => other.clone(),
        };
        self.convert(&kind, value, key, nested)
    }

    /// The value as a type (`getConvertedValueHelper`).
    fn convert(&mut self, kind: &Bson, value: Bson, key: &str, nested: &[String]) -> Bson {
        if matches!(value, Bson::Null | Bson::Undefined) {
            return value;
        }
        match kind.as_str() {
            Some("string") => self.text(value),
            Some("number") => self.number(value, key, nested),
            Some("boolean") => self.boolean(value, key, nested),
            Some("date") => self.date(value, nested),
            Some("objectId") => self.object_id(value, nested),
            _ => value,
        }
    }

    /// What an operator of a column is given which is no value of the column, and so is not converted as one :
    /// nothing (`null` : the column holds no value), something about the column (whether it is there, the kind
    /// of its values, the size of its list, a place), or operators of the column again (`$not`, and `$elemMatch`
    /// of a list of values), which are converted in their turn. Says whether the operand is one of these.
    fn is_no_value(&mut self, kind: Kind, operator: &str, operand: &mut Bson, key: &str, nested: &[String]) -> bool {
        match operator {
            "$not" | "$elemMatch" => {
                if matches!(operand, Bson::Document(operators) if !operators.is_empty() && are_operators(operators)) {
                    let operators = std::mem::take(operand);
                    *operand = match kind {
                        Kind::Number => self.number(operators, key, nested),
                        Kind::Boolean => self.boolean(operators, key, nested),
                        Kind::Date => self.date(operators, nested),
                        Kind::ObjectId => self.object_id(operators, nested),
                    };
                }
                true
            }
            "$exists" | "$isNull" => {
                if matches!(operand, Bson::String(_)) {
                    *operand = Bson::Boolean(to_boolean(operand));
                }
                true
            }
            "$size" => {
                as_a_number(operand);
                true
            }
            "$type" | "$options" | "$geoWithin" | "$geoIntersects" | "$near" | "$nearSphere" | "$maxDistance"
            | "$minDistance" => true,
            _ => matches!(operand, Bson::Null),
        }
    }

    /// A value for a text column (`getStringValue`).
    fn text(&mut self, mut value: Bson) -> Bson {
        match &mut value {
            Bson::RegularExpression(_) | Bson::ObjectId(_) => value,
            // A date has no keys of its own : it counts as an empty object.
            Bson::DateTime(_) => Bson::String(String::new()),
            Bson::Document(object) => {
                if object.is_empty() {
                    return Bson::String(String::new());
                }
                self.operators_of_text(object);
                value
            }
            Bson::Array(items) => {
                if items.is_empty() {
                    return Bson::String(String::new());
                }
                value
            }
            other => Bson::String(lodash_to_string(other)),
        }
    }

    /// `$regex` and `$like` of a text column become what the database takes (`convertValueBasedOnOperatorKey`).
    fn operators_of_text(&mut self, object: &mut Document) {
        if !are_operators(object) {
            return;
        }
        let keys: Vec<String> = object.keys().cloned().collect();
        for key in keys {
            if key == "$regex" || key == "$like" {
                match object.get(&key) {
                    Some(Bson::RegularExpression(_)) => {}
                    Some(pattern @ Bson::String(text)) if !text.is_empty() => {
                        if self.table.family == Family::Documents {
                            // MongoDB has no `LIKE` : the pattern is the regular expression of the same texts.
                            let regex = if key == "$like" { like_of(pattern) } else { regex_of(pattern) };
                            if let Some(regex) = regex {
                                object.remove(&key);
                                add_pattern(object, regex);
                                options_in_one_place(object);
                            }
                        } else if key == "$regex"
                            && !object.contains_key("$options")
                            && !object.contains_key("$like")
                            && (text.starts_with('%') || text.ends_with('%'))
                        {
                            // `%` at an end : the pattern of `LIKE` which `$regex` always took here. (With `$options`, or
                            // beside a `$like`, the builder reads it as one itself.)
                            let pattern = text.clone();
                            object.remove(&key);
                            object.insert("$like", pattern);
                        }
                    }
                    _ => self.errors.push(doc! {
                        "message": "Please provide valid value for $like.", "code": status::BAD_REQUEST,
                    }),
                }
            } else if key == "$exists" || key == "$isNull" {
                if let Some(flag @ Bson::String(_)) = object.get_mut(&key) {
                    *flag = Bson::Boolean(to_boolean(flag));
                }
            } else if key == "$size" {
                if let Some(size) = object.get_mut(&key) {
                    as_a_number(size);
                }
            } else if let Some(Bson::Document(nested)) = object.get_mut(&key)
                && are_operators(nested)
            {
                self.operators_of_text(nested);
            }
        }
    }

    /// A value for a number column.
    fn number(&mut self, mut value: Bson, key: &str, nested: &[String]) -> Bson {
        let field = Bson::String(nested.join("."));
        if !is_object(&value) {
            let number = to_number(&value);
            if number.is_nan() {
                self.invalid(&nested.join("."), "AM_00014", &[("field", &field)]);
                return value;
            }
            return number_value(number);
        }
        let Some(operators) = operator_keys(&value) else {
            let number = to_number(&value);
            if number.is_nan() {
                self.invalid(&nested.join("."), "AM_00014", &[("field", &field)]);
                return Bson::Undefined;
            }
            return number_value(number);
        };
        let Bson::Document(object) = &mut value else { return value };
        for operator in operators {
            let Some(operand) = object.get_mut(&operator) else { continue };
            if self.is_no_value(Kind::Number, &operator, operand, key, nested) {
                continue;
            }
            match operand {
                Bson::Array(items) => {
                    let mut numbers = Vec::with_capacity(items.len());
                    for item in items.iter() {
                        // `null` is a value a list can hold : it asks for the rows whose column holds none.
                        if matches!(item, Bson::Null) {
                            numbers.push(Bson::Null);
                            continue;
                        }
                        // An object stands for a row : its value of this column counts.
                        let number = if is_object(item) {
                            object::get(item, key).map_or(f64::NAN, |of_row| to_number(&of_row))
                        } else {
                            to_number(item)
                        };
                        if number.is_nan() {
                            self.invalid(&nested.join("."), "AM_00013", &[("field", &field), ("value", item)]);
                        } else {
                            numbers.push(number_value(number));
                        }
                    }
                    *operand = Bson::Array(numbers);
                }
                Bson::String(_) => {
                    let number = to_number(operand);
                    if number.is_nan() {
                        let shown = operand.clone();
                        self.invalid(&nested.join("."), "AM_00011", &[("field", &field), ("value", &shown)]);
                    } else {
                        *operand = number_value(number);
                    }
                }
                other if is_object(other) => {
                    let number = to_number(other);
                    if number.is_nan() {
                        return value; // an object is no number : the query stays as it is.
                    }
                    *other = number_value(number);
                }
                _ => {}
            }
        }
        value
    }

    /// A value for a date column.
    fn date(&mut self, mut value: Bson, nested: &[String]) -> Bson {
        if !is_truthy(&value) {
            return value;
        }
        if !is_object(&value) {
            return match moment::parse_iso(&value) {
                Some(millis) => date_of(millis),
                None => {
                    self.invalid_field(nested, "AM_00015");
                    value
                }
            };
        }
        let Some(operators) = operator_keys(&value) else { return value };
        let Bson::Document(object) = &mut value else { return value };
        let mut converted = Document::new();
        for operator in operators {
            let Some(operand) = object.get_mut(&operator) else { continue };
            if self.is_no_value(Kind::Date, &operator, operand, "", nested) {
                converted.insert(operator, operand.clone());
                continue;
            }
            match operand {
                Bson::String(_) => match moment::parse_iso(operand) {
                    Some(millis) => {
                        converted.insert(operator, date_of(millis));
                    }
                    None => {
                        self.invalid_field(nested, "AM_00015");
                        converted.insert(operator, operand.clone());
                    }
                },
                Bson::DateTime(_) => {
                    converted.insert(operator, operand.clone());
                }
                Bson::Array(items) => {
                    // What is no date stays what it is : a caller may want to compare with something else.
                    for item in items.iter_mut() {
                        if let Some(millis) = moment::parse_iso(item) {
                            *item = date_of(millis);
                        }
                    }
                    converted.insert(operator, operand.clone());
                }
                other if is_object(other) => {
                    let mut dates = Document::new();
                    if let Bson::Document(inner) = &*other {
                        for (name, part) in inner {
                            match moment::parse_iso(part) {
                                Some(millis) => {
                                    dates.insert(name.clone(), date_of(millis));
                                }
                                None => {
                                    self.invalid_field(nested, "AM_00015");
                                    dates.insert(name.clone(), other.clone());
                                }
                            }
                        }
                    }
                    converted.insert(operator, dates);
                }
                _ => return value, // a number, a boolean : the query stays as it is.
            }
        }
        Bson::Document(converted)
    }

    /// A value for a boolean column.
    fn boolean(&mut self, mut value: Bson, key: &str, nested: &[String]) -> Bson {
        if !is_object(&value) {
            return Bson::Boolean(to_boolean(&value));
        }
        let Some(operators) = operator_keys(&value) else { return value };
        let Bson::Document(object) = &mut value else { return value };
        for operator in operators {
            let Some(operand) = object.get_mut(&operator) else { continue };
            if self.is_no_value(Kind::Boolean, &operator, operand, key, nested) {
                continue;
            }
            match operand {
                Bson::Array(items) => {
                    for item in items.iter_mut().filter(|item| !matches!(item, Bson::Null)) {
                        *item = Bson::Boolean(to_boolean(item));
                    }
                }
                Bson::String(_) => *operand = Bson::Boolean(to_boolean(operand)),
                _ => {}
            }
        }
        value
    }

    /// A value for a column which holds ids of MongoDB.
    fn object_id(&mut self, mut value: Bson, nested: &[String]) -> Bson {
        if matches!(value, Bson::ObjectId(_)) {
            return value;
        }
        if !is_object(&value) {
            if !is_truthy(&value) {
                return value;
            }
            return match to_object_id(&value) {
                Some(id) => Bson::ObjectId(id),
                None => {
                    self.invalid_field(nested, "AM_00019");
                    Bson::Undefined
                }
            };
        }
        let Some(operators) = operator_keys(&value) else { return value };
        let Bson::Document(object) = &mut value else { return value };
        for operator in operators {
            let Some(operand) = object.get_mut(&operator) else { continue };
            if self.is_no_value(Kind::ObjectId, &operator, operand, "", nested) {
                continue;
            }
            match operand {
                Bson::Array(items) => {
                    let mut ids = Vec::with_capacity(items.len());
                    for item in items.iter() {
                        match item {
                            Bson::Null | Bson::ObjectId(_) => ids.push(item.clone()),
                            Bson::String(text) if text.is_empty() => ids.push(item.clone()),
                            other => match to_object_id(other) {
                                Some(id) => ids.push(Bson::ObjectId(id)),
                                None => {
                                    self.invalid_field(nested, "AM_00019");
                                    return Bson::Undefined;
                                }
                            },
                        }
                    }
                    *operand = Bson::Array(ids);
                }
                Bson::String(text) if text.encode_utf16().count() > 1 => match super::schema::object_id(text) {
                    Some(id) => *operand = Bson::ObjectId(id),
                    None => {
                        self.invalid_field(nested, "AM_00019");
                        return Bson::Undefined;
                    }
                },
                _ => {}
            }
        }
        value
    }
}

/// The values an expression (`$expr`) compares a column with, as the types the schema gives the column, in place : a date and
/// an id are texts in JSON, and no database takes such a text for one beside a column. `{ $gt: ["$created", "2024-02-29"] }`
/// compares dates, wherever in the expression it stands. What is no value of the type stays as it was written.
fn expression(properties: Option<&Bson>, value: &mut Bson) {
    /// The type of the column a side names (`"$created"`).
    fn kind_of(properties: Option<&Bson>, side: &Bson) -> Option<String> {
        let path = side.as_str()?.strip_prefix('$').filter(|path| !path.is_empty() && !path.starts_with('$'))?;
        let node = properties?;
        let found = values_at(node, path);
        let property = at_positions(node, path).or_else(|| found.first().map(AsRef::as_ref))?;
        let kind = match property {
            Bson::Document(property) => property.get("__type")?.clone(),
            // A list of values : what it is compared with is one of them, or a list of them.
            Bson::Array(_) => kind_of_values(property)?,
            other => other.clone(),
        };
        kind.as_str().map(str::to_owned)
    }
    fn typed(side: &mut Bson, kind: &str) {
        match side {
            // Another column, a variable of MongoDB.
            Bson::String(text) if text.starts_with('$') => {}
            Bson::Array(items) => items.iter_mut().for_each(|item| typed(item, kind)),
            Bson::Document(object) => {
                if let Some(literal) = object.get_mut("$literal") {
                    let literal = std::mem::take(literal);
                    // (A text which starts with `$` is a value here.)
                    object.insert("$literal", value_as(&literal, kind).unwrap_or(literal));
                }
            }
            other => {
                if let Some(value) = value_as(other, kind) {
                    *other = value;
                }
            }
        }
    }
    fn value_as(value: &Bson, kind: &str) -> Option<Bson> {
        match (kind, value) {
            ("date", Bson::String(_)) => moment::parse_iso(value).map(date_of),
            ("objectId", Bson::String(text)) => super::schema::object_id(text).map(Bson::ObjectId),
            ("number", Bson::String(_)) => Some(to_number(value)).filter(|number| !number.is_nan()).map(number_value),
            ("string", number) if as_number(number).is_some() => Some(Bson::String(lodash_to_string(number))),
            _ => None,
        }
    }
    match value {
        Bson::Array(items) => items.iter_mut().for_each(|item| expression(properties, item)),
        Bson::Document(object) => {
            for (operator, operand) in object.iter_mut() {
                if operator == "$literal" {
                    continue;
                }
                let compares =
                    matches!(operator.as_str(), "$eq" | "$ne" | "$gt" | "$gte" | "$lt" | "$lte" | "$cmp" | "$in");
                if let Bson::Array(sides) = operand
                    && let [left, right] = sides.as_mut_slice()
                    && compares
                {
                    let (of_left, of_right) = (kind_of(properties, left), kind_of(properties, right));
                    if let Some(kind) = of_right {
                        typed(left, &kind);
                    }
                    if let Some(kind) = of_left {
                        typed(right, &kind);
                    }
                }
                expression(properties, operand);
            }
        }
        _ => {}
    }
}

/// The names of the operators of an object, when it has some and nothing else (`getOperatorKey`).
fn operator_keys(value: &Bson) -> Option<Vec<String>> {
    let keys = object::keys(value);
    // The id of MongoDB is an object with a property of its own, which is no operator.
    if keys.is_empty() || matches!(value, Bson::ObjectId(_)) || !keys.iter().all(|key| is_operator(key)) {
        return None;
    }
    Some(keys)
}

/// The type of the values of a list of the schema which holds values, not objects : `["string"]`,
/// `[{ __type: "number" }]`.
fn kind_of_values(property: &Bson) -> Option<Bson> {
    let Bson::Array(of_items) = property else { return None };
    match of_items.first()? {
        kind @ Bson::String(_) => Some(kind.clone()),
        Bson::Document(item) => match item.get("__type")? {
            Bson::Array(kinds) if !kinds.is_empty() => kinds.first().cloned(),
            kind => Some(kind.clone()),
        },
        _ => None,
    }
}

/// What the schema says about a path which names an item of a list by its position : `orders.0.qty` is the
/// `qty` of the items of `orders`, and `scores.2` an item of `scores`. The position is a step of the row, the
/// schema has none for it. `None` for a path without such a step.
fn at_positions<'s>(properties: &'s Bson, key: &str) -> Option<&'s Bson> {
    // No digit, no position : every other path is done here.
    if !key.bytes().any(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let mut node = properties;
    let (mut in_list, mut positioned) = (false, false);
    for step in key.split('.') {
        if in_list && !step.is_empty() && step.bytes().all(|byte| byte.is_ascii_digit()) {
            (in_list, positioned) = (false, true);
            continue;
        }
        let Bson::Document(object) = node else { return None };
        node = object.get(step)?;
        in_list = false;
        if let Bson::Array(of_items) = node {
            node = of_items.first()?;
            in_list = true;
        }
    }
    positioned.then_some(node)
}

/// A number written as a text, as the number it is : `$size` of a query string.
fn as_a_number(value: &mut Bson) {
    if matches!(value, Bson::String(_)) {
        let number = to_number(value);
        if !number.is_nan() {
            *value = number_value(number);
        }
    }
}

/// `convertStringToBoolean` : `false`, `no` and `0` are false, like everything JavaScript counts as false.
#[must_use]
pub fn to_boolean(value: &Bson) -> bool {
    match value {
        Bson::Boolean(flag) => *flag,
        Bson::String(text) => {
            if text.is_empty() {
                return false;
            }
            if text.encode_utf16().count() >= 6 {
                return true;
            }
            !matches!(text.to_lowercase().trim_matches(am_value::js::number::is_js_white_space), "false" | "no" | "0")
        }
        other => is_truthy(other),
    }
}

/// `convertStringToNumber` : a text which is empty or blank is no number, anything else is what lodash's
/// `toNumber` makes of it.
#[must_use]
pub fn to_number(value: &Bson) -> f64 {
    match value {
        Bson::Undefined => f64::NAN,
        Bson::String(text) => {
            if text.trim_matches(am_value::js::number::is_js_white_space).is_empty() {
                f64::NAN
            } else {
                string_to_number(text)
            }
        }
        Bson::ObjectId(id) => string_to_number(&id.to_hex()),
        Bson::Document(_) | Bson::RegularExpression(_) => f64::NAN,
        other => as_number(other).unwrap_or_else(|| am_value::js::value::to_number(other)),
    }
}

/// lodash `_.toString` of a value which is no object.
pub(super) fn lodash_to_string(value: &Bson) -> String {
    match as_number(value) {
        Some(number) if number == 0.0 && number.is_sign_negative() => "-0".to_owned(),
        Some(number) => number_to_string(number),
        None => am_value::js::value::to_text(value),
    }
}

fn date_of(millis: i64) -> Bson {
    Bson::DateTime(bson::DateTime::from_millis(millis))
}

/// `new ObjectId(value)`, and for a number the id of that time (`getObjectId`). `None` when the driver of
/// Node.js throws.
fn to_object_id(value: &Bson) -> Option<ObjectId> {
    match value {
        Bson::ObjectId(id) => Some(*id),
        Bson::String(text) => super::schema::object_id(text),
        // An object with an `id` which is the text of an id.
        Bson::Document(object) => object.get_str("id").ok().and_then(super::schema::object_id),
        other => {
            let number = as_number(other)?;
            // The first four bytes are the seconds of the time, as a 32 bit number.
            #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "ToUint32 of JavaScript")]
            let seconds = if number.is_finite() { (number.trunc().rem_euclid(4_294_967_296.0)) as u32 } else { 0 };
            let mut bytes = [0u8; 12];
            bytes[..4].copy_from_slice(&seconds.to_be_bytes());
            Some(ObjectId::from_bytes(bytes))
        }
    }
}

#[cfg(test)]
mod tests {
    use bson::bson;

    use super::*;

    fn customers() -> Document {
        doc! {
            "collectionName": "customers",
            "properties": {
                "_id": "objectId",
                "customer_id": { "__type": "number" },
                "first_name": { "__type": "string" },
                "is_active": "boolean",
                "created": "date",
                "owner": { "__type": "objectId" },
                "address": { "city": "string", "pin": { "__type": "number" } },
                "tags": ["string"],
                "scores": [{ "__type": "number" }],
                "owner_ids": ["objectId"],
                "stamps": ["date"],
                "flags": [{ "__type": "boolean" }],
                "orders": [{ "order_id": "number", "placed": "date", "item": { "name": "string" } }],
                "location": { "type": "string", "coordinates": ["number"] },
                "total": { "__type": "number", "isVirtualField": true },
            },
        }
    }

    fn converted(find: Bson) -> Result<Bson, Vec<ResponseError>> {
        converted_for(Family::Documents, find)
    }

    fn converted_for(family: Family, find: Bson) -> Result<Bson, Vec<ResponseError>> {
        let schema = customers();
        let table = Table { schema: &schema, family };
        let mut find = find;
        match query(table, &mut find) {
            Ok(()) => Ok(find),
            Err(Thrown::Errors(errors)) => Err(errors),
            Err(other) => panic!("errors for the client, not {other:?}"),
        }
    }

    const ID: &str = "60ae24c8c37cd955cc144162";
    const DAY: &str = "2020-01-02T03:04:05.678Z";

    fn id() -> ObjectId {
        ObjectId::parse_str(ID).expect("an id")
    }

    fn day() -> bson::DateTime {
        bson::DateTime::from_millis(1_577_934_245_678)
    }

    fn messages(find: Bson) -> Vec<String> {
        converted(find)
            .expect_err("refused")
            .iter()
            .map(|error| error.get_str("message").unwrap_or_default().to_owned())
            .collect()
    }

    #[test]
    fn values_get_the_type_of_their_column() {
        let id = ObjectId::parse_str("60ae24c8c37cd955cc144162").expect("an id");
        let find = bson!({
            "_id": "60ae24c8c37cd955cc144162", "customer_id": "12", "first_name": 5, "is_active": "no",
            "address.pin": " 7 ", "address.city": true, "created": "2020-01-02T03:04:05.678Z",
        });
        assert_eq!(
            converted(find).expect("valid"),
            bson!({
                "_id": id, "customer_id": 12, "first_name": "5", "is_active": false,
                "address.pin": 7, "address.city": "true",
                "created": bson::DateTime::from_millis(1_577_934_245_678),
            })
        );
    }

    #[test]
    fn operators_are_converted_with_the_type_of_their_column() {
        let id = ObjectId::parse_str("60ae24c8c37cd955cc144162").expect("an id");
        let find = bson!({
            "customer_id": { "$in": ["1", 2, "3.5"], "$gt": "5", "$exists": true },
            "owner": { "$in": ["60ae24c8c37cd955cc144162", null, ""], "$ne": "60ae24c8c37cd955cc144162" },
            "is_active": { "$in": ["yes", "false", 0], "$ne": "0" },
            "created": { "$gte": "2020-01-02T03:04:05.678Z", "$in": ["2020-01-02T03:04:05.678Z", "x"] },
            "first_name": { "$regex": "%jo%" },
            "$or": [{ "customer_id": "1" }, { "$and": [{ "customer_id": { "$lt": "9" } }] }],
        });
        let date = bson::DateTime::from_millis(1_577_934_245_678);
        assert_eq!(
            converted(find).expect("valid"),
            bson!({
                "customer_id": { "$in": [1, 2, 3.5], "$gt": 5, "$exists": true },
                "owner": { "$in": [id, null, ""], "$ne": id },
                "is_active": { "$in": [true, false, false], "$ne": false },
                "created": { "$gte": date, "$in": [date, "x"] },
                "first_name": { "$regex": am_value::js::value::js_regex("jo", "ig") },
                "$or": [{ "customer_id": 1 }, { "$and": [{ "customer_id": { "$lt": 9 } }] }],
            })
        );
    }

    #[test]
    fn lists_are_converted_item_by_item() {
        assert_eq!(
            converted(bson!({ "tags": ["a", 5], "scores": ["1", 2] })).expect("valid"),
            bson!({ "tags": ["a", "5"], "scores": [1, 2] })
        );
        // A text column can be compared with a list.
        assert_eq!(converted(bson!({ "first_name": ["a", "b"] })).expect("valid"), bson!({ "first_name": ["a", "b"] }));
        assert_eq!(messages(bson!({ "customer_id": [1, 2] })), ["Please provide valid value in customer_id."]);
        assert_eq!(
            converted(bson!({ "orders": { "$elemMatch": { "order_id": { "$gt": "5" }, "placed": "2020-01-02T03:04:05.678Z" } } }))
                .expect("valid"),
            bson!({ "orders": { "$elemMatch": { "order_id": { "$gt": 5 }, "placed": bson::DateTime::from_millis(1_577_934_245_678) } } })
        );
    }

    #[test]
    fn a_column_the_schema_does_not_have_is_refused() {
        assert_eq!(
            messages(bson!({ "nope": 1, "also": 2 })),
            ["'nope' property not found in 'customers' schema in find query."]
        );
        assert_eq!(
            messages(bson!({ "$or": [{ "nope": 1 }] })),
            ["'nope' property not found in 'customers' schema in find query."]
        );
        let errors = converted(bson!({ "address.zip": 1 })).expect_err("refused");
        assert_eq!(
            errors[0],
            doc! {
                "type": "schemaKeyNotFound", "field": "address.zip",
                "message": "'address.zip' property not found in 'customers' schema in find query.", "code": 400,
            }
        );
    }

    #[test]
    fn values_of_another_type_are_refused() {
        let errors = converted(bson!({ "customer_id": "abc" })).expect_err("refused");
        assert_eq!(errors[0].get_str("type").ok(), Some("invalidValue"));
        assert_eq!(errors[0].get_str("field").ok(), Some("customer_id"));
        assert_eq!(errors[0].get_i32("code").ok(), Some(400));
        assert_eq!(messages(bson!({ "_id": "abc" })).len(), 1);
        assert_eq!(messages(bson!({ "created": "abc" })).len(), 1);
        assert_eq!(messages(bson!({ "customer_id": { "$in": ["1", "x", "y"] } })).len(), 2);
        assert_eq!(messages(bson!({ "$or": { "customer_id": 1 } })).len(), 1);
        assert_eq!(messages(bson!({ "first_name": { "$regex": 5 } })), ["Please provide valid value for $like."]);
    }

    #[test]
    fn null_below_an_operator_stays_null() {
        // The rows whose column holds a value, or none : `null` is no value of the type of the column.
        let find = bson!({
            "customer_id": { "$ne": null }, "created": { "$ne": null }, "owner": { "$ne": null },
            "first_name": { "$ne": null }, "is_active": { "$ne": null }, "address.pin": { "$eq": null, "$gt": "5" },
            "updated": { "$eq": null },
        });
        let mut expected = find.clone();
        expected.as_document_mut().expect("an object").insert("address.pin", doc! { "$eq": null, "$gt": 5 });
        // A column the schema does not have is still refused.
        assert_eq!(messages(find.clone()), ["'updated' property not found in 'customers' schema in find query."]);
        let Bson::Document(mut find) = find else { panic!("an object") };
        find.remove("updated");
        expected.as_document_mut().expect("an object").remove("updated");
        assert_eq!(converted(Bson::Document(find)).expect("valid"), expected);
        // In a list `null` is one of the values asked for.
        assert_eq!(
            converted(bson!({
                "customer_id": { "$in": ["1", null, 2] }, "is_active": { "$in": ["yes", null] },
                "owner": { "$nin": [ID, null] }, "created": { "$in": [DAY, null] },
            }))
            .expect("valid"),
            bson!({
                "customer_id": { "$in": [1, null, 2] }, "is_active": { "$in": [true, null] },
                "owner": { "$nin": [id(), null] }, "created": { "$in": [day(), null] },
            })
        );
    }

    #[test]
    fn nor_is_converted_as_and_and_or_are() {
        assert_eq!(
            converted(bson!({
                "$nor": [{ "customer_id": "1" }, { "owner": ID }, { "address.pin": { "$lt": "7" }, "created": DAY }],
                "is_active": "yes",
            }))
            .expect("valid"),
            bson!({
                "$nor": [{ "customer_id": 1 }, { "owner": id() }, { "address.pin": { "$lt": 7 }, "created": day() }],
                "is_active": true,
            })
        );
        // Inside the other lists, and the other lists inside it.
        assert_eq!(
            converted(bson!({ "$and": [{ "$nor": [{ "$or": [{ "customer_id": "1" }, { "created": DAY }] }] }, { "$or": [{ "$nor": [{ "owner": ID }] }] }] }))
                .expect("valid"),
            bson!({ "$and": [{ "$nor": [{ "$or": [{ "customer_id": 1 }, { "created": day() }] }] }, { "$or": [{ "$nor": [{ "owner": id() }] }] }] })
        );
        assert_eq!(
            messages(bson!({ "$nor": [{ "nope": 1 }] })),
            ["'nope' property not found in 'customers' schema in find query."]
        );
        assert_eq!(
            messages(bson!({ "$nor": { "customer_id": 1 } })),
            ["$nor should be array as it is logical operator."]
        );
        assert_eq!(messages(bson!({ "$nor": [{ "customer_id": "abc" }] })).len(), 1);
    }

    #[test]
    fn what_not_negates_is_converted_with_the_type_of_the_column() {
        assert_eq!(
            converted(bson!({
                "customer_id": { "$not": { "$gt": "5", "$in": ["1", "2"] } },
                "owner": { "$not": { "$in": [ID] } },
                "is_active": { "$not": { "$eq": "false" } },
                "created": { "$not": { "$gte": DAY, "$in": [DAY] } },
                "first_name": { "$not": { "$regex": "^jo" } },
                "address.pin": { "$not": { "$not": { "$lte": "3" } }, "$ne": "4" },
            }))
            .expect("valid"),
            bson!({
                "customer_id": { "$not": { "$gt": 5, "$in": [1, 2] } },
                "owner": { "$not": { "$in": [id()] } },
                "is_active": { "$not": { "$eq": false } },
                "created": { "$not": { "$gte": day(), "$in": [day()] } },
                "first_name": { "$not": { "$regex": am_value::js::value::js_regex("^jo", "") } },
                "address.pin": { "$not": { "$not": { "$lte": 3 } }, "$ne": 4 },
            })
        );
        // A regular expression which must not match is none of the values of the column, and anything else is
        // for MongoDB to refuse.
        let regex = am_value::js::value::regex("^a", "i");
        let as_it_is =
            bson!({ "first_name": { "$not": regex }, "customer_id": { "$not": "5" }, "created": { "$not": 5 } });
        assert_eq!(converted(as_it_is.clone()).expect("valid"), as_it_is);
        assert_eq!(messages(bson!({ "customer_id": { "$not": { "$gt": "abc" } } })).len(), 1);
        assert_eq!(messages(bson!({ "owner": { "$not": { "$in": ["nope"] } } })).len(), 1);
    }

    #[test]
    fn what_says_something_about_the_column_is_no_value_of_it() {
        // Whether the column is there, the kind of its values and the size of its list.
        assert_eq!(
            converted(bson!({
                "customer_id": { "$exists": "true", "$type": ["int", "double"], "$gt": "5" },
                "created": { "$exists": true, "$type": "date", "$gte": DAY },
                "owner": { "$type": "objectId", "$exists": "false", "$ne": ID },
                "is_active": { "$type": "bool", "$exists": 1, "$ne": "no" },
                "first_name": { "$type": 2, "$exists": "no" },
                "tags": { "$size": "2", "$exists": "true" },
                "scores": { "$size": 3, "$gt": "5" },
                "orders": { "$size": "3", "$exists": true },
            }))
            .expect("valid"),
            bson!({
                "customer_id": { "$exists": true, "$type": ["int", "double"], "$gt": 5 },
                "created": { "$exists": true, "$type": "date", "$gte": day() },
                "owner": { "$type": "objectId", "$exists": false, "$ne": id() },
                "is_active": { "$type": "bool", "$exists": 1, "$ne": false },
                "first_name": { "$type": 2, "$exists": false },
                "tags": { "$size": 2, "$exists": true },
                "scores": { "$size": 3, "$gt": 5 },
                "orders": { "$size": 3, "$exists": true },
            })
        );
        // Remainders and bits are numbers, as their column is.
        assert_eq!(
            converted(bson!({ "customer_id": { "$mod": ["4", "0"], "$bitsAllSet": ["1", 5], "$bitsAnySet": "35" } }))
                .expect("valid"),
            bson!({ "customer_id": { "$mod": [4, 0], "$bitsAllSet": [1, 5], "$bitsAnySet": 35 } })
        );
        // A regular expression with its options.
        assert_eq!(
            converted(bson!({ "first_name": { "$regex": "^jo", "$options": "i" } })).expect("valid"),
            bson!({ "first_name": { "$options": "i", "$regex": am_value::js::value::js_regex("^jo", "") } })
        );
        // Places.
        let places = bson!({
            "location": { "$near": { "$geometry": { "type": "Point", "coordinates": [1, 2] }, "$maxDistance": 5 } },
            "location.coordinates": { "$geoWithin": { "$centerSphere": [[1, 2], 0.5] } },
            "created": { "$geoWithin": { "$box": [[0, 0], [1, 1]] } },
        });
        assert_eq!(converted(places.clone()).expect("valid"), places);
    }

    #[test]
    fn what_is_asked_of_the_row_as_a_whole_is_not_converted() {
        let whole = bson!({
            "$expr": { "$gt": ["$customer_id", { "$add": ["$address.pin", "1"] }] },
            "$text": { "$search": ID },
            "$where": "this.nope > 1",
            "$comment": "why",
            "$jsonSchema": { "required": ["nope"], "properties": { "customer_id": { "bsonType": "string" } } },
        });
        assert_eq!(converted(whole.clone()).expect("valid"), whole);
        let mut with_a_column = whole.clone();
        with_a_column.as_document_mut().expect("an object").insert("customer_id", "1");
        let mut expected = whole;
        expected.as_document_mut().expect("an object").insert("customer_id", 1);
        assert_eq!(converted(with_a_column).expect("valid"), expected);
    }

    #[test]
    fn what_an_expression_compares_a_column_with_gets_the_type_of_the_column() {
        let day = "2020-01-02T03:04:05.678Z";
        for (expression, typed) in [
            (bson!({ "$gt": ["$created", day] }), bson!({ "$gt": ["$created", super::tests::day()] })),
            (bson!({ "$lte": [day, "$created"] }), bson!({ "$lte": [super::tests::day(), "$created"] })),
            (bson!({ "$eq": ["$owner", ID] }), bson!({ "$eq": ["$owner", id()] })),
            (bson!({ "$ne": ["$orders.placed", day] }), bson!({ "$ne": ["$orders.placed", super::tests::day()] })),
            (bson!({ "$in": ["$owner", [ID, "x"]] }), bson!({ "$in": ["$owner", [id(), "x"]] })),
            (bson!({ "$in": [ID, "$owner_ids"] }), bson!({ "$in": [id(), "$owner_ids"] })),
            (bson!({ "$eq": ["$customer_id", "8"] }), bson!({ "$eq": ["$customer_id", 8] })),
            (bson!({ "$eq": ["$first_name", 8] }), bson!({ "$eq": ["$first_name", "8"] })),
            (
                bson!({ "$gt": ["$created", { "$literal": day }] }),
                bson!({ "$gt": ["$created", { "$literal": super::tests::day() }] }),
            ),
            // Wherever in the expression it stands.
            (
                bson!({ "$and": [{ "$not": [{ "$lt": ["$created", day] }] }, { "$cond": [{ "$eq": ["$owner", ID] }, true, false] }] }),
                bson!({ "$and": [{ "$not": [{ "$lt": ["$created", super::tests::day()] }] }, { "$cond": [{ "$eq": ["$owner", id()] }, true, false] }] }),
            ),
        ] {
            assert_eq!(converted(bson!({ "$expr": expression.clone() })), Ok(bson!({ "$expr": typed.clone() })));
            // And wherever the expression stands.
            assert_eq!(
                converted(bson!({ "$or": [{ "$nor": [{ "$expr": expression }] }, { "customer_id": "7" }] })),
                Ok(bson!({ "$or": [{ "$nor": [{ "$expr": typed }] }, { "customer_id": 7 }] }))
            );
        }
        // No value of the type, two columns, a text which is said to be one of no column, and what compares nothing.
        for same in [
            bson!({ "$gt": ["$created", "soon"] }),
            bson!({ "$gt": ["$created", "$orders.placed"] }),
            bson!({ "$gt": ["$nowhere", day] }),
            bson!({ "$gt": ["$$NOW", day] }),
            bson!({ "$gt": [{ "$toDate": "$first_name" }, day] }),
            bson!({ "$gte": ["$first_name", day] }),
            bson!({ "$literal": { "$gt": ["$created", day] } }),
        ] {
            assert_eq!(converted(bson!({ "$expr": same.clone() })), Ok(bson!({ "$expr": same })));
        }
    }

    #[test]
    fn the_operators_of_a_list_of_values_are_given_values_of_the_list() {
        assert_eq!(
            converted(bson!({
                "scores": { "$gt": "5", "$lt": 9 },
                "owner_ids": { "$in": [ID], "$all": [ID], "$ne": ID },
                "stamps": { "$gte": DAY, "$nin": [DAY] },
                "flags": { "$ne": "false" },
                "tags": { "$all": ["a", "b"], "$regex": "^a" },
            }))
            .expect("valid"),
            bson!({
                "scores": { "$gt": 5, "$lt": 9 },
                "owner_ids": { "$in": [id()], "$all": [id()], "$ne": id() },
                "stamps": { "$gte": day(), "$nin": [day()] },
                "flags": { "$ne": false },
                "tags": { "$all": ["a", "b"], "$regex": am_value::js::value::js_regex("^a", "") },
            })
        );
        // One value, and a list of them, as before.
        assert_eq!(
            converted(bson!({ "owner_ids": ID, "stamps": DAY, "scores": ["1", 2] })).expect("valid"),
            bson!({ "owner_ids": id(), "stamps": day(), "scores": [1, 2] })
        );
        // `$elemMatch` of a list of values holds operators of its items.
        assert_eq!(
            converted(bson!({
                "scores": { "$elemMatch": { "$gt": "80", "$lt": "90" } },
                "owner_ids": { "$elemMatch": { "$eq": ID } },
                "stamps": { "$elemMatch": { "$gte": DAY, "$not": { "$gt": DAY } } },
                "flags": { "$not": { "$elemMatch": { "$eq": "true" } } },
            }))
            .expect("valid"),
            bson!({
                "scores": { "$elemMatch": { "$gt": 80, "$lt": 90 } },
                "owner_ids": { "$elemMatch": { "$eq": id() } },
                "stamps": { "$elemMatch": { "$gte": day(), "$not": { "$gt": day() } } },
                "flags": { "$not": { "$elemMatch": { "$eq": true } } },
            })
        );
        assert_eq!(messages(bson!({ "scores": { "$gt": "abc" } })).len(), 1);
        assert_eq!(messages(bson!({ "owner_ids": { "$in": ["nope"] } })).len(), 1);
    }

    #[test]
    fn the_queries_of_the_items_of_a_list_of_objects_are_converted_wherever_they_stand() {
        assert_eq!(
            converted(bson!({ "orders": { "$not": { "$elemMatch": { "order_id": "1" } } } })).expect("valid"),
            bson!({ "orders": { "$not": { "$elemMatch": { "order_id": 1 } } } })
        );
        assert_eq!(
            converted(bson!({
                "orders": { "$all": [{ "$elemMatch": { "order_id": "1", "placed": DAY } }, { "$elemMatch": { "item.name": 5 } }] },
            }))
            .expect("valid"),
            bson!({
                "orders": { "$all": [{ "$elemMatch": { "order_id": 1, "placed": day() } }, { "$elemMatch": { "item.name": "5" } }] },
            })
        );
        // `$or` and `$nor` among the columns of the items.
        assert_eq!(
            converted(bson!({
                "orders": { "$elemMatch": { "$or": [{ "order_id": "1" }, { "$nor": [{ "placed": { "$lt": DAY } }] }], "item": { "name": 7 } } },
            }))
            .expect("valid"),
            bson!({
                "orders": { "$elemMatch": { "$or": [{ "order_id": 1 }, { "$nor": [{ "placed": { "$lt": day() } }] }], "item": { "name": "7" } } },
            })
        );
        assert_eq!(
            messages(bson!({ "orders": { "$all": [{ "$elemMatch": { "nope": 1 } }] } })),
            ["Property not found in schema for key 'nope'."]
        );
    }

    #[test]
    fn an_item_of_a_list_is_named_by_its_position() {
        assert_eq!(
            converted(bson!({
                "scores.0": { "$gt": "5" }, "orders.0.order_id": "7", "tags.1": 5, "orders.2.item.name": 1,
                "owner_ids.0": ID, "orders.10.placed": { "$lt": DAY }, "location.coordinates.1": "2.5",
            }))
            .expect("valid"),
            bson!({
                "scores.0": { "$gt": 5 }, "orders.0.order_id": 7, "tags.1": "5", "orders.2.item.name": "1",
                "owner_ids.0": id(), "orders.10.placed": { "$lt": day() }, "location.coordinates.1": 2.5,
            })
        );
        assert_eq!(
            converted(bson!({ "$or": [{ "scores.1": "3" }, { "orders.0.order_id": { "$in": ["1", "2"] } }] }))
                .expect("valid"),
            bson!({ "$or": [{ "scores.1": 3 }, { "orders.0.order_id": { "$in": [1, 2] } }] })
        );
        // A position is one of a list, and what follows it a column of its items.
        assert_eq!(
            messages(bson!({ "orders.0.nope": 1 })),
            ["'orders.0.nope' property not found in 'customers' schema in find query."]
        );
        assert_eq!(
            messages(bson!({ "customer_id.0": 1 })),
            ["'customer_id.0' property not found in 'customers' schema in find query."]
        );
        assert_eq!(messages(bson!({ "scores.0": "abc" })).len(), 1);
        assert_eq!(at_positions(&bson!({ "a": ["number"] }), "a.0"), Some(&bson!("number")));
        assert_eq!(at_positions(&bson!({ "a": [{ "b": "date" }] }), "a.12.b"), Some(&bson!("date")));
        assert_eq!(at_positions(&bson!({ "a": [{ "b": "date" }] }), "a.b"), None);
        assert_eq!(at_positions(&bson!({ "a1": { "b": "date" } }), "a1.b"), None);
        assert_eq!(at_positions(&bson!({ "a": { "0": "date" } }), "a.0"), None);
        assert_eq!(at_positions(&bson!({ "a": ["number"] }), "a.0.1"), None);
    }

    #[test]
    fn an_sql_database_takes_several_operators_of_a_column_and_regular_expressions() {
        let sql = |find: Bson| converted_for(Family::Sql, find).expect("valid");
        // One condition each : the builder writes them one after the other.
        assert_eq!(
            sql(
                bson!({ "customer_id": { "$gte": "1", "$lte": "9" }, "created": { "$gte": DAY, "$lt": DAY, "$ne": null } })
            ),
            bson!({ "customer_id": { "$gte": 1, "$lte": 9 }, "created": { "$gte": day(), "$lt": day(), "$ne": null } })
        );
        // A regular expression is one, unless it is the pattern of `LIKE` it always was there.
        assert_eq!(
            sql(bson!({ "first_name": { "$regex": "^jo", "$options": "i" }, "address.city": { "$regex": "son$" } })),
            bson!({ "first_name": { "$regex": "^jo", "$options": "i" }, "address.city": { "$regex": "son$" } })
        );
        assert_eq!(
            sql(
                bson!({ "first_name": { "$regex": "%jo%" }, "address.city": { "$regex": "jo%" }, "tags": { "$like": "%a" } })
            ),
            bson!({ "first_name": { "$like": "%jo%" }, "address.city": { "$like": "jo%" }, "tags": { "$like": "%a" } })
        );
        assert_eq!(sql(bson!({ "first_name": { "$like": "j_n" } })), bson!({ "first_name": { "$like": "j_n" } }));
        assert_eq!(
            sql(bson!({ "first_name": { "$not": { "$regex": "^jo" } }, "customer_id": { "$not": { "$gt": "5" } } })),
            bson!({ "first_name": { "$not": { "$regex": "^jo" } }, "customer_id": { "$not": { "$gt": 5 } } })
        );
        assert_eq!(
            sql(
                bson!({ "created": { "$exists": "false" }, "customer_id": { "$isNull": "true" }, "first_name": { "$isNull": "no" } })
            ),
            bson!({ "created": { "$exists": false }, "customer_id": { "$isNull": true }, "first_name": { "$isNull": false } })
        );
        assert_eq!(
            sql(
                bson!({ "$nor": [{ "customer_id": "1" }, { "created": { "$lt": DAY } }], "customer_id": { "$mod": ["2", "0"] } })
            ),
            bson!({ "$nor": [{ "customer_id": 1 }, { "created": { "$lt": day() } }], "customer_id": { "$mod": [2, 0] } })
        );
    }

    #[test]
    fn like_is_the_same_pattern_in_mongodb_as_in_an_sql_database() {
        let regex = am_value::js::value::regex;
        // The ends of the pattern as `LIKE` has them, `_` for one character, and without `%` the whole value.
        let find = bson!({
            "first_name": { "$like": "jo%" }, "address.city": { "$like": "%pur" }, "tags": { "$like": "%a_c%" },
            "orders.item.name": { "$like": "j_n" },
        });
        assert_eq!(
            converted(find.clone()).expect("valid"),
            bson!({
                "first_name": { "$regex": regex("^jo", "is") }, "address.city": { "$regex": regex("pur$", "is") },
                "tags": { "$regex": regex("a.c", "is") }, "orders.item.name": { "$regex": regex("^j.n$", "is") },
            })
        );
        // An SQL database is asked with the pattern itself : the same rows are found.
        assert_eq!(converted_for(Family::Sql, find.clone()).expect("valid"), find);
        // `$regex` with `%` at an end is that pattern too, in both.
        let find = bson!({ "first_name": { "$regex": "jo%" }, "address.city": { "$regex": "%pur" } });
        assert_eq!(
            converted(find.clone()).expect("valid"),
            bson!({ "first_name": { "$regex": regex("^jo", "is") }, "address.city": { "$regex": regex("pur$", "is") } })
        );
        assert_eq!(
            converted_for(Family::Sql, find).expect("valid"),
            bson!({ "first_name": { "$like": "jo%" }, "address.city": { "$like": "%pur" } })
        );
        // With `$options` beside it : one place for all of them in MongoDB, and the words as they are for the builder of SQL.
        let find = bson!({ "first_name": { "$regex": "%jo", "$options": "im" } });
        assert_eq!(converted(find.clone()).expect("valid"), bson!({ "first_name": { "$regex": regex("jo$", "ims") } }));
        assert_eq!(converted_for(Family::Sql, find.clone()).expect("valid"), find);
        // Both on one column : both are asked, in whatever order they come.
        for find in [
            bson!({ "first_name": { "$regex": "%jo", "$like": "j_%" } }),
            bson!({ "first_name": { "$like": "j_%", "$regex": "%jo" } }),
        ] {
            assert_eq!(converted_for(Family::Sql, find.clone()).expect("valid"), find);
            let Ok(Bson::Document(asked)) = converted(find) else { panic!("valid") };
            let operators = asked.get_document("first_name").expect("operators");
            let expression = operators.get("$regex").cloned().expect("one of them");
            let other = operators.get_array("$all").expect("the other")[0].clone();
            let mut patterns = [expression, other].map(|pattern| pattern.to_string());
            patterns.sort();
            let mut wanted = [regex("jo$", "is"), regex("^j.", "is")].map(|pattern| pattern.to_string());
            wanted.sort();
            assert_eq!(patterns, wanted);
        }
        // What a regular expression reads as more than itself is a character of the pattern.
        assert_eq!(
            converted(bson!({ "first_name": { "$like": "%a.b(c)%" } })).expect("valid"),
            bson!({ "first_name": { "$regex": regex("a\\.b\\(c\\)", "is") } })
        );
        // Below `$not`, in a list of queries, and in the query of the items of a list.
        assert_eq!(
            converted(bson!({
                "first_name": { "$not": { "$like": "jo%" } },
                "$or": [{ "address.city": { "$like": "%pur" } }],
                "orders": { "$elemMatch": { "item.name": { "$like": "pen%" } } },
            }))
            .expect("valid"),
            bson!({
                "first_name": { "$not": { "$regex": regex("^jo", "is") } },
                "$or": [{ "address.city": { "$regex": regex("pur$", "is") } }],
                "orders": { "$elemMatch": { "item.name": { "$regex": regex("^pen", "is") } } },
            })
        );
        assert_eq!(messages(bson!({ "first_name": { "$like": 5 } })), ["Please provide valid value for $like."]);
    }

    #[test]
    fn what_a_list_of_a_projection_is_matched_by_gets_the_types_of_its_columns() {
        let regex = am_value::js::value::regex;
        let schema = customers();
        let table = Table { schema: &schema, family: Family::Documents };
        let mut projection = doc! {
            "first_name": 1,
            "orders": { "$elemMatch": {
                "order_id": { "$gt": "5" }, "placed": { "$gte": DAY }, "item.name": { "$like": "pen%" },
                "$or": [{ "order_id": "7" }, { "placed": DAY }],
            } },
            "owner_ids": { "$elemMatch": { "$eq": ID } },
            "scores": { "$elemMatch": { "$gt": "80", "$lt": "90" } },
            "flags": { "$elemMatch": { "$eq": "no" } },
            "tags": { "$slice": 2 },
            "_id": 1,
        };
        selection(table, &mut projection).expect("valid");
        let converted = doc! {
            "first_name": 1,
            "orders": { "$elemMatch": {
                "order_id": { "$gt": 5 }, "placed": { "$gte": day() }, "item.name": { "$regex": regex("^pen", "is") },
                "$or": [{ "order_id": 7 }, { "placed": day() }],
            } },
            "owner_ids": { "$elemMatch": { "$eq": id() } },
            "scores": { "$elemMatch": { "$gt": 80, "$lt": 90 } },
            "flags": { "$elemMatch": { "$eq": false } },
            "tags": { "$slice": 2 },
            "_id": 1,
        };
        assert_eq!(projection, converted);
        // A projection is made of what a query selects more than once on its way : what was converted stays.
        selection(table, &mut projection).expect("valid");
        assert_eq!(projection, converted);

        // A column the items do not have, and a value which is not of the type of its column.
        let said = |mut projection: Document| match selection(table, &mut projection) {
            Err(Thrown::Errors(errors)) => errors[0].get_str("message").unwrap_or_default().to_owned(),
            other => panic!("errors for the client, not {other:?}"),
        };
        assert_eq!(
            said(doc! { "orders": { "$elemMatch": { "nope": 1 } } }),
            "Property not found in schema for key 'nope'."
        );
        assert_eq!(
            said(doc! { "first_name": 1, "orders": { "$elemMatch": { "order_id": "abc" } } }),
            "Invalid number in 'orders.$elemMatch.order_id' field."
        );
        assert_eq!(
            said(doc! { "owner_ids": { "$elemMatch": { "$in": ["nope"] } } }),
            "Invalid objectId in 'owner_ids' field."
        );
    }

    #[test]
    fn what_the_node_backend_makes_of_odd_values_is_kept() {
        assert_eq!(converted(bson!({ "first_name": {} })).expect("valid"), bson!({ "first_name": "" }));
        assert_eq!(converted(bson!({ "customer_id": true })).expect("valid"), bson!({ "customer_id": 1 }));
        assert_eq!(
            converted(bson!({ "customer_id": null, "created": "" })).expect("valid"),
            bson!({ "customer_id": null, "created": "" })
        );
        // A number for an id is the id of that time.
        let Bson::Document(found) = converted(bson!({ "_id": 16 })).expect("valid") else { panic!("an object") };
        assert_eq!(found.get_object_id("_id").expect("an id").to_hex(), "000000100000000000000000");
        // A virtual column is no column of the table.
        assert_eq!(converted(bson!({ "total": 5, "customer_id": 1 })).expect("valid"), bson!({ "customer_id": 1 }));
    }

    #[test]
    fn a_schema_without_columns_is_refused() {
        let schema = doc! { "collectionName": "x", "properties": {} };
        let table = Table { schema: &schema, family: Family::Documents };
        let Err(Thrown::Errors(errors)) = query(table, &mut bson!({ "a": 1 })) else { panic!("refused") };
        assert_eq!(errors[0].get_str("type").ok(), Some("max"));
        assert!(errors[0].get("code").is_none());
    }

    #[test]
    fn booleans_and_numbers_are_read_as_the_node_backend_reads_them() {
        for (value, expected) in [
            (bson!("false"), false),
            (bson!(" NO "), false),
            (bson!("0"), false),
            (bson!(""), false),
            (bson!("yes"), true),
            (bson!("falsey"), true),
            (bson!("  false "), true),
            (bson!(1), true),
            (bson!(0), false),
            (bson!(true), true),
        ] {
            assert_eq!(to_boolean(&value), expected, "{value:?}");
        }
        assert_eq!(to_number(&bson!(" 12 ")), 12.0);
        assert!(to_number(&bson!("  ")).is_nan());
        assert_eq!(to_number(&bson!(null)), 0.0);
        assert_eq!(to_number(&bson!([])), 0.0);
        assert_eq!(to_number(&bson!(["7"])), 7.0);
        assert!(to_number(&bson!({})).is_nan());
        assert_eq!(lodash_to_string(&Bson::Double(-0.0)), "-0");
        assert_eq!(lodash_to_string(&bson!(1.5)), "1.5");
    }
}
