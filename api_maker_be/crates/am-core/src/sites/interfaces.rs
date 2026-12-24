//! The file `db-interfaces` of the code editors and of the git repository (`GetInterfaceFromSchema`) : the
//! interfaces of the tables of an account in the namespaces instance → database, and `IAMDatabaseTables` of `types`
//! (instance → database → table → interface), which gives the calls of `g.sys.db` the rows of their table.
//!
//! Byte for byte the file of the Node.js backend (`tests/data/interfaces/vectors.json`, recorded from the Node.js
//! edition) : the names are made by the rules of `change-case` 4, the tables are in
//! the order JavaScript sorts their names, the fields in the order JavaScript lists the keys of an object.

use std::collections::HashMap;

use bson::{Bson, Document};

use am_value::js::value::{is_truthy, to_text};

use crate::error::Thrown;
use crate::sites::instances::js_error;

/// The indent of a line.
const SPACES: &str = "    ";

/// The words a namespace can not be named (`export namespace default {` breaks the whole file).
const RESERVED: [&str; 36] = [
    "break",
    "case",
    "catch",
    "class",
    "const",
    "continue",
    "debugger",
    "default",
    "delete",
    "do",
    "else",
    "enum",
    "export",
    "extends",
    "false",
    "finally",
    "for",
    "function",
    "if",
    "import",
    "in",
    "instanceof",
    "new",
    "null",
    "return",
    "super",
    "switch",
    "this",
    "throw",
    "true",
    "try",
    "typeof",
    "var",
    "void",
    "while",
    "with",
];

/// The names given in one database, and the counter of the names made unlike them (`IProcessCommonData`).
struct Names {
    taken: HashMap<String, bool>,
    counter: u64,
}

/// A table : its instance, database and table, and the properties of its schema.
struct Table<'a> {
    instance: String,
    database: String,
    table: String,
    properties: Option<&'a Bson>,
}

/// `getDBInterfacesFile`
///
/// # Errors
///
/// A field of a schema which is `null` : the Node.js backend reads a property of it.
pub fn db_interfaces_file(schemas: &[Document]) -> Result<String, Thrown> {
    let text = |schema: &Document, name: &str| schema.get(name).map(to_text).unwrap_or_default();
    let mut tables: Vec<Table<'_>> = schemas
        .iter()
        .filter(|schema| {
            ["instanceName", "databaseName", "collectionName"]
                .iter()
                .all(|name| schema.get(*name).is_some_and(is_truthy))
        })
        .map(|schema| Table {
            instance: text(schema, "instanceName"),
            database: text(schema, "databaseName"),
            table: text(schema, "collectionName"),
            properties: schema.get("properties"),
        })
        .collect();
    // `_.orderBy(…, [instance, database, table], 'asc')` : texts in the order of their units of UTF-16.
    let units = |text: &str| text.encode_utf16().collect::<Vec<u16>>();
    tables.sort_by(|left, right| {
        (units(&left.instance), units(&left.database), units(&left.table)).cmp(&(
            units(&right.instance),
            units(&right.database),
            units(&right.table),
        ))
    });

    // The names of a database are kept unlike each other, the ones of its tables first.
    let mut of_database: HashMap<String, Names> = HashMap::new();
    let key_of = |table: &Table<'_>| format!("{}.{}", namespace(&table.instance), namespace(&table.database));
    let mut interface_names = Vec::with_capacity(tables.len());
    for table in &tables {
        let names = of_database.entry(key_of(table)).or_insert_with(|| Names { taken: HashMap::new(), counter: 1 });
        interface_names.push(reserve(&table.table, names));
    }

    let mut parts = vec![format!("{}\n", object_id_types())];
    for (table, name) in tables.iter().zip(&interface_names) {
        let Some(names) = of_database.get_mut(&key_of(table)) else { continue };
        // The counter of `_1`, `_2`… is the one of each table, the names the ones of its database.
        names.counter = 1;
        let mut lines = vec![
            format!("export namespace {} {{", namespace(&table.instance)),
            format!("export namespace {} {{", namespace(&table.database)),
        ];
        process(table.properties, name, names, &mut lines)?;
        lines.push("} }".to_owned());
        parts.push(lines.join("\n"));
    }
    if !tables.is_empty() {
        parts.push(tables_map(&tables, &interface_names));
    }
    Ok(parts.join("\n"))
}

