//! The statements which make the table of a design on a database asked in SQL, written the way the tools of each
//! database write them : one column per line, the keys and checks as named constraints after the columns, the
//! indexes and the comments as statements of their own where the database has no place for them in `CREATE TABLE`.
//!
//! The design is one [`crate::design::check`] found no error in : what it would refuse is not written in some other
//! way here.

use crate::Kind;
use crate::design::{Check, Column, DefaultValue, ForeignKey, Index, Table};
use crate::names::{self, made, qualified, quote, text};
use crate::types::{self, DataType, Group, Params};

/// The statements which make the table, in the order they run : the table, its indexes, its comments.
#[must_use]
pub fn statements(kind: Kind, table: &Table) -> Vec<String> {
    let name = qualified(kind, table.schema.as_deref(), &table.name);
    let mut statements = vec![create_table(kind, table, &name)];
    if !kind.is_mysql() {
        for (number, index) in table.indexes.iter().enumerate() {
            statements.push(create_index(kind, table, &name, number, index));
        }
        statements.extend(comments(kind, table, &name));
    }
    statements
}

/// The statements as one script, each ended with `;`.
#[must_use]
pub fn script(statements: &[String]) -> String {
    let mut script = String::new();
    for (index, statement) in statements.iter().enumerate() {
        if index > 0 {
            script.push('\n');
        }
        script.push_str(statement);
        script.push_str(";\n");
    }
    script
}

fn create_table(kind: Kind, table: &Table, name: &str) -> String {
    let mut lines: Vec<String> = Vec::new();
    for column in &table.columns {
        lines.push(column_line(kind, column));
    }
    if let Some(line) = primary_key_line(kind, table) {
        lines.push(line);
    }
    for column in table.columns.iter().filter(|column| column.unique && !column.primary_key) {
        lines.push(unique_line(kind, table, column));
    }
    if kind.is_mysql() {
        for (number, index) in table.indexes.iter().enumerate() {
            lines.push(mysql_index(kind, table, number, index));
        }
    }
    for key in &table.foreign_keys {
        lines.push(foreign_key_line(kind, table, key));
    }
    for (number, check) in table.checks.iter().enumerate() {
        lines.push(check_line(kind, table, number, check));
    }

    let mut statement = String::from("CREATE ");
    if kind == Kind::PostgreSql && table.options.unlogged {
        statement.push_str("UNLOGGED ");
    }
    statement.push_str("TABLE ");
    if table.if_not_exists {
        statement.push_str("IF NOT EXISTS ");
    }
    statement.push_str(name);
    statement.push_str(" (\n    ");
    statement.push_str(&lines.join(",\n    "));
    statement.push_str("\n)");
    statement.push_str(&table_options(kind, table));
    statement
}

/// The name of the primary key of a table : its own, else `pk_<table>` (MySQL calls every one `PRIMARY`).
pub(crate) fn primary_key_name(kind: Kind, table: &Table) -> String {
    table.primary_key_name.clone().unwrap_or_else(|| made(kind, &["pk", &table.name]))
}

/// The primary key of a table as a line of `CREATE TABLE`, or after `ADD` : `None` when no column is a part of it.
pub(crate) fn primary_key_line(kind: Kind, table: &Table) -> Option<String> {
    let keyed: Vec<&Column> = table.columns.iter().filter(|column| column.primary_key).collect();
    if keyed.is_empty() {
        return None;
    }
    let columns = list(kind, keyed.iter().map(|column| column.name.as_str()));
    if kind.is_mysql() {
        return Some(format!("PRIMARY KEY ({columns})"));
    }
    Some(format!("CONSTRAINT {} PRIMARY KEY ({columns})", quote(kind, &primary_key_name(kind, table))))
}

/// The name the unique key of a column gets : `uq_<table>_<column>`.
pub(crate) fn unique_name(kind: Kind, table: &Table, column: &Column) -> String {
    made(kind, &["uq", &table.name, &column.name])
}

/// The unique key of a column as a line of `CREATE TABLE`, or after `ADD`.
pub(crate) fn unique_line(kind: Kind, table: &Table, column: &Column) -> String {
    format!("CONSTRAINT {} UNIQUE ({})", quote(kind, &unique_name(kind, table, column)), quote(kind, &column.name))
}

