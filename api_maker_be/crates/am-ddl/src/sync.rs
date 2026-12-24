//! A table and the schema API Maker keeps of it : the column of a design a property of a schema asks for, when the
//! table follows its schema, and the type of a schema (`EType`) a type of a column is, when the schema follows its
//! table.
//!
//! A property of a schema is what its code exports : a type (`"string"`), an object with its type and what else is
//! said of it (`{ __type: "number", isPrimaryKey: true, validations: { required: true } }`), a list (`["string"]`) or
//! an object of properties. A property which is no column of the table (`isVirtualField`) asks for none.

use am_value::js::value::{as_number, is_truthy};
use bson::{Bson, Document, doc};

use crate::Kind;
use crate::types::{self, Group};

/// The type of a schema of API Maker (`EType`) a type of a column of this kind is : `string`, `number`, `boolean`,
/// `date`, `objectId`, `object` or `array` of a document of MongoDB, `json` for free data and a JSON column of SQL.
#[must_use]
pub fn etype_of(kind: Kind, type_name: &str) -> &'static str {
    let Some(data_type) = types::find(kind, type_name) else { return "string" };
    match data_type.group {
        Group::Integer | Group::Decimal | Group::Float => "number",
        Group::Boolean => "boolean",
        Group::DateTime if kind == Kind::MongoDb || data_type.name != "time" => "date",
        Group::Identifier if data_type.name == "objectId" => "objectId",
        Group::Document if kind == Kind::MongoDb && data_type.name == "array" => "array",
        Group::Document if data_type.name == types::MIXED => "json",
        Group::Document if kind == Kind::MongoDb => "object",
        Group::Document if data_type.name.to_ascii_lowercase().starts_with("json") => "json",
        _ => "string",
    }
}

/// What a property of a schema says of the column it is.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Property {
    /// Its type of the schema : `string`, `number` ..., `object` or `array` for a property of properties or a list.
    pub etype: String,
    /// A row has a value for it.
    pub required: bool,
    /// Its texts are this long at most.
    pub max_length: Option<i64>,
    /// It is the key of its table.
    pub primary_key: bool,
    /// The database numbers it.
    pub auto_increment: bool,
    /// It is no column of the table.
    pub is_virtual: bool,
}

/// The type a value of a schema names : `EType.number` and `number` are `number`.
fn etype_named(value: &str) -> String {
    value.strip_prefix("EType.").unwrap_or(value).to_owned()
}

/// What a property of a schema says, as its code exported it.
#[must_use]
pub fn property(value: &Bson) -> Property {
    match value {
        Bson::String(etype) => Property { etype: etype_named(etype), ..Property::default() },
        Bson::Array(_) => Property { etype: "array".to_owned(), ..Property::default() },
        Bson::Document(object) => {
            let Some(etype) = object.get("__type") else {
                return Property { etype: "object".to_owned(), ..Property::default() };
            };
            let etype = match etype {
                Bson::String(etype) => etype_named(etype),
                Bson::Array(_) => "array".to_owned(),
                _ => "object".to_owned(),
            };
            let validations = object.get_document("validations").ok();
            let flag = |key: &str| object.get(key).is_some_and(is_truthy);
            #[expect(clippy::cast_possible_truncation, reason = "a length")]
            let max_length = validations
                .and_then(|validations| validations.get("maxLength"))
                .and_then(as_number)
                .map(|length| length as i64);
            Property {
                etype,
                required: validations.and_then(|validations| validations.get("required")).is_some_and(is_truthy),
                max_length,
                primary_key: flag("isPrimaryKey"),
                auto_increment: flag("isAutoIncrementByDB"),
                is_virtual: flag("isVirtualField"),
            }
        }
        _ => Property { etype: "string".to_owned(), ..Property::default() },
    }
}

/// The longest text each kind keeps in its usual text type before a type of long texts.
fn longest_text(kind: Kind) -> i64 {
    match kind {
        Kind::MySql | Kind::MariaDb => 16_383,
        Kind::PostgreSql => 10_485_760,
        Kind::MongoDb => i64::MAX,
    }
}

