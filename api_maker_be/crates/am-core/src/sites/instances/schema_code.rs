//! What the pages of the schemas make of a table and of a schema : the code of a schema written from the fields of
//! a table (`SchemaFieldsObjectToStringNew`), the tree of the properties of a schema (`GetKendoTreeDataFromObject`),
//! the default name of a schema (`NameGeneratorUtils`), and the name of a table most like a field
//! (`string-similarity`).

use bson::{Bson, Document, doc};

use am_value::js::number::is_js_white_space;
use am_value::js::object::in_js_order;
use am_value::js::value::{is_truthy, strict_equals, to_text};

use super::js_error;
use crate::error::Thrown;

/// The kind of instance whose fields say how often a value is there (`MONGO_DB`) : the others say what the
/// columns are.
const MONGO_DB: &str = "MONGO_DB";

/// The code of a schema for the fields of a table (`SchemaFieldsObjectToStringNew.main`) : a TypeScript module which
/// exports the schema, and its name in git when it has one.
///
/// # Errors
///
/// What `string-similarity` throws, for a field of MongoDB which holds ids when the database has no tables.
pub(crate) fn code_of_fields(
    kind: &str,
    fields: &Document,
    tables: &[Bson],
    git_name: Option<&str>,
) -> Result<String, Thrown> {
    let git_name = git_name.filter(|name| !name.is_empty());
    let mut first = vec![
        "import { ISchemaType, EType, ISchemaProperty, IPropertyValidation } from 'types';".to_owned(),
        "import * as T from 'types';".to_owned(),
    ];
    if let Some(name) = git_name {
        first
            .push(format!("\nlet name: string = '{name}'; // Folder name of this schema in git. It has to be unique."));
    }
    first.push("\nlet schema: ISchemaType = ".to_owned());
    let last = [
        ";",
        if git_name.is_some() { "\nmodule.exports = { name, schema };" } else { "\nmodule.exports = { schema };" },
    ];

    let mut schema = Document::new();
    process(kind, &Bson::Document(fields.clone()), &mut schema, tables)?;
    let middle = am_value::json::to_string_pretty(&Bson::Document(schema), 4);
    Ok(format!("{}{}{}", first.join("\n"), as_code(&middle), last.join("\n")))
}

/// `value?.[key]` of JavaScript, for what the fields of a table hold.
fn get<'a>(value: &'a Bson, key: &str) -> Option<&'a Bson> {
    match value {
        Bson::Document(object) => object.get(key),
        Bson::Array(items) => key.parse::<usize>().ok().and_then(|index| items.get(index)),
        _ => None,
    }
}

/// `value?.[index]` of a list.
fn item(value: Option<&Bson>, index: usize) -> Option<&Bson> {
    match value {
        Some(Bson::Array(items)) => items.get(index),
        _ => None,
    }
}

/// The name of a property as JavaScript makes it of a value (`object[value]`).
fn key_of(value: Option<&Bson>) -> String {
    value.map_or_else(|| "undefined".to_owned(), to_text)
}

/// Whether the type of a field is `wanted`, or a list of types with `wanted` in it.
fn is_type(kind: Option<&Bson>, wanted: &str) -> bool {
    match kind {
        Some(Bson::String(kind)) => kind == wanted,
        Some(Bson::Array(kinds)) => kinds.iter().any(|kind| matches!(kind, Bson::String(kind) if kind == wanted)),
        _ => false,
    }
}

/// The type of the schema for a type of the fields (`getETypeFromBsonType`) : a text for what it does not know.
fn e_type(bson_type: Option<&Bson>) -> &'static str {
    match bson_type {
        Some(Bson::String(kind)) => match kind.as_str() {
            "ObjectId" => "objectId",
            "Number" => "number",
            "Date" => "date",
            "Boolean" => "boolean",
            _ => "string",
        },
        _ => "string",
    }
}