/// The name of a foreign key : its own, else `fk_<table>_<columns>`.
pub(crate) fn foreign_key_name(kind: Kind, table: &Table, key: &ForeignKey) -> String {
    key.name.clone().unwrap_or_else(|| {
        let mut parts = vec!["fk", table.name.as_str()];
        parts.extend(key.columns.iter().map(String::as_str));
        made(kind, &parts)
    })
}

/// A foreign key as a line of `CREATE TABLE`, or after `ADD`.
pub(crate) fn foreign_key_line(kind: Kind, table: &Table, key: &ForeignKey) -> String {
    let mut line = format!(
        "CONSTRAINT {} FOREIGN KEY ({}) REFERENCES {} ({})",
        quote(kind, &foreign_key_name(kind, table, key)),
        list(kind, key.columns.iter().map(String::as_str)),
        qualified(kind, key.ref_schema.as_deref(), &key.ref_table),
        list(kind, key.ref_columns.iter().map(String::as_str)),
    );
    for (when, action) in [("ON DELETE", &key.on_delete), ("ON UPDATE", &key.on_update)] {
        if let Some(action) = action.as_deref().filter(|action| *action != "NO ACTION") {
            line.push_str(&format!(" {when} {action}"));
        }
    }
    line
}

/// The name of a check : its own, else `ck_<table>_<number>`.
pub(crate) fn check_name(kind: Kind, table: &Table, number: usize, check: &Check) -> String {
    check.name.clone().unwrap_or_else(|| made(kind, &["ck", &table.name, &(number + 1).to_string()]))
}

/// A check as a line of `CREATE TABLE`, or after `ADD`.
pub(crate) fn check_line(kind: Kind, table: &Table, number: usize, check: &Check) -> String {
    format!("CONSTRAINT {} CHECK ({})", quote(kind, &check_name(kind, table, number, check)), check.expression)
}

/// The names of columns, quoted, between commas.
pub(crate) fn list<'a>(kind: Kind, names: impl Iterator<Item = &'a str>) -> String {
    names.map(|name| quote(kind, name)).collect::<Vec<String>>().join(", ")
}

/// What follows the columns of `CREATE TABLE` : the options of the table.
fn table_options(kind: Kind, table: &Table) -> String {
    let options = &table.options;
    let mut written = String::new();
    match kind {
        Kind::MySql | Kind::MariaDb => {
            if let Some(engine) = &options.engine {
                written.push_str(&format!(" ENGINE = {engine}"));
            }
            if let Some(charset) = &options.charset {
                written.push_str(&format!(" DEFAULT CHARSET = {charset}"));
            }
            if let Some(collation) = &options.collation {
                written.push_str(&format!(" COLLATE = {collation}"));
            }
            let start =
                table.columns.iter().find(|column| column.auto_increment).and_then(|column| column.identity_start);
            if let Some(start) = start.filter(|start| *start > 1) {
                written.push_str(&format!(" AUTO_INCREMENT = {start}"));
            }
            if let Some(comment) = &table.comment {
                written.push_str(&format!(" COMMENT = {}", text(kind, comment)));
            }
        }
        Kind::PostgreSql => {
            if let Some(tablespace) = &options.tablespace {
                written.push_str(&format!(" TABLESPACE {}", quote(kind, tablespace)));
            }
        }
        Kind::MongoDb => {}
    }
    written
}