/// The column of a design a property of a schema asks for, named `name`; `None` for a property which is no column.
#[must_use]
pub fn column_for(kind: Kind, name: &str, value: &Bson) -> Option<Document> {
    let said = property(value);
    if said.is_virtual {
        return None;
    }
    let keyed = said.primary_key || said.auto_increment;
    let mut column = doc! { "name": name, "nullable": !(said.required || said.primary_key) };
    let mut put = |type_name: &str, more: Document| {
        column.insert("type", type_name);
        column.extend(more);
    };
    match said.etype.as_str() {
        "string" | "file" | "files" => {
            let length = said.max_length.unwrap_or(255).max(1);
            let long = length > longest_text(kind);
            match kind {
                Kind::MongoDb => {
                    put("string", said.max_length.map(|length| doc! { "length": length }).unwrap_or_default());
                }
                Kind::MySql | Kind::MariaDb if long => put("LONGTEXT", Document::new()),
                Kind::MySql | Kind::MariaDb => put("VARCHAR", doc! { "length": length }),
                Kind::PostgreSql => put("character varying", doc! { "length": length }),
            }
        }
        "number" => match kind {
            Kind::MongoDb => put(if keyed { "long" } else { "number" }, Document::new()),
            Kind::MySql | Kind::MariaDb => put(if keyed { "BIGINT" } else { "DOUBLE" }, Document::new()),
            Kind::PostgreSql => put(if keyed { "bigint" } else { "double precision" }, Document::new()),
        },
        "boolean" => match kind {
            Kind::MongoDb => put("bool", Document::new()),
            Kind::MySql | Kind::MariaDb => put("BOOLEAN", Document::new()),
            Kind::PostgreSql => put("boolean", Document::new()),
        },
        "date" => match kind {
            Kind::MongoDb => put("date", Document::new()),
            Kind::MySql | Kind::MariaDb => put("DATETIME", doc! { "precision": 3 }),
            Kind::PostgreSql => put("timestamp with time zone", Document::new()),
        },
        "objectId" => match kind {
            Kind::MongoDb => put("objectId", Document::new()),
            Kind::MySql | Kind::MariaDb => put("CHAR", doc! { "length": 24 }),
            Kind::PostgreSql => put("character", doc! { "length": 24 }),
        },
        // A property of properties, or a list : a document of JSON.
        etype => match kind {
            Kind::MongoDb => put(
                match etype {
                    "array" => "array",
                    "json" => types::MIXED,
                    _ => "object",
                },
                Document::new(),
            ),
            Kind::MySql | Kind::MariaDb => put("JSON", Document::new()),
            Kind::PostgreSql => put("jsonb", Document::new()),
        },
    }
    if said.primary_key && kind.is_sql() {
        column.insert("primaryKey", true);
    }
    if said.auto_increment && kind.is_sql() {
        column.insert("autoIncrement", true);
    }
    Some(column)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design;

    #[test]
    fn a_property_says_its_type_and_what_else_is_known_of_it() {
        assert_eq!(property(&Bson::from("EType.number")).etype, "number");
        let said = property(&Bson::Document(doc! {
            "__type": "string", "validations": { "required": true, "maxLength": 80 }, "isPrimaryKey": true,
        }));
        assert_eq!(
            said,
            Property {
                etype: "string".to_owned(),
                required: true,
                max_length: Some(80),
                primary_key: true,
                ..Property::default()
            }
        );
        assert_eq!(property(&Bson::Array(vec![Bson::from("string")])).etype, "array");
        assert_eq!(property(&Bson::Document(doc! { "street": "string" })).etype, "object");
        assert!(property(&Bson::Document(doc! { "__type": "string", "isVirtualField": true })).is_virtual);
    }

    #[test]
    fn every_kind_makes_a_column_of_every_type_of_a_schema_which_holds_no_error() {
        let values = [
            Bson::from("string"),
            Bson::Document(doc! { "__type": "string", "validations": { "maxLength": 100_000 } }),
            Bson::Document(doc! { "__type": "number", "isPrimaryKey": true, "isAutoIncrementByDB": true }),
            Bson::from("number"),
            Bson::from("boolean"),
            Bson::Document(doc! { "__type": "date", "validations": { "required": true } }),
            Bson::from("objectId"),
            Bson::from("json"),
            Bson::Array(vec![Bson::from("string")]),
            Bson::Document(doc! { "street": "string" }),
        ];
        for kind in Kind::ALL {
            let columns: Vec<Bson> = values
                .iter()
                .enumerate()
                .filter_map(|(at, value)| column_for(kind, &format!("c{at}"), value))
                .map(Bson::Document)
                .collect();
            let made = crate::table(kind, &doc! { "name": "t", "columns": columns });
            let errors: Vec<_> = made.issues.iter().filter(|issue| issue.is_error()).collect();
            assert!(errors.is_empty(), "{kind:?} : {errors:?}");
            let (table, _) = design::read(
                kind,
                &doc! { "name": "t", "columns": [column_for(kind, "d", &values[5]).expect("a column")] },
            );
            assert!(table.columns[0].not_null(), "{kind:?}");
        }
        assert!(
            column_for(Kind::MySql, "v", &Bson::Document(doc! { "__type": "string", "isVirtualField": true }))
                .is_none()
        );
    }

    #[test]
    fn a_type_of_a_column_is_a_type_of_a_schema() {
        assert_eq!(etype_of(Kind::MongoDb, "objectId"), "objectId");
        assert_eq!(etype_of(Kind::MongoDb, "array"), "array");
        assert_eq!(etype_of(Kind::MongoDb, "long"), "number");
        assert_eq!(etype_of(Kind::PostgreSql, "timestamptz"), "date");
        assert_eq!(etype_of(Kind::MySql, "VARCHAR"), "string");
        for (kind, json) in
            [(Kind::PostgreSql, "jsonb"), (Kind::PostgreSql, "json"), (Kind::MySql, "JSON"), (Kind::MariaDb, "JSON")]
        {
            assert_eq!(etype_of(kind, json), "json", "{kind:?} {json}");
        }
    }

    #[test]
    fn free_data_is_json_of_each_database() {
        let script = |kind: Kind| {
            let columns = vec![
                column_for(kind, "id", &Bson::Document(doc! { "__type": "number", "isPrimaryKey": true })),
                column_for(kind, "meta", &Bson::from("json")),
            ];
            let made =
                crate::table(kind, &doc! { "name": "t", "columns": columns.into_iter().flatten().collect::<Vec<_>>() });
            assert!(!crate::has_errors(&made.issues), "{kind:?} {:?}", made.issues);
            made.script
        };
        for (kind, line) in
            [(Kind::PostgreSql, "meta jsonb"), (Kind::MySql, "`meta` JSON NULL"), (Kind::MariaDb, "`meta` JSON NULL")]
        {
            assert!(script(kind).contains(line), "{kind:?} : {}", script(kind));
        }
        let column = column_for(Kind::MongoDb, "meta", &Bson::from("json")).expect("a column");
        assert_eq!(column.get_str("type").ok(), Some("mixed"));
        assert_eq!(etype_of(Kind::MongoDb, "mixed"), "json");
        // The check of the field takes an object, a list and nothing, and is read back as the type it is.
        let made = script(Kind::MongoDb);
        assert!(made.contains(r#""bsonType": ["object", "array", "null"]"#), "{made}");
    }
}