/// `processSchema` : the interface of an object and, after it, the ones of the objects in it.
fn process(properties: Option<&Bson>, name: &str, names: &mut Names, lines: &mut Vec<String>) -> Result<(), Thrown> {
    let mut nested: Vec<String> = Vec::new();
    lines.push(format!("export interface {name} {{"));
    let empty = Document::new();
    let properties = match properties {
        Some(Bson::Document(properties)) => properties,
        _ => &empty,
    };
    for (key, value) in js_order(properties) {
        let shown = property_key(key);
        match value {
            Bson::String(kind) => lines.push(format!("{SPACES}{shown}?: {};", type_of(kind))),
            Bson::Array(items) => match items.first() {
                Some(Bson::String(kind)) => lines.push(format!("{SPACES}{shown}?: {}[];", type_of(kind))),
                Some(Bson::Null) => {
                    return Err(js_error("TypeError", "Cannot read properties of null (reading '__type')"));
                }
                Some(Bson::Document(item)) => match item.get("__type").filter(|kind| is_truthy(kind)) {
                    Some(kind) => {
                        lines.push(format!("{SPACES}{shown}{}: {}[];", optional(item), type_of(&to_text(kind))));
                    }
                    None => {
                        let inner = reserve(key, names);
                        process(Some(&Bson::Document(item.clone())), &inner, names, &mut nested)?;
                        lines.push(format!("{SPACES}{shown}?: {inner}[];"));
                    }
                },
                Some(Bson::Array(_)) => {
                    // `typeof [] === 'object'` without `__type` : the list is read as an object of its indexes.
                    let inner = reserve(key, names);
                    let as_object = indexes_of(items.first());
                    process(Some(&Bson::Document(as_object)), &inner, names, &mut nested)?;
                    lines.push(format!("{SPACES}{shown}?: {inner}[];"));
                }
                _ => {}
            },
            Bson::Null => return Err(js_error("TypeError", "Cannot read properties of null (reading '__type')")),
            Bson::Document(object) => match object.get("__type").filter(|kind| is_truthy(kind)) {
                Some(kind) => lines.push(format!("{SPACES}{shown}{}: {};", optional(object), type_of(&to_text(kind)))),
                None => {
                    let inner = reserve(key, names);
                    process(Some(value), &inner, names, &mut nested)?;
                    lines.push(format!("{SPACES}{shown}?: {inner};"));
                }
            },
            _ => {}
        }
    }
    lines.push("}".to_owned());
    lines.push(format!("export type {name}_P = Partial<{name}>;"));
    lines.push(format!("export type {name}_S = {{ [Property in keyof {name}_P]: 1 | -1 }};"));
    lines.extend(nested);
    Ok(())
}

/// A list as the object of its indexes, the way `for … in` goes through it.
fn indexes_of(list: Option<&Bson>) -> Document {
    match list {
        Some(Bson::Array(items)) => {
            items.iter().enumerate().map(|(index, item)| (index.to_string(), item.clone())).collect()
        }
        _ => Document::new(),
    }
}

/// `?` unless the validations of the field say it is required.
fn optional(field: &Document) -> &'static str {
    let required = field
        .get_document("validations")
        .ok()
        .and_then(|validations| validations.get("required"))
        .is_some_and(is_truthy);
    if required { "" } else { "?" }
}

/// The keys of an object in the order `for … in` gives them : the indexes of an array first, by their value, then
/// the other keys in their order.
fn js_order(object: &Document) -> Vec<(&String, &Bson)> {
    let mut indexes: Vec<(u32, &String, &Bson)> = Vec::new();
    let mut others: Vec<(&String, &Bson)> = Vec::new();
    for (key, value) in object {
        match am_value::json::array_index(key) {
            Some(index) => indexes.push((index, key, value)),
            None => others.push((key, value)),
        }
    }
    indexes.sort_by_key(|(index, _, _)| *index);
    indexes.into_iter().map(|(_, key, value)| (key, value)).chain(others).collect()
}

/// `getInterfaceTypeFromEType`
fn type_of(kind: &str) -> &'static str {
    match kind {
        "boolean" => "boolean",
        "number" => "number",
        "date" => "Date",
        "objectId" => "ObjectId",
        // Free data : an object or a list, whatever is in it.
        "json" => "any",
        _ => "string",
    }
}

/// `reserveName` : `I` and the name in PascalCase, with `_1`, `_2`… when the database has it already.
fn reserve(name: &str, names: &mut Names) -> String {
    let base = interface_name(name);
    let mut name = base.clone();
    while names.taken.get(&name).copied().unwrap_or(false) {
        name = format!("{base}_{}", names.counter);
        names.counter += 1;
    }
    names.taken.insert(name.clone(), true);
    name
}

