//! The tables of an account with their columns, from its schemas : what the code editors of the panel offer where
//! code names a table (the statements of a migration script). The editors are told them with the answer of
//! `POST /api/sites/types/:adminUserId/language-types`.

use std::collections::BTreeMap;

use bson::{Bson, Document, doc};

use am_value::js::value::{is_truthy, to_text};

/// How deep the objects inside a row are described.
pub(crate) const DEEPEST: usize = 8;

/// The tables of an account with their columns, from its schemas : instance → database → table → column, the names
/// in the order of their letters. A table which has several schemas is its last one.
#[must_use]
pub fn tables(schemas: &[Document]) -> Document {
    let mut sorted: BTreeMap<String, BTreeMap<String, BTreeMap<String, Document>>> = BTreeMap::new();
    for schema in schemas {
        let name = |key: &str| schema.get(key).filter(|name| is_truthy(name)).map(to_text);
        let (Some(instance), Some(database), Some(table)) =
            (name("instanceName"), name("databaseName"), name("collectionName"))
        else {
            continue;
        };
        sorted
            .entry(instance)
            .or_default()
            .entry(database)
            .or_default()
            .insert(table, columns(schema.get("properties"), 0));
    }
    let mut instances = Document::new();
    for (instance, databases) in sorted {
        let mut of_instance = Document::new();
        for (database, tables) in databases {
            let mut of_database = Document::new();
            for (table, columns) in tables {
                of_database.insert(table, columns);
            }
            of_instance.insert(database, of_database);
        }
        instances.insert(instance, of_instance);
    }
    instances
}

/// The columns of an object of a schema, in the order the schema names them.
fn columns(properties: Option<&Bson>, depth: usize) -> Document {
    let mut columns = Document::new();
    if let Some(Bson::Document(properties)) = properties {
        for (name, declared) in properties {
            if let Some(column) = column(declared, depth) {
                columns.insert(name, column);
            }
        }
    }
    columns
}

/// A column as a schema declares it : the name of its type, a list of one thing, the settings of the column with
/// its `__type`, or the columns of an object.
fn column(declared: &Bson, depth: usize) -> Option<Document> {
    match declared {
        Bson::String(kind) => Some(doc! { "type": kind.as_str() }),
        Bson::Array(items) => {
            let mut item =
                items.first().and_then(|first| column(first, depth)).unwrap_or_else(|| doc! { "type": "any" });
            item.insert("list", true);
            Some(item)
        }
        Bson::Document(settings) => match settings.get("__type").filter(|kind| is_truthy(kind)) {
            Some(kind) => {
                let mut column = doc! { "type": to_text(kind) };
                let required =
                    settings.get_document("validations").ok().and_then(|validations| validations.get("required"));
                if required.is_some_and(is_truthy) {
                    column.insert("required", true);
                }
                if settings.get("isPrimaryKey").is_some_and(is_truthy) {
                    column.insert("primary", true);
                }
                Some(column)
            }
            None if depth >= DEEPEST => Some(doc! { "type": "object" }),
            None => Some(doc! { "type": "object", "fields": columns(Some(declared), depth + 1) }),
        },
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at<'a>(document: &'a Document, path: &[&str]) -> &'a Document {
        path.iter().fold(document, |document, key| {
            document.get_document(key).unwrap_or_else(|_| panic!("no `{key}` in {path:?}"))
        })
    }

    fn schema(instance: &str, database: &str, table: &str, properties: Document) -> Document {
        doc! { "instanceName": instance, "databaseName": database, "collectionName": table, "properties": properties }
    }

    #[test]
    fn the_tables_of_an_account_are_told_with_their_columns() {
        let schemas = [
            schema(
                "mysql_8",
                "inventory",
                "orders",
                doc! { "id": { "__type": "number", "isPrimaryKey": true }, "amount": "number" },
            ),
            schema(
                "mongodb",
                "shop",
                "products",
                doc! {
                    "_id": "objectId",
                    "name": { "__type": "string", "validations": { "required": true } },
                    "tags": ["string"],
                    "price": { "__type": "number", "validations": { "required": false } },
                    "maker": { "name": "string", "address": { "city": "string", "pin": "number" } },
                    "variants": [{ "sku": { "__type": "string" }, "stock": "number" }],
                    "sizes": [{ "__type": "number" }],
                    "created": "date",
                    "matrix": [["number"]],
                    "nothing": Bson::Null,
                },
            ),
            schema("mongodb", "shop", "carts", doc! {}),
            // A schema which names no table is none.
            doc! { "instanceName": "mongodb", "databaseName": "", "collectionName": "x", "properties": {} },
            // A table met again is its last schema.
            schema("mysql_8", "inventory", "orders", doc! { "id": "number", "note": "string" }),
        ];
        assert_eq!(
            tables(&schemas),
            doc! {
                "mongodb": { "shop": {
                    "carts": {},
                    "products": {
                        "_id": { "type": "objectId" },
                        "name": { "type": "string", "required": true },
                        "tags": { "type": "string", "list": true },
                        "price": { "type": "number" },
                        "maker": { "type": "object", "fields": {
                            "name": { "type": "string" },
                            "address": { "type": "object", "fields": { "city": { "type": "string" }, "pin": { "type": "number" } } },
                        } },
                        "variants": { "type": "object", "fields": { "sku": { "type": "string" }, "stock": { "type": "number" } }, "list": true },
                        "sizes": { "type": "number", "list": true },
                        "created": { "type": "date" },
                        "matrix": { "type": "number", "list": true },
                    },
                } },
                "mysql_8": { "inventory": { "orders": { "id": { "type": "number" }, "note": { "type": "string" } } } },
            }
        );
        let primary = tables(&schemas[..1]);
        assert_eq!(at(&primary, &["mysql_8", "inventory", "orders", "id"]).get_bool("primary").ok(), Some(true));
    }

    #[test]
    fn an_object_inside_an_object_is_told_as_deep_as_objects_are_described() {
        let mut deep = doc! { "leaf": "string" };
        for _ in 0..12 {
            deep = doc! { "inner": deep };
        }
        let told = tables(&[schema("m", "d", "t", deep)]);
        let mut at_depth = at(&told, &["m", "d", "t"]);
        let mut depth = 0;
        while let Ok(inner) = at_depth.get_document("inner") {
            depth += 1;
            match inner.get_document("fields") {
                Ok(fields) => at_depth = fields,
                Err(_) => break,
            }
        }
        assert_eq!(depth, DEEPEST + 1);
    }

    #[test]
    fn no_schema_no_table() {
        assert_eq!(tables(&[]), Document::new());
        assert_eq!(tables(&[doc! { "instanceName": "m", "databaseName": "d" }]), Document::new());
    }
}