/// The fields of `object` written into `schema` (`processFieldsObj`).
fn process(kind: &str, object: &Bson, schema: &mut Document, tables: &[Bson]) -> Result<(), Thrown> {
    if let Some(Bson::Array(fields)) = get(object, "fields")
        && !fields.is_empty()
    {
        for field in fields {
            process(kind, field, schema, tables)?;
        }
        return Ok(());
    }
    let name = key_of(get(object, "name"));
    let field_type = get(object, "type");
    if get(object, "originalDBType").and_then(Bson::as_str).is_some_and(crate::engine::catalog::is_json) {
        schema.insert(name, "EType.json");
    } else if is_type(field_type, "Array") {
        // A field may be a list in some documents only ([Undefined, Array]) : it is still a list. A list of SQL
        // (int4[]) has no types : texts.
        let types = get(object, "types");
        let inner = match field_type {
            Some(Bson::Array(kinds)) => {
                let at =
                    kinds.iter().position(|kind| matches!(kind, Bson::String(kind) if kind == "Array")).unwrap_or(0);
                item(item(types, at).and_then(|of| get(of, "types")), 0)
            }
            _ => item(item(types, 0).and_then(|of| get(of, "types")), 0),
        };
        if let Some(inner) = inner.filter(|inner| is_truthy(inner))
            && get(inner, "fields").is_some_and(is_truthy)
        {
            let mut object_of_items = Document::new();
            process(kind, inner, &mut object_of_items, tables)?;
            schema.insert(name, vec![Bson::Document(object_of_items)]);
        } else {
            let of_items =
                inner.filter(|inner| is_truthy(inner)).map_or("string", |inner| e_type(get(inner, "bsonType")));
            schema.insert(name, vec![Bson::String(format!("EType.{of_items}"))]);
        }
    } else if is_type(field_type, "Document") {
        // A document nothing is known of has no types : free data.
        let inner = match field_type {
            Some(Bson::String(_)) => item(get(object, "types"), 0),
            _ => match get(object, "types") {
                Some(Bson::Array(types)) => types
                    .iter()
                    .rfind(|of| matches!(get(of, "bsonType"), Some(Bson::String(kind)) if kind == "Document")),
                _ => None,
            },
        };
        if let Some(inner) = inner.filter(|inner| is_truthy(inner))
            && get(inner, "fields").is_some_and(is_truthy)
        {
            let mut nested = Document::new();
            process(kind, inner, &mut nested, tables)?;
            schema.insert(name, nested);
        } else {
            schema.insert(name, "EType.json");
        }
    } else {
        let Some(field_type) = field_type
            .filter(|kind| is_truthy(kind))
            .or_else(|| get(object, "bsonType"))
            .filter(|kind| is_truthy(kind))
        else {
            return Ok(());
        };
        let value = proper_type(kind, object, field_type, tables)?;
        schema.insert(name, value);
    }
    Ok(())
}

/// The order types are preferred in when a field holds values of several (`typesPriority`).
fn priority(kind: &str) -> Option<u8> {
    Some(match kind {
        "Undefined" => 1,
        "Null" => 2,
        "Array" => 3,
        "Document" => 4,
        "String" => 5,
        "ObjectId" => 6,
        "Number" => 7,
        "Date" => 8,
        "Boolean" => 9,
        _ => return None,
    })
}