/// `getInterfaceName` : `I` and `camelCase` of `change-case` 4 with its first letter in capitals.
fn interface_name(name: &str) -> String {
    let camel = camel_case(name);
    let mut letters = camel.chars();
    let first = letters.next().map(|first| first.to_uppercase().collect::<String>()).unwrap_or_default();
    format!("I{first}{}", letters.as_str())
}

/// `camelCase` of `change-case` 4 (`no-case` with the transforms of `pascal-case` and `camel-case`) : the words of
/// the text (a capital after a small letter or a digit, the last of capitals before a small letter, and anything
/// which is no letter or digit of ASCII, part them), the first in small letters, the others with a capital (or `_`
/// before one which starts with a digit).
fn camel_case(input: &str) -> String {
    let letters: Vec<char> = input.chars().collect();
    // `/([a-z0-9])([A-Z])/g` → `$1\0$2`
    let mut first = Vec::with_capacity(letters.len() + 4);
    let mut at = 0;
    while at < letters.len() {
        if at + 1 < letters.len()
            && (letters[at].is_ascii_lowercase() || letters[at].is_ascii_digit())
            && letters[at + 1].is_ascii_uppercase()
        {
            first.extend([letters[at], '\0', letters[at + 1]]);
            at += 2;
        } else {
            first.push(letters[at]);
            at += 1;
        }
    }
    // `/([A-Z])([A-Z][a-z])/g` → `$1\0$2`
    let mut second = Vec::with_capacity(first.len() + 4);
    let mut at = 0;
    while at < first.len() {
        if at + 2 < first.len()
            && first[at].is_ascii_uppercase()
            && first[at + 1].is_ascii_uppercase()
            && first[at + 2].is_ascii_lowercase()
        {
            second.extend([first[at], '\0', first[at + 1], first[at + 2]]);
            at += 3;
        } else {
            second.push(first[at]);
            at += 1;
        }
    }
    // `/[^A-Z0-9]+/gi` → `\0`
    let mut parted = String::with_capacity(second.len());
    let mut in_run = false;
    for letter in second {
        if letter.is_ascii_alphanumeric() {
            parted.push(letter);
            in_run = false;
        } else if !in_run {
            parted.push('\0');
            in_run = true;
        }
    }
    let trimmed = parted.trim_matches('\0');
    let mut out = String::with_capacity(trimmed.len());
    for (index, word) in trimmed.split('\0').enumerate() {
        if index == 0 {
            out.push_str(&word.to_lowercase());
            continue;
        }
        let mut chars = word.chars();
        let Some(head) = chars.next() else { continue };
        let rest = chars.as_str().to_lowercase();
        if head.is_ascii_digit() {
            out.push('_');
            out.push(head);
        } else {
            out.extend(head.to_uppercase());
        }
        out.push_str(&rest);
    }
    out
}

/// `getNamespaceName` : every unit of UTF-16 which is no letter, digit or `_` of ASCII becomes `_`, and a name
/// TypeScript refuses for a namespace (a word of the language, a digit first) gets `_` in front.
fn namespace(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for letter in name.chars() {
        if letter.is_ascii_alphanumeric() || letter == '_' {
            out.push(letter);
        } else {
            for _ in 0..letter.len_utf16() {
                out.push('_');
            }
        }
    }
    if RESERVED.contains(&out.as_str()) || out.starts_with(|letter: char| letter.is_ascii_digit()) {
        format!("_{out}")
    } else {
        out
    }
}

/// `getPropertyKey` : the key as it is when it is a name of JavaScript (`ID_Start`, `$`, `_` first, then
/// `ID_Continue`, `$`, the joiners), else in quotes.
fn property_key(key: &str) -> String {
    let mut letters = key.chars();
    let is_name = letters
        .next()
        .is_some_and(|first| first == '$' || first == '_' || unicode_id_start::is_id_start(first))
        && letters.all(|letter| {
            letter == '$' || letter == '\u{200C}' || letter == '\u{200D}' || unicode_id_start::is_id_continue(letter)
        });
    if is_name { key.to_owned() } else { quoted(key) }
}

/// `getQuotedText` : in single quotes, with `\` and `'` escaped.
fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\\', "\\\\").replace('\'', "\\'"))
}

/// A map which keeps its keys in the order each was first met.
type Ordered<V> = indexmap::IndexMap<String, V, foldhash::fast::RandomState>;
/// The tables of a database by their names, with the names of their interfaces, in the order each was first met.
type TablesOfDatabase = Ordered<String>;
/// The databases of an instance, in the order each was first met.
type DatabasesOfInstance = Ordered<TablesOfDatabase>;

