//! The code of a schema kept like its table : what the table says of a column ([`Column`]), how the code of a schema
//! writes it ([`value_code`]), and what a change of that code did ([`Patched`]).
//!
//! The code of a schema is changed by the places of what the parser of TypeScript read of it : the program `am_tools`
//! does that (`am_parse::schema::patched`). The server finds what differs between a table and its schema, and writes
//! the code of a new schema, without reading code.

use serde::{Deserialize, Serialize};

/// What a table says of one of its columns, as a schema says it.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Column {
    /// The name of the column.
    pub name: String,
    /// `string`, `number`, `boolean`, `date`, `objectId`, `object` or `array`.
    pub etype: String,
    /// It holds a value in every row.
    pub required: bool,
    /// The longest text it holds.
    pub max_length: Option<i64>,
    /// It is the key of the table.
    pub primary_key: bool,
    /// The database numbers it.
    pub auto_increment: bool,
    /// What the column refers to (`instance`, `database`, `table`, `column`), with the text of each.
    pub refers: Vec<(String, String)>,
}

/// A difference between a table and its schema the code is changed for : the property, and what differs
/// (`missingInSchema`, `missingInTable`, `type`, `required`, `maxLength`, `primaryKey` or `autoIncrement`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settle {
    /// The property.
    pub field: String,
    /// What differs.
    pub what: String,
}

/// What a change of the code of a schema did, for the person.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Patched {
    /// The code, changed.
    pub code: String,
    /// What was changed, a line each.
    pub changed: Vec<String>,
}

/// The value of a property for a column, as the code of a schema writes it (`EType.number`, or an object of what
/// else is said of it), on as many lines as it needs, from no indent.
#[must_use]
pub fn value_code(column: &Column) -> String {
    let mut lines: Vec<String> = vec![format!("__type: EType.{}", column.etype)];
    if column.primary_key {
        lines.push("isPrimaryKey: true".to_owned());
    }
    if column.auto_increment {
        lines.push("isAutoIncrementByDB: true".to_owned());
    }
    for (key, value) in &column.refers {
        lines.push(format!("{key}: {}", serde_json::to_string(value).unwrap_or_default()));
    }
    let mut validations = Vec::new();
    if column.required && !column.primary_key && !column.auto_increment {
        validations.push("required: true".to_owned());
    }
    if let Some(length) = column.max_length {
        validations.push(format!("maxLength: {length}"));
    }
    if !validations.is_empty() {
        lines.push(format!("validations: <IPropertyValidation>{{\n    {}\n}}", validations.join(",\n    ")));
    }
    if lines.len() == 1 {
        return format!("EType.{}", column.etype);
    }
    let inner: Vec<String> = lines.iter().map(|line| format!("    {}", line.replace('\n', "\n    "))).collect();
    format!("<ISchemaProperty>{{\n{}\n}}", inner.join(",\n"))
}

/// A key as the code writes it : as it is when it is a name of JavaScript, else between quotes.
#[must_use]
pub fn written_key(name: &str) -> String {
    let mut characters = name.chars();
    let plain = characters.next().is_some_and(|first| first.is_ascii_alphabetic() || first == '_' || first == '$')
        && characters.all(|character| character.is_ascii_alphanumeric() || character == '_' || character == '$');
    if plain { name.to_owned() } else { format!("'{}'", name.replace('\\', "\\\\").replace('\'', "\\'")) }
}

/// The lines of a text after the first, put at an indent.
#[must_use]
pub fn reindented(text: &str, indent: &str) -> String {
    text.replace('\n', &format!("\n{indent}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_column_is_written_as_a_schema_writes_it() {
        let plain = Column { name: "note".to_owned(), etype: "string".to_owned(), ..Column::default() };
        assert_eq!(value_code(&plain), "EType.string");
        let key = Column { primary_key: true, auto_increment: true, ..plain.clone() };
        assert_eq!(
            value_code(&key),
            "<ISchemaProperty>{\n    __type: EType.string,\n    isPrimaryKey: true,\n    isAutoIncrementByDB: true\n}"
        );
        let refers = Column {
            required: true,
            max_length: Some(20),
            refers: vec![("table".to_owned(), "users".to_owned())],
            ..plain
        };
        assert_eq!(
            value_code(&refers),
            "<ISchemaProperty>{\n    __type: EType.string,\n    table: \"users\",\n    validations: <IPropertyValidation>{\n        required: true,\n        maxLength: 20\n    }\n}"
        );
    }

    #[test]
    fn a_key_is_quoted_when_it_is_no_name() {
        assert_eq!(written_key("user_id"), "user_id");
        assert_eq!(written_key("first name"), "'first name'");
        assert_eq!(written_key("it's"), "'it\\'s'");
        assert_eq!(written_key("1a"), "'1a'");
    }
}
