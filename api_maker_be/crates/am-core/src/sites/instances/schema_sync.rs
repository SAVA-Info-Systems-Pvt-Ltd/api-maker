//! A table and the schema the account keeps of it, kept alike : what differs between them ([`differences`]), and the
//! code of the schema changed to follow the table ([`patched`]).
//!
//! The table says what it is the way the page of the schemas reads it : the fields of the catalog for a database
//! asked in SQL, the fields of the validator for a collection of MongoDB (its documents follow no fixed fields
//! otherwise). The schema says it with what its code exports (`properties`).
//!
//! The code of a schema is a person's : it holds validations, conversions and comments of their own. It is changed
//! where the table changed and nowhere else : a property added, removed or renamed, and inside a property only the
//! keys which say what the table says (`__type`, `isPrimaryKey`, `isAutoIncrementByDB`, `validations.required`,
//! `validations.maxLength`). The code is read with the parser of TypeScript, by the program `am_tools`
//! (`am_parse::schema`), and changed by the places of what it read : the server reads no code.

use bson::{Bson, Document, doc};

use am_value::js::value::{as_number, is_truthy, to_text};

pub(crate) use am_code::schema::{Column as Expected, Patched};
use am_code::schema::{Settle, reindented, value_code, written_key};

/// The type of a schema of a kind of value of the catalog (`getETypeFromBsonType`).
fn etype_of_kind(kind: Option<&Bson>) -> String {
    match kind.and_then(Bson::as_str) {
        Some("ObjectId") => "objectId",
        Some("Number") => "number",
        Some("Date") => "date",
        Some("Boolean") => "boolean",
        Some("Array") => "array",
        _ => "string",
    }
    .to_owned()
}

/// What the fields of the catalog of a table say (`getTableMeta`), a field per column.
pub(crate) fn expected_of_fields(fields: &[Document]) -> Vec<Expected> {
    fields
        .iter()
        .map(|field| {
            let validations = field.get_document("validations").ok();
            #[expect(clippy::cast_possible_truncation, reason = "a length")]
            let max_length = validations
                .and_then(|validations| validations.get("maxLength"))
                .and_then(as_number)
                .map(|length| length as i64);
            let mut refers = Vec::new();
            for key in ["instance", "database", "table", "column"] {
                if let Some(value) = field.get(key).filter(|value| is_truthy(value)) {
                    refers.push((key.to_owned(), to_text(value)));
                }
            }
            Expected {
                name: field.get("name").map(to_text).unwrap_or_default(),
                etype: match field.get_str("originalDBType") {
                    Ok(db_type) if crate::engine::catalog::is_json(db_type) => "json".to_owned(),
                    _ => etype_of_kind(field.get("type")),
                },
                required: validations.and_then(|validations| validations.get("required")).is_some_and(is_truthy),
                max_length,
                primary_key: field.get("isPrimaryKey").is_some_and(is_truthy),
                auto_increment: field.get("isAutoIncrementByDB").is_some_and(is_truthy),
                refers,
            }
        })
        .collect()
}

/// What the fields of the validator of a collection of MongoDB say (the design `am_ddl::existing` reads).
pub(crate) fn expected_of_design(design: &Document) -> Vec<Expected> {
    design
        .get_array("columns")
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .filter_map(Bson::as_document)
        .map(|column| Expected {
            name: column.get_str("name").unwrap_or_default().to_owned(),
            etype: am_ddl::sync::etype_of(am_ddl::Kind::MongoDb, column.get_str("type").unwrap_or_default()).to_owned(),
            required: column.get_bool("nullable").ok() == Some(false),
            max_length: column.get_i64("length").ok(),
            ..Expected::default()
        })
        .collect()
}

/// What differs between a table and its schema for one of its columns.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Difference {
    pub(crate) field: String,
    /// `missingInSchema`, `missingInTable`, `type`, `required`, `maxLength`, `primaryKey` or `autoIncrement`.
    pub(crate) what: &'static str,
    /// What the table says, what the schema says.
    pub(crate) table: Bson,
    pub(crate) schema: Bson,
}