/// The type of a column as the statement writes it.
pub(crate) fn type_of(kind: Kind, column: &Column, data_type: Option<&DataType>) -> String {
    let Some(data_type) = data_type else {
        // A type of no list is written as it was typed.
        let suffix = if column.array && kind == Kind::PostgreSql { "[]" } else { "" };
        return format!("{}{suffix}", column.type_name);
    };
    let number = |value: Option<i64>| value.map(|value| value.to_string());
    let args: Vec<Option<String>> = match data_type.params {
        Params::None => Vec::new(),
        Params::Length { .. } => vec![number(column.length)],
        Params::Precision { .. } => vec![number(column.precision)],
        // A scale is written with its precision, or in its own place.
        Params::Decimal { .. } if column.precision.is_none() && data_type.template.is_none() => Vec::new(),
        Params::Decimal { .. } => vec![number(column.precision), number(column.scale)],
        Params::Values { .. } => {
            vec![Some(column.values.iter().map(|value| text(kind, value)).collect::<Vec<String>>().join(", "))]
        }
    };
    let mut written = data_type.written(&args);
    if column.unsigned && data_type.unsigned {
        written.push_str(" UNSIGNED");
    }
    if column.array && kind == Kind::PostgreSql {
        written.push_str("[]");
    }
    written
}

/// A collation as a statement names it : PostgreSQL quotes it (`"C"`, `"en_US"`), unless it is quoted already.
pub(crate) fn collation(kind: Kind, name: &str) -> String {
    match kind {
        Kind::PostgreSql if name.starts_with('"') => name.to_owned(),
        Kind::PostgreSql => names::double_quoted(name),
        _ => name.to_owned(),
    }
}

/// The line of a column in `CREATE TABLE`.
pub(crate) fn column_line(kind: Kind, column: &Column) -> String {
    let data_type = types::find(kind, &column.type_name);
    let mut line = quote(kind, &column.name);
    let not_null = column.not_null();
    line.push(' ');
    line.push_str(&type_of(kind, column, data_type));
    if kind.is_mysql()
        && let Some(charset) = &column.charset
    {
        line.push_str(&format!(" CHARACTER SET {charset}"));
    }
    if let Some(name) = &column.collation {
        line.push_str(&format!(" COLLATE {}", collation(kind, name)));
    }
    let default = default_of(kind, column, data_type);
    match kind {
        Kind::MySql | Kind::MariaDb => {
            if let Some(computed) = &column.computed {
                let kept = if computed.stored { "STORED" } else { "VIRTUAL" };
                line.push_str(&format!(" GENERATED ALWAYS AS ({}) {kept}", computed.expression));
            }
            // MariaDB says nothing of NULL for a computed column : its values are what the expression gives.
            if !(kind == Kind::MariaDb && column.computed.is_some()) {
                line.push_str(if not_null { " NOT NULL" } else { " NULL" });
            }
            if let Some(default) = default {
                line.push_str(&format!(" DEFAULT {default}"));
            }
            if column.on_update_now {
                let digits = column.precision.filter(|digits| *digits > 0).map(|digits| format!("({digits})"));
                line.push_str(&format!(" ON UPDATE CURRENT_TIMESTAMP{}", digits.unwrap_or_default()));
            }
            if column.auto_increment {
                line.push_str(" AUTO_INCREMENT");
            }
            if let Some(comment) = &column.comment {
                line.push_str(&format!(" COMMENT {}", text(kind, comment)));
            }
        }
        Kind::PostgreSql => {
            if let Some(computed) = &column.computed {
                // VIRTUAL from PostgreSQL 18 on.
                let kept = if computed.stored { "STORED" } else { "VIRTUAL" };
                line.push_str(&format!(" GENERATED ALWAYS AS ({}) {kept}", computed.expression));
            } else if column.auto_increment && !data_type.is_some_and(|data_type| data_type.serial) {
                line.push_str(&identity(column));
            }
            if not_null {
                line.push_str(" NOT NULL");
            }
            if let Some(default) = default {
                line.push_str(&format!(" DEFAULT {default}"));
            }
        }
        Kind::MongoDb => {}
    }
    if let Some(check) = &column.check {
        line.push_str(&format!(" CHECK ({check})"));
    }
    line
}

/// The identity of a column of PostgreSQL.
pub(crate) fn identity(column: &Column) -> String {
    let when = if column.identity_always { "ALWAYS" } else { "BY DEFAULT" };
    let mut written = format!(" GENERATED {when} AS IDENTITY");
    let mut options = Vec::new();
    if let Some(start) = column.identity_start {
        options.push(format!("START WITH {start}"));
    }
    if let Some(step) = column.identity_increment {
        options.push(format!("INCREMENT BY {step}"));
    }
    if !options.is_empty() {
        written.push_str(&format!(" ({})", options.join(" ")));
    }
    written
}