/// What the schema says of one field (`getProperType`) : its type alone, or an object with what else is known of it.
fn proper_type(kind: &str, object: &Bson, field_type: &Bson, tables: &[Bson]) -> Result<Bson, Thrown> {
    let Bson::String(field_type) = field_type else {
        let Bson::Array(kinds) = field_type else {
            return Err(js_error("TypeError", "type.forEach is not a function"));
        };
        // The type of the highest priority, the first of equal ones; none known is a text.
        let mut seen = Document::new();
        for kind in kinds {
            seen.insert(to_text(kind), Bson::Null);
        }
        let mut best: (u8, Option<String>) = (0, None);
        for name in in_js_order(seen).keys() {
            if let Some(value) = priority(name)
                && value > best.0
            {
                best = (value, Some(name.clone()));
            }
        }
        let best = best.1.map(Bson::String);
        let of_best = format!("EType.{}", e_type(best.as_ref()));
        // A field of MongoDB which holds ids in some documents only refers to a table all the same : the table whose
        // name is most like its name, as for a field every document has. (The Node.js backend gives such a field its
        // type only : `deep` then finds no table for it, `AM_00037`.)
        let name = get(object, "name");
        if kind == MONGO_DB
            && matches!(&best, Some(Bson::String(best)) if best == "ObjectId")
            && !name.is_some_and(|name| strict_equals(name, &Bson::String("_id".to_owned())))
            && let Ok(table) = best_match(name, tables)
        {
            return Ok(Bson::Document(doc! { "__type": of_best, "collection": table }));
        }
        return Ok(Bson::String(of_best));
    };
    let mut property = doc! { "__type": format!("EType.{}", e_type(Some(&Bson::String(field_type.clone())))) };
    if kind == MONGO_DB {
        let name = get(object, "name");
        if !name.is_some_and(|name| strict_equals(name, &Bson::String("_id".to_owned()))) {
            if get(object, "probability").is_some_and(|probability| strict_equals(probability, &Bson::Int32(1))) {
                property.insert("validations", doc! { "required": true });
            }
            if field_type == "ObjectId" {
                property.insert("collection", best_match(name, tables)?);
            }
        }
    } else {
        for flag in ["isPrimaryKey", "isAutoIncrementByDB"] {
            if get(object, flag).is_some_and(is_truthy) {
                property.insert(flag, true);
            }
        }
        for name in ["instance", "database", "table", "column"] {
            if let Some(value) = get(object, name).filter(|value| is_truthy(value)) {
                property.insert(name, value.clone());
            }
        }
    }
    for name in ["validations", "conversions"] {
        if let Some(value) = get(object, name).filter(|value| is_truthy(value)) {
            property.insert(name, value.clone());
        }
    }
    if property.len() == 1 {
        return Ok(property.remove("__type").unwrap_or(Bson::Null));
    }
    Ok(Bson::Document(property))
}

/// The table whose name is most like the name of a field (`stringSimilarity.findBestMatch(...).bestMatch.target`).
fn best_match(name: Option<&Bson>, tables: &[Bson]) -> Result<String, Thrown> {
    let bad = || {
        Thrown::Exception(Box::new(crate::error::Exception::new(
            "Bad arguments: First argument should be a string, second should be an array of strings",
        )))
    };
    let Some(Bson::String(name)) = name else { return Err(bad()) };
    if tables.is_empty() || tables.iter().any(|table| !matches!(table, Bson::String(_))) {
        return Err(bad());
    }
    let mut best: Option<(&str, f64)> = None;
    for table in tables {
        let Bson::String(table) = table else { continue };
        let rating = similarity(name, table);
        if best.is_none_or(|(_, highest)| rating > highest) {
            best = Some((table, rating));
        }
    }
    Ok(best.map(|(table, _)| table.to_owned()).unwrap_or_default())
}

/// How alike two texts are (`compareTwoStrings` : Dice's coefficient of their pairs of UTF-16 units, without
/// white space), from 0 to 1.
fn similarity(first: &str, second: &str) -> f64 {
    let units = |text: &str| -> Vec<u16> {
        text.chars().filter(|letter| !is_js_white_space(*letter)).collect::<String>().encode_utf16().collect()
    };
    let (first, second) = (units(first), units(second));
    if first == second {
        return 1.0;
    }
    if first.len() < 2 || second.len() < 2 {
        return 0.0;
    }
    let mut pairs: std::collections::HashMap<[u16; 2], u32> = std::collections::HashMap::new();
    for pair in first.windows(2) {
        *pairs.entry([pair[0], pair[1]]).or_default() += 1;
    }
    let mut shared = 0_u32;
    for pair in second.windows(2) {
        if let Some(count) = pairs.get_mut(&[pair[0], pair[1]])
            && *count > 0
        {
            *count -= 1;
            shared += 1;
        }
    }
    #[expect(clippy::cast_precision_loss, reason = "a JavaScript number is a double")]
    let total = (first.len() + second.len() - 2) as f64;
    (2.0 * f64::from(shared)) / total
}