impl Difference {
    pub(crate) fn message(&self) -> String {
        let (table, schema) = (shown(&self.table), shown(&self.schema));
        match self.what {
            "missingInSchema" => format!("'{}' is a column of the table, and no property of the schema.", self.field),
            "missingInTable" => format!("'{}' is a property of the schema, and no column of the table.", self.field),
            "type" => format!("'{}' is a {table} in the table, a {schema} in the schema.", self.field),
            "required" => format!(
                "'{}' is {} in the table, {} in the schema.",
                self.field,
                needed(&self.table),
                needed(&self.schema)
            ),
            "maxLength" => {
                format!("'{}' holds {table} characters at most in the table, {schema} in the schema.", self.field)
            }
            "primaryKey" => format!(
                "'{}' is {} the key of the table, and {} in the schema.",
                self.field,
                yes(&self.table),
                yes(&self.schema)
            ),
            _ => format!(
                "'{}' is {} numbered by the database, and {} in the schema.",
                self.field,
                yes(&self.table),
                yes(&self.schema)
            ),
        }
    }

    pub(crate) fn to_document(&self) -> Document {
        doc! { "field": &self.field, "what": self.what, "table": self.table.clone(), "schema": self.schema.clone(), "message": self.message() }
    }
}

fn shown(value: &Bson) -> String {
    match value {
        Bson::Null | Bson::Undefined => "nothing".to_owned(),
        other => to_text(other),
    }
}

fn needed(value: &Bson) -> &'static str {
    if is_truthy(value) { "required" } else { "optional" }
}

fn yes(value: &Bson) -> &'static str {
    if is_truthy(value) { "" } else { "not" }
}

/// Whether two types of a schema hold the same values in a table : a text holds a document of JSON, or an id; a
/// number of MySQL holds true or false.
fn alike(table: &str, schema: &str) -> bool {
    table == schema
        || (table == "string" && matches!(schema, "object" | "array" | "objectId" | "date" | "json"))
        || (table == "number" && schema == "boolean")
        || (table == "object" && schema == "array")
        || (table == "json" && matches!(schema, "object" | "array" | "string"))
        || (schema == "json" && matches!(table, "object" | "array"))
}

/// What differs between what a table says (`expected`) and the properties of its schema. `_id` of a collection is
/// in every document : a schema need not say it.
pub(crate) fn differences(expected: &[Expected], properties: &Document, mongo: bool) -> Vec<Difference> {
    let mut found = Vec::new();
    let some = |value: Option<i64>| value.map_or(Bson::Null, Bson::Int64);
    for column in expected {
        let Some(value) = properties.get(&column.name) else {
            found.push(Difference {
                field: column.name.clone(),
                what: "missingInSchema",
                table: Bson::from(&column.etype),
                schema: Bson::Null,
            });
            continue;
        };
        let said = am_ddl::sync::property(value);
        if said.is_virtual {
            continue;
        }
        let mut differ = |what: &'static str, table: Bson, schema: Bson| {
            found.push(Difference { field: column.name.clone(), what, table, schema });
        };
        if !alike(&column.etype, &said.etype) {
            differ("type", Bson::from(&column.etype), Bson::from(&said.etype));
        }
        if column.required != said.required && !(column.primary_key || column.auto_increment) {
            differ("required", Bson::Boolean(column.required), Bson::Boolean(said.required));
        }
        // A text of the table is this long at most : the schema says so too, or the database refuses what it lets in.
        if column.max_length.is_some() && said.max_length != column.max_length {
            differ("maxLength", some(column.max_length), some(said.max_length));
        }
        if !mongo && column.primary_key != said.primary_key {
            differ("primaryKey", Bson::Boolean(column.primary_key), Bson::Boolean(said.primary_key));
        }
        if !mongo && column.auto_increment != said.auto_increment {
            differ("autoIncrement", Bson::Boolean(column.auto_increment), Bson::Boolean(said.auto_increment));
        }
    }
    for (name, value) in properties {
        if expected.iter().any(|column| &column.name == name) || (mongo && name == "_id") {
            continue;
        }
        if am_ddl::sync::property(value).is_virtual {
            continue;
        }
        found.push(Difference {
            field: name.clone(),
            what: "missingInTable",
            table: Bson::Null,
            schema: Bson::from(am_ddl::sync::property(value).etype),
        });
    }
    found
}