/// The words of MySQL which are a default without parentheses : the time of a change.
fn is_mysql_time(expression: &str) -> bool {
    let word: String =
        expression.chars().take_while(|character| character.is_ascii_alphabetic() || *character == '_').collect();
    let rest = expression[word.len()..].trim();
    let digits = rest.is_empty()
        || (rest.starts_with('(')
            && rest.ends_with(')')
            && rest[1..rest.len() - 1].trim().chars().all(|character| character.is_ascii_digit()));
    ["CURRENT_TIMESTAMP", "NOW", "LOCALTIME", "LOCALTIMESTAMP"].iter().any(|known| known.eq_ignore_ascii_case(&word))
        && digits
}

/// The default of a column as the statement writes it.
pub(crate) fn default_of(kind: Kind, column: &Column, data_type: Option<&DataType>) -> Option<String> {
    let group = data_type.map(|data_type| data_type.group);
    match &column.default {
        DefaultValue::None => None,
        DefaultValue::Null => Some("NULL".to_owned()),
        DefaultValue::Expression(expression) => Some(match kind {
            // MySQL takes an expression between parentheses, but the time of a change.
            Kind::MySql
                if !(expression.starts_with('(') && expression.ends_with(')')) && !is_mysql_time(expression) =>
            {
                format!("({expression})")
            }
            _ => expression.clone(),
        }),
        DefaultValue::Value(value) => Some(match group {
            Some(group) if group.is_number() => value.trim().to_owned(),
            Some(Group::Boolean) => {
                let truth = ["true", "1"].iter().any(|known| known.eq_ignore_ascii_case(value.trim()));
                if truth { "TRUE" } else { "FALSE" }.to_owned()
            }
            _ => {
                let written = text(kind, value);
                // MySQL takes a text, a document or a shape as a default only between parentheses.
                let bare = data_type.is_some_and(|data_type| {
                    data_type.keyed != types::Keyed::Yes
                        && matches!(data_type.group, Group::Text | Group::Binary | Group::Document | Group::Spatial)
                });
                if kind == Kind::MySql && bare { format!("({written})") } else { written }
            }
        }),
    }
}

/// An index inside `CREATE TABLE` of MySQL and MariaDB.
pub(crate) fn mysql_index(kind: Kind, table: &Table, number: usize, index: &Index) -> String {
    let method = index.method.as_deref().map(str::to_uppercase);
    let word = match method.as_deref() {
        Some("FULLTEXT") => "FULLTEXT INDEX",
        Some("SPATIAL") => "SPATIAL INDEX",
        _ if index.unique => "UNIQUE INDEX",
        _ => "INDEX",
    };
    let using = match method.as_deref() {
        Some(method @ ("BTREE" | "HASH")) => format!(" USING {method}"),
        _ => String::new(),
    };
    format!("{word} {} ({}){using}", quote(kind, &index_name(kind, table, number, index)), index_columns(kind, index))
}

/// The name of an index : its own, else one made of the table and its columns.
pub(crate) fn index_name(kind: Kind, table: &Table, number: usize, index: &Index) -> String {
    index.name.clone().unwrap_or_else(|| {
        let mut parts = vec![if index.unique { "uq" } else { "ix" }, table.name.as_str()];
        parts.extend(index.columns.iter().map(|column| column.name.as_str()));
        if parts.len() == 2 {
            return made(kind, &["ix", &table.name, &(number + 1).to_string()]);
        }
        made(kind, &parts)
    })
}

/// The columns of an index, each with the length of the start of its values and its order.
pub(crate) fn index_columns(kind: Kind, index: &Index) -> String {
    index
        .columns
        .iter()
        .map(|column| {
            let mut written = quote(kind, &column.name);
            if let Some(length) = column.length.filter(|_| kind.is_mysql()) {
                written.push_str(&format!("({length})"));
            }
            if column.descending {
                written.push_str(" DESC");
            }
            written
        })
        .collect::<Vec<String>>()
        .join(", ")
}