/// The JSON of a schema as code (`processJSONString`) : names without quotes where they have no space, the types
/// without quotes, and the interfaces of the objects of a property and of its validations.
fn as_code(json: &str) -> String {
    let lines: Vec<&str> = json.split('\n').collect();
    let mut written = Vec::with_capacity(lines.len());
    for (index, line) in lines.iter().enumerate() {
        let mut line = (*line).to_owned();
        // `/"(.*)":/` : from the first quote to the last `":` of the line.
        if let Some(start) = line.find('"')
            && let Some(end) = line.rfind("\":").filter(|end| *end > start)
            && !line[start..end + 2].chars().any(is_js_white_space)
        {
            line = format!("{}{}:{}", &line[..start], &line[start + 1..end], &line[end + 2..]);
        }
        // `/"(EType)\.(.*)"/` : from `"EType.` to the last quote of the line.
        if let Some(start) = line.find("\"EType.")
            && let Some(end) = line.rfind('"').filter(|end| *end > start)
        {
            line = format!("{}{}{}", &line[..start], &line[start + 1..end], &line[end + 1..]);
        }
        if line.contains("validations") {
            line = interface_before_object(&line, "validations: ", "<IPropertyValidation>");
        }
        if lines.get(index + 1).is_some_and(|next| next.contains("__type")) {
            line = interface_before_object(&line, ": ", "<ISchemaProperty>");
        }
        written.push(line);
    }
    written.join("\n")
}

/// `/(.*<after>)({.*)/` replaced with `$1<interface>$2` : the interface goes before the `{` of the last `after` which
/// is followed by one.
fn interface_before_object(line: &str, after: &str, interface: &str) -> String {
    let mut search = line.len();
    while let Some(found) = line[..search].rfind(after) {
        let object = found + after.len();
        if line[object..].starts_with('{') {
            return format!("{}{interface}{}", &line[..object], &line[object..]);
        }
        if found == 0 {
            break;
        }
        search = found + after.len() - 1;
    }
    line.to_owned()
}

/// The default name of a schema of a table (`NameGeneratorUtils.generate(getInstanceParts(...))`) : short parts of
/// the names of the instance, the database and the table, made unique among `taken`.
#[must_use]
pub(crate) fn schema_name(instance: &str, database: &str, table: &str, taken: &[String]) -> String {
    const PART: usize = 6;
    const TABLE: usize = 22;
    let parts: Vec<String> = [(instance, PART), (database, PART), (table, TABLE)]
        .into_iter()
        .filter(|(part, _)| !part.is_empty())
        .map(|(part, most)| shortened(part, most))
        .collect();
    let base = parts.join("_");
    if base.is_empty() {
        return String::new();
    }
    if !taken.contains(&base) {
        return base;
    }
    let mut counter = 2;
    while taken.iter().any(|name| *name == format!("{base}_{counter}")) {
        counter += 1;
    }
    format!("{base}_{counter}")
}

/// A part of a name : its letters, digits, spaces, `_` and `-`, at most `most` of them (`shortenPart`).
fn shortened(part: &str, most: usize) -> String {
    let clean: String = am_value::js::value::trim(part)
        .chars()
        .filter(|letter| letter.is_ascii_alphanumeric() || matches!(letter, ' ' | '_' | '-'))
        .collect();
    clean.chars().take(most).collect()
}