// ── The code of a schema ──────────────────────────────────────────────────────────────────────────────────────────

/// The code of a schema changed to say what its table says : `differences` are the ones to settle, `columns` what
/// the table says, `renames` the columns the table renamed (`from`, `to`) : their properties keep what they say. The
/// program `am_tools` reads the code and changes it (`am_parse::schema::patched`) : the code changed, or why it could
/// not be, in words.
///
/// # Errors
///
/// The program could not answer : an error of the server.
pub(crate) async fn patched(
    code: &str,
    columns: &[Expected],
    differences: &[Difference],
    renames: &[(String, String)],
) -> Result<Result<Patched, String>, crate::error::Thrown> {
    let settles = differences
        .iter()
        .map(|difference| Settle { field: difference.field.clone(), what: difference.what.to_owned() })
        .collect();
    crate::tools::tools()
        .patch_schema(code, columns.to_vec(), settles, renames.to_vec())
        .await
        .map_err(|unavailable| crate::tools::unavailable("The schema could not be changed", &unavailable))
}

/// The code of a new schema of a table, with what the table says : for a table which has none yet.
pub(crate) fn fresh(name: Option<&str>, columns: &[Expected]) -> String {
    let mut code = String::from(
        "import { ISchemaType, EType, ISchemaProperty, IPropertyValidation } from 'types';\nimport * as T from 'types';\n",
    );
    if let Some(name) = name {
        code.push_str(&format!(
            "\nlet name: string = '{name}'; // Folder name of this schema in git. It has to be unique.\n"
        ));
    }
    let lines: Vec<String> = columns
        .iter()
        .map(|column| format!("    {}: {}", written_key(&column.name), reindented(&value_code(column), "    ")))
        .collect();
    code.push_str(&format!("\nlet schema: ISchemaType = {{\n{}\n}};\n", lines.join(",\n")));
    code.push_str(if name.is_some() {
        "\nmodule.exports = { name, schema };"
    } else {
        "\nmodule.exports = { schema };"
    });
    code
}

#[cfg(test)]
mod tests {
    use super::*;

    const CODE: &str = "import { ISchemaType, EType, ISchemaProperty, IPropertyValidation } from 'types';
import * as T from 'types';

let name: string = 'orders'; // Folder name of this schema in git. It has to be unique.

let schema: ISchemaType = {
    id: <ISchemaProperty>{
        __type: EType.number,
        isPrimaryKey: true,
        isAutoIncrementByDB: true
    },
    // Who bought it.
    email: <ISchemaProperty>{
        __type: EType.string,
        validations: <IPropertyValidation>{
            required: true,
            maxLength: 100,
            validatorFun: (value) => value.includes('@')
        },
        conversions: { toLowerCase: true }
    },
    note: EType.string,
    old: EType.number,
    total: EType.string
};

module.exports = { name, schema };";

    fn columns() -> Vec<Expected> {
        let column = |name: &str, etype: &str| Expected {
            name: name.to_owned(),
            etype: etype.to_owned(),
            ..Expected::default()
        };
        vec![
            Expected { primary_key: true, auto_increment: true, ..column("id", "number") },
            Expected { required: true, max_length: Some(255), ..column("email", "string") },
            column("note", "string"),
            Expected { required: true, ..column("total", "number") },
            Expected { max_length: Some(20), ..column("code", "string") },
        ]
    }

    fn properties() -> Document {
        doc! {
            "id": { "__type": "number", "isPrimaryKey": true, "isAutoIncrementByDB": true },
            "email": { "__type": "string", "validations": { "required": true, "maxLength": 100 } },
            "note": "string",
            "old": "number",
            "total": "string",
        }
    }