/// The statement which makes an index of a database which does not make it in `CREATE TABLE`.
pub(crate) fn create_index(kind: Kind, table: &Table, name: &str, number: usize, index: &Index) -> String {
    let index_name = quote(kind, &index_name(kind, table, number, index));
    let method = index.method.as_deref();
    let mut statement = String::from("CREATE ");
    if index.unique {
        statement.push_str("UNIQUE ");
    }
    statement.push_str("INDEX ");
    if table.if_not_exists && kind == Kind::PostgreSql {
        statement.push_str("IF NOT EXISTS ");
    }
    statement.push_str(&format!("{index_name} ON {name}"));
    if kind == Kind::PostgreSql
        && let Some(method) = method.filter(|method| !method.eq_ignore_ascii_case("btree"))
    {
        statement.push_str(&format!(" USING {}", method.to_lowercase()));
    }
    statement.push_str(&format!(" ({})", index_columns(kind, index)));
    if let Some(filter) = &index.filter {
        statement.push_str(&format!(" WHERE {filter}"));
    }
    statement
}

/// The comments of a table and of its columns, where a database keeps them apart from `CREATE TABLE`.
fn comments(kind: Kind, table: &Table, name: &str) -> Vec<String> {
    let mut statements = Vec::new();
    let commented = table.comment.iter().map(|comment| (None, comment));
    let columns =
        table.columns.iter().filter_map(|column| column.comment.as_ref().map(|comment| (Some(&column.name), comment)));
    for (column, comment) in commented.chain(columns) {
        statements.push(match column {
            Some(column) => format!("COMMENT ON COLUMN {name}.{} IS {}", quote(kind, column), text(kind, comment)),
            None => format!("COMMENT ON TABLE {name} IS {}", text(kind, comment)),
        });
    }
    statements
}

#[cfg(test)]
mod tests {
    use bson::{Document, doc};

    use super::*;
    use crate::design;

    /// The script of a design, which has to hold no error.
    fn script_of(kind: Kind, design: &Document) -> String {
        let (table, mut issues) = design::read(kind, design);
        issues.extend(design::check(kind, &table));
        assert!(!crate::has_errors(&issues), "{issues:?}");
        script(&statements(kind, &table))
    }

    fn orders() -> Document {
        doc! {
            "name": "orders",
            "comment": "Orders of the shop",
            "columns": [
                { "name": "id", "type": "BIGINT", "unsigned": true, "primaryKey": true, "autoIncrement": true, "identity": { "start": 1000 } },
                { "name": "customer_id", "type": "INT", "nullable": false },
                { "name": "email", "type": "VARCHAR", "length": 255, "nullable": false, "unique": true, "collation": "utf8mb4_bin" },
                { "name": "state", "type": "ENUM", "values": ["new", "paid", "it's"], "default": { "kind": "value", "value": "new" } },
                { "name": "total", "type": "DECIMAL", "precision": 12, "scale": 2, "default": { "kind": "value", "value": " 0 " }, "check": "total >= 0" },
                { "name": "paid", "type": "BOOLEAN", "default": { "kind": "value", "value": "1" } },
                { "name": "note", "type": "TEXT", "default": { "kind": "value", "value": "a \\ b" }, "comment": "Free text" },
                { "name": "at", "type": "DATETIME", "precision": 3, "nullable": false, "default": { "kind": "expression", "value": "CURRENT_TIMESTAMP(3)" }, "onUpdateCurrentTimestamp": true },
                { "name": "day", "type": "DATE", "default": { "kind": "expression", "value": "CURRENT_DATE" } },
                { "name": "twice", "type": "DECIMAL", "precision": 13, "scale": 2, "computed": { "expression": "total * 2", "stored": true } },
            ],
            "indexes": [
                { "columns": [{ "name": "at", "order": "DESC" }] },
                { "name": "ft_note", "columns": [{ "name": "note" }], "method": "FULLTEXT" },
                { "columns": [{ "name": "customer_id" }, { "name": "note", "length": 20 }], "unique": true, "method": "btree" },
            ],
            "foreignKeys": [{ "columns": ["customer_id"], "refTable": "customers", "refColumns": ["id"], "onDelete": "CASCADE", "onUpdate": "NO ACTION" }],
            "checks": [{ "expression": "paid = 0 OR total > 0" }],
            "options": { "engine": "InnoDB", "charset": "utf8mb4", "collation": "utf8mb4_0900_ai_ci" },
            "ifNotExists": true,
        }
    }