/// Puts the name of a schema in its code when the code has none (`addSchemaNameInCode`) : the sample schema of an
/// empty table of MongoDB.
#[must_use]
pub(crate) fn with_schema_name(code: &str, name: &str) -> String {
    if code.is_empty() || name.is_empty() || !code.contains("module.exports = { schema }") {
        return code.to_owned();
    }
    let line = format!("let name: string = '{name}'; // Folder name of this schema in git. It has to be unique.\n\n");
    let mut named = code.to_owned();
    // `/(const|let) schema: ISchemaType = /` : the first of either.
    let first =
        ["const schema: ISchemaType = ", "let schema: ISchemaType = "].iter().filter_map(|text| named.find(text)).min();
    if let Some(at) = first {
        named.insert_str(at, &line);
    }
    named.replacen("module.exports = { schema }", "module.exports = { name, schema }", 1)
}

/// The tree of the properties of a schema the admin panel shows (`GetKendoTreeDataFromObject.main`).
///
/// # Errors
///
/// What the Node.js backend throws for a property of a type a schema does not have.
pub(crate) fn tree_of_properties(
    properties: &Bson,
    instance: &Bson,
    database: &Bson,
    table: &Bson,
) -> Result<Vec<Bson>, Thrown> {
    let mut names = Document::new();
    for (name, value) in [("instanceName", instance), ("databaseName", database), ("collectionName", table)] {
        if is_truthy(value) {
            names.insert(name, value.clone());
        }
    }
    let mut base: String = [instance, database, table]
        .into_iter()
        .filter(|value| is_truthy(value))
        .map(to_text)
        .collect::<Vec<_>>()
        .join(":");
    if !base.is_empty() {
        base.push(':');
    }
    let mut items = Vec::new();
    for key in am_value::js::object::keys(&ordered(properties)) {
        let value = get(properties, &key).cloned().unwrap_or(Bson::Undefined);
        tree_item(&names, &base, &key, &key, &value, &mut items)?;
    }
    Ok(items)
}

/// An object with its keys in the order JavaScript lists them.
fn ordered(value: &Bson) -> Bson {
    match value {
        Bson::Document(object) => Bson::Document(in_js_order(object.clone())),
        other => other.clone(),
    }
}

/// The joint of the path of the table and the path of a property (`gbpwj`).
fn joined(base: &str) -> String {
    if base.ends_with(':') || base.is_empty() { base.to_owned() } else { format!("{base}.") }
}

fn tree_item(
    names: &Document,
    base: &str,
    path: &str,
    key: &str,
    value: &Bson,
    items: &mut Vec<Bson>,
) -> Result<(), Thrown> {
    let id = format!("{}{path}", joined(base));
    match value {
        Bson::Array(list) => {
            let Some(first) = list.first() else { return Ok(()) };
            let key = format!("[{key}]");
            match first {
                Bson::Document(_) | Bson::Array(_) => {
                    let kind = get(first, "__type").filter(|kind| is_truthy(kind));
                    if let Some(kind) = kind {
                        items.push(Bson::Document(merged(
                            first,
                            node(names, &id, &key, path, Some(kind), Some(first), None),
                        )));
                    } else {
                        let mut children = Vec::new();
                        for child in am_value::js::object::keys(&ordered(first)) {
                            let value = get(first, &child).cloned().unwrap_or(Bson::Undefined);
                            tree_item(names, base, &format!("{path}.{child}"), &child, &value, &mut children)?;
                        }
                        items.push(Bson::Document(node(names, &id, &key, path, None, None, Some(children))));
                    }
                }
                Bson::Null => return Err(js_error("TypeError", "Cannot read properties of null (reading '__type')")),
                Bson::String(_) => items.push(Bson::Document(node(names, &id, &key, path, Some(first), None, None))),
                // A date, an id : objects of JavaScript without keys of their own.
                other if am_value::js::value::type_of(other) == "object" => {
                    items.push(Bson::Document(node(names, &id, &key, path, None, None, Some(Vec::new()))));
                }
                _ => {}
            }
        }
        Bson::Document(_) => {
            let kind = get(value, "__type").filter(|kind| is_truthy(kind));
            if let Some(kind) = kind {
                items.push(Bson::Document(merged(value, node(names, &id, key, path, Some(kind), Some(value), None))));
            } else {
                let mut children = Vec::new();
                for child in am_value::js::object::keys(&ordered(value)) {
                    let inner = get(value, &child).cloned().unwrap_or(Bson::Undefined);
                    tree_item(names, base, &format!("{path}.{child}"), &child, &inner, &mut children)?;
                }
                items.push(Bson::Document(node(names, &id, key, path, None, None, Some(children))));
            }
        }
        Bson::Null => return Err(js_error("TypeError", "Cannot read properties of null (reading '__type')")),
        Bson::String(_) => items.push(Bson::Document(node(names, &id, key, path, Some(value), None, None))),
        other if am_value::js::value::type_of(other) == "object" => {
            items.push(Bson::Document(node(names, &id, key, path, None, None, Some(Vec::new()))));
        }
        _ => return Err(Thrown::exception("Unsupported type received in schema property.")),
    }
    Ok(())
}