    #[test]
    fn what_differs_between_a_table_and_its_schema_is_found() {
        let found = differences(&columns(), &properties(), false);
        let said: Vec<(&str, &str)> =
            found.iter().map(|difference| (difference.field.as_str(), difference.what)).collect();
        assert_eq!(
            said,
            [
                ("email", "maxLength"),
                ("total", "type"),
                ("total", "required"),
                ("code", "missingInSchema"),
                ("old", "missingInTable")
            ]
        );
        assert!(found[0].message().contains("255"), "{}", found[0].message());
        assert!(differences(&columns()[..3], &doc! { "id": { "__type": "number", "isPrimaryKey": true, "isAutoIncrementByDB": true }, "email": { "__type": "string", "validations": { "required": true, "maxLength": 255 } }, "note": "string" }, false).is_empty());
        let virtual_field = doc! { "x": { "__type": "string", "isVirtualField": true } };
        assert!(differences(&[], &virtual_field, false).is_empty());
    }

    /// The differences go to the program `am_tools`, which changes the code : `am_parse::schema` holds the tests of
    /// how it changes it.
    #[tokio::test]
    async fn the_code_of_a_schema_follows_its_table_and_keeps_what_the_person_wrote() {
        let found = differences(&columns(), &properties(), false);
        let made = patched(CODE, &columns(), &found, &[]).await.expect("answered").expect("a patch");
        let code = &made.code;
        assert!(code.contains("maxLength: 255,\n            validatorFun: (value) => value.includes('@')"), "{code}");
        assert!(code.contains("conversions: { toLowerCase: true }"), "{code}");
        assert!(code.contains("// Who bought it."), "{code}");
        assert!(!code.contains("old:"), "{code}");
        assert!(code.contains("    total: <ISchemaProperty>{\n        __type: EType.number,\n        validations: <IPropertyValidation>{\n            required: true\n        }\n    },"), "{code}");
        assert!(code.contains("    code: <ISchemaProperty>{\n        __type: EType.string,\n        validations: <IPropertyValidation>{\n            maxLength: 20\n        }\n    }\n};"), "{code}");
        assert_eq!(made.changed.len(), 4, "{:?}", made.changed);
        // The code read again says what the table says.
        assert_eq!(am_parse::schema::keys(code).expect("a schema"), ["id", "email", "note", "total", "code"]);
    }

    #[tokio::test]
    async fn a_property_renamed_with_its_column_keeps_what_it_says() {
        let mut renamed_columns = columns();
        renamed_columns[1].name = "mail".to_owned();
        renamed_columns[1].max_length = Some(100);
        let properties = properties();
        let found = differences(&renamed_columns, &properties, false);
        let made = patched(CODE, &renamed_columns, &found, &[("email".to_owned(), "mail".to_owned())])
            .await
            .expect("answered")
            .expect("a patch");
        assert!(
            made.code.contains("    mail: <ISchemaProperty>{\n        __type: EType.string,\n        validations"),
            "{}",
            made.code
        );
        assert!(made.code.contains("validatorFun"), "{}", made.code);
        assert!(made.changed.iter().any(|line| line.contains("renamed")));
    }

    #[tokio::test]
    async fn a_property_of_one_type_becomes_an_object_when_it_says_more() {
        let code = "let schema = { a: EType.string, b: EType.number };\nmodule.exports = { schema };";
        let columns =
            vec![Expected { name: "a".to_owned(), etype: "string".to_owned(), required: true, ..Expected::default() }];
        let found = differences(&columns, &doc! { "a": "string", "b": "number" }, false);
        let made = patched(code, &columns, &found, &[]).await.expect("answered").expect("a patch");
        assert!(
            made.code.starts_with(
                "import { EType, ISchemaProperty, IPropertyValidation } from 'types';\nlet schema = { a: <ISchemaProperty>{"
            ),
            "{}",
            made.code
        );
        assert!(!made.code.contains(" b:"), "{}", made.code);
        assert!(am_parse::schema::keys(&made.code).is_ok(), "{}", made.code);
        assert!(patched("let other = 1;", &columns, &found, &[]).await.expect("answered").is_err());
    }

    #[test]
    fn a_new_schema_says_what_its_table_says() {
        let code = fresh(Some("orders"), &columns());
        assert!(code.contains("let schema: ISchemaType = {\n    id: <ISchemaProperty>{"), "{code}");
        assert_eq!(am_parse::schema::keys(&code).expect("a schema").len(), 5);
    }
}