    #[test]
    fn mysql_makes_the_table_its_indexes_and_its_comments_in_one_statement() {
        assert_eq!(
            script_of(Kind::MySql, &orders()),
            "CREATE TABLE IF NOT EXISTS `orders` (
    `id` BIGINT UNSIGNED NOT NULL AUTO_INCREMENT,
    `customer_id` INT NOT NULL,
    `email` VARCHAR(255) COLLATE utf8mb4_bin NOT NULL,
    `state` ENUM('new', 'paid', 'it''s') NULL DEFAULT 'new',
    `total` DECIMAL(12, 2) NULL DEFAULT 0 CHECK (total >= 0),
    `paid` BOOLEAN NULL DEFAULT TRUE,
    `note` TEXT NULL DEFAULT ('a \\\\ b') COMMENT 'Free text',
    `at` DATETIME(3) NOT NULL DEFAULT CURRENT_TIMESTAMP(3) ON UPDATE CURRENT_TIMESTAMP(3),
    `day` DATE NULL DEFAULT (CURRENT_DATE),
    `twice` DECIMAL(13, 2) GENERATED ALWAYS AS (total * 2) STORED NULL,
    PRIMARY KEY (`id`),
    CONSTRAINT `uq_orders_email` UNIQUE (`email`),
    INDEX `ix_orders_at` (`at` DESC),
    FULLTEXT INDEX `ft_note` (`note`),
    UNIQUE INDEX `uq_orders_customer_id_note` (`customer_id`, `note`(20)) USING BTREE,
    CONSTRAINT `fk_orders_customer_id` FOREIGN KEY (`customer_id`) REFERENCES `customers` (`id`) ON DELETE CASCADE,
    CONSTRAINT `ck_orders_1` CHECK (paid = 0 OR total > 0)
) ENGINE = InnoDB DEFAULT CHARSET = utf8mb4 COLLATE = utf8mb4_0900_ai_ci AUTO_INCREMENT = 1000 COMMENT = 'Orders of the shop';
"
        );
        // MariaDB takes any expression, and a text, as a default without parentheses, and no NULL for a computed
        // column.
        let mariadb = script_of(Kind::MariaDb, &orders());
        assert!(mariadb.contains("`twice` DECIMAL(13, 2) GENERATED ALWAYS AS (total * 2) STORED,"), "{mariadb}");
        assert!(mariadb.contains("`note` TEXT NULL DEFAULT 'a \\\\ b' COMMENT 'Free text',"), "{mariadb}");
        assert!(mariadb.contains("`day` DATE NULL DEFAULT CURRENT_DATE,"), "{mariadb}");
    }

    #[test]
    fn mysql_writes_the_time_of_a_change_without_parentheses_and_other_expressions_between_them() {
        for time in ["CURRENT_TIMESTAMP", "now()", "NOW(6)", "LOCALTIMESTAMP", "current_timestamp ( 3 )"] {
            assert!(is_mysql_time(time), "{time}");
        }
        for other in ["UUID()", "CURRENT_DATE", "NOW() + 1", "NOW(x)", "CURRENT_TIMESTAMPS"] {
            assert!(!is_mysql_time(other), "{other}");
        }
    }

    fn pg_orders() -> Document {
        doc! {
            "name": "Orders", "schema": "sales", "comment": "All orders", "primaryKeyName": "orders_pkey", "ifNotExists": true,
            "columns": [
                { "name": "id", "type": "bigint", "primaryKey": true, "autoIncrement": true, "identity": { "always": true, "start": 10, "increment": 2 } },
                { "name": "number", "type": "serial", "nullable": false },
                { "name": "tags", "type": "varchar", "length": 30, "array": true, "collation": "C" },
                { "name": "at", "type": "timestamptz", "precision": 3, "default": { "kind": "expression", "value": "now()" }, "comment": "When it was made" },
                { "name": "paid", "type": "boolean", "default": { "kind": "value", "value": "false" } },
                { "name": "doc", "type": "jsonb" },
                { "name": "total", "type": "numeric", "precision": 12, "scale": 2 },
                { "name": "total_x2", "type": "numeric", "computed": { "expression": "total * 2", "stored": true } },
                { "name": "zone", "type": "geometry(Point, 4326)" },
            ],
            "indexes": [
                { "columns": [{ "name": "doc" }], "method": "GIN" },
                { "name": "ix_paid_at", "columns": [{ "name": "at", "order": "DESC" }], "where": "paid" },
            ],
            "checks": [{ "name": "ck_total", "expression": "total >= 0" }],
            "options": { "unlogged": true, "tablespace": "fast" },
        }
    }

    #[test]
    fn postgresql_makes_its_indexes_and_comments_in_statements_of_their_own() {
        assert_eq!(
            script_of(Kind::PostgreSql, &pg_orders()),
            r#"CREATE UNLOGGED TABLE IF NOT EXISTS sales."Orders" (
    id bigint GENERATED ALWAYS AS IDENTITY (START WITH 10 INCREMENT BY 2) NOT NULL,
    number serial NOT NULL,
    tags character varying(30)[] COLLATE "C",
    at timestamp(3) with time zone DEFAULT now(),
    paid boolean DEFAULT FALSE,
    doc jsonb,
    total numeric(12, 2),
    total_x2 numeric GENERATED ALWAYS AS (total * 2) STORED,
    zone geometry(Point, 4326),
    CONSTRAINT orders_pkey PRIMARY KEY (id),
    CONSTRAINT ck_total CHECK (total >= 0)
) TABLESPACE fast;

CREATE INDEX IF NOT EXISTS "ix_Orders_doc" ON sales."Orders" USING gin (doc);

CREATE INDEX IF NOT EXISTS ix_paid_at ON sales."Orders" (at DESC) WHERE paid;

COMMENT ON TABLE sales."Orders" IS 'All orders';

COMMENT ON COLUMN sales."Orders".at IS 'When it was made';
"#
        );
    }

    /// PostgreSQL keeps a computed column (STORED), or computes it when it is read (VIRTUAL, from 18 on).
    #[test]
    fn postgresql_writes_a_computed_column_stored_or_virtual() {
        let line = |stored: bool| {
            let design = doc! {
                "name": "t",
                "columns": [{ "name": "a", "type": "integer" }, { "name": "b", "type": "integer", "computed": { "expression": "a * 2", "stored": stored } }],
            };
            let (table, _) = design::read(Kind::PostgreSql, &design);
            column_line(Kind::PostgreSql, &table.columns[1])
        };
        assert_eq!(line(true), "b integer GENERATED ALWAYS AS (a * 2) STORED");
        assert_eq!(line(false), "b integer GENERATED ALWAYS AS (a * 2) VIRTUAL");
    }

    #[test]
    fn the_script_of_a_design_splits_back_into_its_statements() {
        for (kind, design) in [(Kind::MySql, orders()), (Kind::MariaDb, orders()), (Kind::PostgreSql, pg_orders())] {
            let (table, _) = design::read(kind, &design);
            let made = statements(kind, &table);
            let read: Vec<String> =
                crate::script::split(kind, &script(&made)).into_iter().map(|statement| statement.text).collect();
            assert_eq!(read, made, "{kind:?}");
        }
    }

    #[test]
    fn a_made_name_of_an_index_without_columns_is_numbered() {
        let table = Table { name: "t".to_owned(), ..Table::default() };
        let index = Index::default();
        assert_eq!(index_name(Kind::MySql, &table, 2, &index), "ix_t_3");
    }

    #[test]
    fn every_script_ends_its_statements_the_way_its_client_does() {
        let statements = ["CREATE TABLE a (x int)".to_owned(), "CREATE INDEX i ON a (x)".to_owned()];
        assert_eq!(script(&statements), "CREATE TABLE a (x int);\n\nCREATE INDEX i ON a (x);\n");
        assert_eq!(script(&[]), "");
    }
}