/// `getTablesMap` : `IAMDatabaseTables` of `types`, the tables by the names their calls write.
fn tables_map(tables: &[Table<'_>], interface_names: &[String]) -> String {
    // instance → database → table → interface, in the order each was first met; a table met again keeps its place
    // and takes the last interface.
    let mut instances: Ordered<DatabasesOfInstance> = Ordered::default();
    for (table, name) in tables.iter().zip(interface_names) {
        let path = format!("{}.{}.{name}", namespace(&table.instance), namespace(&table.database));
        instances
            .entry(table.instance.clone())
            .or_default()
            .entry(table.database.clone())
            .or_default()
            .insert(table.table.clone(), path);
    }
    let mut lines = vec!["declare module 'types' {".to_owned(), format!("{SPACES}interface IAMDatabaseTables {{")];
    for (instance, databases) in &instances {
        lines.push(format!("{}{}: {{", SPACES.repeat(2), quoted(instance)));
        for (database, collections) in databases {
            lines.push(format!("{}{}: {{", SPACES.repeat(3), quoted(database)));
            for (collection, path) in collections {
                lines.push(format!("{}{}: {path};", SPACES.repeat(4), quoted(collection)));
            }
            lines.push(format!("{}}};", SPACES.repeat(3)));
        }
        lines.push(format!("{}}};", SPACES.repeat(2)));
    }
    lines.push(format!("{SPACES}}}"));
    lines.push("}".to_owned());
    lines.join("\n")
}

/// `getObjectIdTypes`
fn object_id_types() -> &'static str {
    include_str!("../../assets/object_id_types.d.ts").trim()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The file of the Node.js backend for the schemas of every account of the development stack and for made up
    /// ones (`tests/data/interfaces/vectors.json`).
    #[test]
    fn the_file_is_the_one_of_the_node_backend() {
        let text =
            std::fs::read_to_string(format!("{}/tests/data/interfaces/vectors.json", env!("CARGO_MANIFEST_DIR")))
                .unwrap_or_default();
        let vectors: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
        let vectors = vectors.as_array().cloned().unwrap_or_default();
        assert!(vectors.len() > 5);
        for vector in vectors {
            let schemas: Vec<Document> = vector["schemas"]
                .as_array()
                .map(|schemas| {
                    schemas
                        .iter()
                        .filter_map(|schema| match am_value::json::parse(&schema.to_string()) {
                            Ok(Bson::Document(schema)) => Some(schema),
                            _ => None,
                        })
                        .collect()
                })
                .unwrap_or_default();
            match (db_interfaces_file(&schemas), vector["file"].as_str(), vector["error"].as_str()) {
                (Ok(made), Some(wanted), _) => {
                    if made != wanted {
                        let line =
                            made.lines().zip(wanted.lines()).position(|(left, right)| left != right).unwrap_or(0);
                        panic!(
                            "{} : line {} differs\n  wanted {:?}\n  made   {:?}",
                            vector["what"],
                            line + 1,
                            wanted.lines().nth(line),
                            made.lines().nth(line)
                        );
                    }
                }
                (Err(Thrown::Exception(exception)), _, Some(wanted)) => {
                    assert_eq!(format!("TypeError: {}", exception.message), wanted);
                }
                (made, _, _) => {
                    panic!("{} : wanted {:?}, made {:?}", vector["what"], vector["error"], made.map(|file| file.len()))
                }
            }
        }
    }

    #[test]
    fn names_are_made_as_change_case_makes_them() {
        for (name, wanted) in [
            ("user_details", "IUserDetails"),
            ("XMLHttpRequest", "IXmlHttpRequest"),
            ("getHTTPResponse", "IGetHttpResponse"),
            ("version 2.0", "IVersion_2_0"),
            ("!!!", "I"),
            ("a1B2c3", "IA1B2c3"),
            ("2fa", "I2fa"),
            ("__x__y", "IXY"),
        ] {
            assert_eq!(interface_name(name), wanted, "{name}");
        }
        assert_eq!(namespace("d.b"), "d_b");
        assert_eq!(namespace("default"), "_default");
        assert_eq!(namespace("2db"), "_2db");
        assert_eq!(namespace("名"), "_");
        assert_eq!(namespace("😀"), "__");
        assert_eq!(property_key("first name"), "'first name'");
        assert_eq!(property_key("café"), "café");
        assert_eq!(property_key("it's"), "'it\\'s'");
    }
}