/// `Object.assign({}, { ...property }, node)` : the keys of the property, then those of the node, the node's
/// values winning.
fn merged(property: &Bson, node: Document) -> Document {
    let mut merged = match property {
        Bson::Document(object) => in_js_order(object.clone()),
        _ => Document::new(),
    };
    for (key, value) in node {
        merged.insert(key, value);
    }
    merged
}

/// An item of the tree (`getObj`).
fn node(
    names: &Document,
    id: &str,
    name: &str,
    path: &str,
    kind: Option<&Bson>,
    property: Option<&Bson>,
    items: Option<Vec<Bson>>,
) -> Document {
    let mut node = doc! { "_id": id, "name": name, "path": path, "allowRead": false, "allowWrite": false };
    if let Some(kind) = kind.filter(|kind| is_truthy(kind)) {
        node.insert("__type", kind.clone());
    }
    if let Some(property) = property.filter(|property| is_truthy(property)) {
        for name in [
            "isPrimaryKey",
            "isAutoIncrementByAM",
            "isAutoGenerateByAM",
            "isAutoIncrementByDB",
            "isVirtualField",
            "instance",
            "database",
            "collection",
            "table",
            "column",
            "validations",
        ] {
            node.insert(name, get(property, name).cloned().unwrap_or(Bson::Undefined));
        }
    }
    for (name, value) in names {
        node.insert(name.clone(), value.clone());
    }
    if let Some(items) = items {
        node.insert("items", items);
    }
    node
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_are_compared_as_string_similarity_compares_them() {
        assert!(
            (similarity("customer_id", "customers") - 0.777_777_777_777_777_8).abs() < 1e-15,
            "the value of the npm package"
        );
        assert!((similarity("a b", "ab") - 1.0).abs() < f64::EPSILON);
        assert!(similarity("a", "abc").abs() < f64::EPSILON);
        assert_eq!(
            best_match(
                Some(&Bson::String("store_id".into())),
                &[Bson::String("orders".into()), Bson::String("stores".into())]
            )
            .ok()
            .as_deref(),
            Some("stores")
        );
        assert!(best_match(Some(&Bson::String("x".into())), &[]).is_err());
    }

    #[test]
    fn a_name_is_made_of_short_parts_and_made_unique() {
        assert_eq!(schema_name("mongodb", "auth_testing", "default", &[]), "mongod_auth_t_default");
        assert_eq!(
            schema_name("mongodb", "inventory", "customers", &["mongod_invent_customers".to_owned()]),
            "mongod_invent_customers_2"
        );
        assert_eq!(schema_name("my sql!", "", "a.b-c", &[]), "my sql_ab-c");
        assert_eq!(schema_name("", "", "", &[]), "");
    }

    #[test]
    fn the_schema_of_a_table_is_written_as_typescript() {
        let fields = bson::doc! { "fields": [
            { "name": "_id", "type": "ObjectId", "bsonType": "ObjectId" },
            { "name": "title", "type": "String", "bsonType": "String" },
            { "name": "price", "type": "Number", "bsonType": "Number" },
            { "name": "tags", "type": "Array", "types": [{ "bsonType": "Array", "types": [{ "bsonType": "String" }] }] },
        ] };
        // The types by the enum, the name in git first.
        let code = code_of_fields("MONGO_DB", &fields, &[], Some("shop_products")).expect("code");
        assert!(code.starts_with("import { ISchemaType, EType, ISchemaProperty, IPropertyValidation } from 'types';\nimport * as T from 'types';\n\nlet name: string = 'shop_products';"), "{code}");
        assert!(
            code.contains("title: EType.string")
                && code.contains("price: EType.number")
                && code.contains("module.exports = { name, schema };"),
            "{code}"
        );
        // A schema without a name in git exports the schema alone.
        let unnamed = code_of_fields("MONGO_DB", &fields, &[], None).expect("code");
        assert!(!unnamed.contains("let name") && unnamed.ends_with("module.exports = { schema };"), "{unnamed}");
    }

    /// The categories of the sample shop : a category under another one names it in `parent_category`, the others
    /// have no such field. Ids which some documents have refer to a table as ids every document has : `deep` of the
    /// field then finds its table, and reads it by its primary key.
    #[test]
    fn a_field_of_ids_some_documents_have_refers_to_the_table_most_like_its_name() {
        let tables =
            ["categories", "customers", "orderItems", "orders", "products"].map(|name| Bson::String(name.into()));
        let fields = bson::doc! { "fields": [
            { "name": "_id", "type": "ObjectId", "probability": 1 },
            { "name": "name", "type": "String", "probability": 1 },
            { "name": "parent_category", "type": ["ObjectId", "Undefined"], "probability": 0.5 },
            { "name": "customer", "type": "ObjectId", "probability": 1 },
            { "name": "note", "type": ["String", "Undefined"], "probability": 0.25 },
            { "name": "mixed", "type": ["Number", "String"], "probability": 1 },
        ] };
        let code = code_of_fields("MONGO_DB", &fields, &tables, None).expect("code");
        assert!(
            code.contains(
                "    parent_category: <ISchemaProperty>{\n        __type: EType.objectId,\n        collection: \"categories\"\n    },"
            ),
            "{code}"
        );
        // As a field every document has, which is also required.
        assert!(code.contains("        collection: \"customers\"\n"), "{code}");
        // Other types which some documents have keep their type only, and the key of the table stays a type.
        assert!(code.contains("    note: EType.string,") && code.contains("    mixed: EType.number"), "{code}");
        assert!(code.contains("    _id: EType.objectId,"), "{code}");
        // A database without tables to choose from : the type only, as before.
        let alone = code_of_fields("MONGO_DB", &fields, &[], None);
        assert!(alone.is_err(), "a field every document has asks for the tables, as the Node.js backend does");
        let only_some = bson::doc! { "fields": [{ "name": "parent_category", "type": ["ObjectId", "Undefined"] }] };
        let code = code_of_fields("MONGO_DB", &only_some, &[], None).expect("code");
        assert!(code.contains("    parent_category: EType.objectId\n"), "{code}");
        // The fields of SQL say what they refer to themselves.
        let code = code_of_fields("MYSQL_DB", &only_some, &tables, None).expect("code");
        assert!(code.contains("    parent_category: EType.objectId\n"), "{code}");
    }

    #[test]
    fn the_interface_goes_before_the_object() {
        assert_eq!(interface_before_object("    validations: {", "validations: ", "<I>"), "    validations: <I>{");
        assert_eq!(interface_before_object("    a: {", ": ", "<P>"), "    a: <P>{");
        assert_eq!(interface_before_object("    a: 1", ": ", "<P>"), "    a: 1");
        assert_eq!(
            as_code("{\n    \"a b\": \"EType.string\",\n    \"c\": {\n        \"__type\": \"EType.number\"\n    }\n}"),
            "{\n    \"a b\": EType.string,\n    c: <ISchemaProperty>{\n        __type: EType.number\n    }\n}"
        );
    }
}
