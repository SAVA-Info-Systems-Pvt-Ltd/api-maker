//! The shop of the tour data on each kind of database : the names of its database and its tables, the type of each
//! column, the designs the Table Designer makes its tables of (`am_ddl`), the code of the schemas, and its rows as the
//! APIs of the tables take them.
//!
//! - MongoDB : the keys are ObjectIds the server makes, the details and the shipping are documents in the row, the
//!   tags a list. Unique indexes keep emails and codes apart. No validator : the schemas check the rows.
//! - SQL : the keys are numbered by the database, foreign keys tie the tables, JSON is the JSON type of the database.
//!   The tables of PostgreSQL are in the schema `public`.

use std::collections::HashMap;

use am_ddl::Kind;
use bson::{Bson, Document, doc};

use super::shop::{self, Column, Default, Holds, Nested, Table};

/// The database the tour makes when the person picks none.
pub(crate) const DEFAULT_DATABASE: &str = "tour_shop";

/// The name of a table of the shop as the APIs of the kind name it : with its schema where the database keeps tables in
/// schemas.
#[must_use]
pub(crate) fn table_name(kind: Kind, table: &str) -> String {
    match kind.default_schema() {
        Some(schema) => format!("{schema}.{table}"),
        None => table.to_owned(),
    }
}

/// The name of the column which holds the key of a row.
#[must_use]
pub(crate) fn key(kind: Kind) -> &'static str {
    if kind == Kind::MongoDb { "_id" } else { "id" }
}

/// The name of a column on the kind : the key is `_id` on MongoDB.
fn column_name(kind: Kind, column: &Column) -> &'static str {
    if column.holds == Holds::Key { key(kind) } else { column.name }
}

/// What is special about the tour data on a kind of database, in a few lines for the card of the panel.
#[must_use]
pub(crate) fn notes(kind: Kind) -> Vec<&'static str> {
    match kind {
        Kind::MongoDb => vec![
            "Keys are ObjectIds the server makes. Rows point at each other by them.",
            "details and shipping are documents inside the row. tags is a list.",
            "Unique indexes keep emails and product codes apart.",
        ],
        Kind::MySql => vec![
            "Keys are AUTO_INCREMENT columns. Foreign keys tie the tables.",
            "details and shipping are JSON columns.",
            "A check keeps the stars of a review between 1 and 5.",
        ],
        Kind::MariaDb => vec![
            "Keys are AUTO_INCREMENT columns. Foreign keys tie the tables.",
            "details and shipping are JSON columns : MariaDB keeps them as text it checks.",
            "A check keeps the stars of a review between 1 and 5.",
        ],
        Kind::PostgreSql => vec![
            "Keys are identity columns. Foreign keys tie the tables, in the schema public.",
            "details and shipping are jsonb columns.",
            "A check keeps the stars of a review between 1 and 5.",
        ],
    }
}

// ── The tables ───────────────────────────────────────────────────────────────────────────────────────────────────────

/// The type of a column of SQL : its name in the list of `am_ddl`, its length and its precision.
struct Typed {
    name: &'static str,
    length: Option<u16>,
    precision: Option<u8>,
}

const fn named(name: &'static str) -> Typed {
    Typed { name, length: None, precision: None }
}

/// The type a column holds on a kind of database asked in SQL : MySQL and MariaDB, or PostgreSQL.
fn sql_type(kind: Kind, holds: Holds) -> Typed {
    let mysql = kind.is_mysql();
    match holds {
        Holds::Key | Holds::Link(_) | Holds::Whole => named(if mysql { "INT" } else { "integer" }),
        Holds::Text(length) => {
            Typed { length: Some(length), ..named(if mysql { "VARCHAR" } else { "character varying" }) }
        }
        Holds::Flag => named(if mysql { "BOOLEAN" } else { "boolean" }),
        Holds::Moment if mysql => Typed { precision: Some(3), ..named("DATETIME") },
        Holds::Moment => named("timestamp with time zone"),
        Holds::Json(_) => named(if mysql { "JSON" } else { "jsonb" }),
    }
}

/// A column as a design of `am_ddl` describes it.
fn sql_column(kind: Kind, column: &Column) -> Document {
    let typed = sql_type(kind, column.holds);
    let mut design = doc! { "name": column.name, "type": typed.name };
    if let Some(length) = typed.length {
        design.insert("length", i32::from(length));
    }
    if let Some(precision) = typed.precision {
        design.insert("precision", i32::from(precision));
    }
    if column.holds == Holds::Key {
        design.insert("primaryKey", true);
        design.insert("autoIncrement", true);
    }
    design.insert("nullable", !(column.required || column.holds == Holds::Key));
    if column.unique {
        design.insert("unique", true);
    }
    design
}

/// The design of a table of the shop on a kind of database : what the Table Designer makes a table of.
#[must_use]
pub(crate) fn design(kind: Kind, table: &Table) -> Document {
    let index = |name: &str, unique: bool| {
        let prefix = if unique { "uq" } else { "ix" };
        doc! { "name": format!("{prefix}_{}_{name}", table.name), "columns": [{ "name": name }], "unique": unique }
    };
    if kind == Kind::MongoDb {
        let mut indexes: Vec<Document> =
            table.columns.iter().filter(|column| column.unique).map(|column| index(column.name, true)).collect();
        indexes.extend(table.indexed.iter().map(|name| index(name, false)));
        return doc! { "name": table.name, "columns": Vec::<Document>::new(), "indexes": indexes };
    }
    let columns: Vec<Document> = table.columns.iter().map(|column| sql_column(kind, column)).collect();
    let mut foreign_keys = Vec::new();
    for column in table.columns {
        let Holds::Link(target) = column.holds else { continue };
        let mut key = doc! {
            "name": format!("fk_{}_{}", table.name, column.name),
            "columns": [column.name],
            "refTable": target,
            "refColumns": [key(kind)],
        };
        if let Some(schema) = kind.default_schema() {
            key.insert("refSchema", schema);
        }
        // The lines of an order go with it : removing an order is one call.
        if table.name == shop::ORDER_ITEMS.name && target == shop::ORDERS.name {
            key.insert("onDelete", "CASCADE");
        }
        foreign_keys.push(key);
    }
    let mut checks = Vec::new();
    if let Some((column, low, high)) = table.range {
        let expression = format!("{column} BETWEEN {low} AND {high}");
        checks.push(doc! { "name": format!("ck_{}_{column}", table.name), "expression": expression });
    }
    let indexes: Vec<Document> = table.indexed.iter().map(|name| index(name, false)).collect();
    let mut design = doc! {
        "name": table.name,
        "comment": table.about,
        "columns": columns,
        "indexes": indexes,
        "foreignKeys": foreign_keys,
        "checks": checks,
    };
    if let Some(schema) = kind.default_schema() {
        design.insert("schema", schema);
    }
    if kind.is_mysql() {
        design.insert("options", doc! { "engine": "InnoDB", "charset": "utf8mb4" });
    }
    design
}

/// Whether a table read back from a server ([`am_ddl::existing`]) is one the tour made, and not one of the person which
/// has its name : it has the comment of the table of the shop. A collection of MongoDB has no comment, but an index
/// with a name the tour gives.
#[must_use]
pub(crate) fn is_made_by_the_tour(kind: Kind, table: &Table, found: &Document) -> bool {
    if kind != Kind::MongoDb {
        return found.get_str("comment").ok() == Some(table.about);
    }
    let names = |design: &Document| -> Vec<String> {
        let indexes = design.get_array("indexes").into_iter().flatten().filter_map(Bson::as_document);
        indexes.filter_map(|index| index.get_str("name").ok().map(str::to_owned)).collect()
    };
    let has = names(found);
    names(&design(kind, table)).iter().any(|name| has.contains(name))
}

/// The design of the database the tour makes.
#[must_use]
pub(crate) fn database_design(kind: Kind, name: &str) -> Document {
    let mut design = doc! { "name": name, "ifNotExists": false };
    if kind.is_mysql() {
        design.insert("charset", "utf8mb4");
    }
    design
}

// ── The schemas ──────────────────────────────────────────────────────────────────────────────────────────────────────

/// The first line of the code of every schema of the tour data : the facts find tour data by it.
pub(crate) const MARK: &str = "// Tour data of the product tour : remove it from the tour when you are done with it.";

/// The start of the line which says the tour made the database.
pub(crate) const MADE: &str = "// The tour made the database";

/// The type of a key, and of what points at one.
fn key_type(kind: Kind) -> &'static str {
    if kind == Kind::MongoDb { "EType.objectId" } else { "EType.number" }
}

/// The type of the schema of a column : what Get Schema says of its column.
fn etype(kind: Kind, holds: Holds) -> &'static str {
    match holds {
        Holds::Key | Holds::Link(_) => key_type(kind),
        Holds::Text(_) => "EType.string",
        Holds::Json(_) => "EType.json",
        Holds::Whole => "EType.number",
        Holds::Flag => "EType.boolean",
        Holds::Moment => "EType.date",
    }
}

/// A value of a default as the code of a schema writes it.
fn default_code(default: Default) -> String {
    match default {
        Default::Text(text) => format!("'{text}'"),
        Default::Whole(number) => number.to_string(),
        Default::Flag(flag) => flag.to_string(),
    }
}

/// The parts of an object of the code of a schema, between braces : `{ a: 1, b: 2 }`.
fn braced(parts: &[String]) -> String {
    format!("{{ {} }}", parts.join(", "))
}

/// The lines of a property of a column.
fn property(kind: Kind, database: &str, column: &Column) -> Vec<String> {
    let name = column_name(kind, column);
    let mut lines = Vec::new();
    if !column.about.is_empty() {
        lines.push(format!("    // {}", column.about));
    }
    if let (Kind::MongoDb, Holds::Json(fields)) = (kind, column.holds) {
        // A document in the row : each of its fields has a type.
        lines.push(format!("    {name}: {{"));
        for (field, nested) in fields {
            let typed = match nested {
                Nested::Text => "EType.string",
                Nested::Whole => "EType.number",
                Nested::Texts => "[EType.string]",
            };
            lines.push(format!("        {field}: {typed},"));
        }
        lines.push("    },".to_owned());
        return lines;
    }
    let mut parts = vec![format!("__type: {}", etype(kind, column.holds))];
    match column.holds {
        Holds::Key if kind == Kind::MongoDb => {
            parts.push("isPrimaryKey: true".to_owned());
            parts.push("isAutoGenerateByAM: { valueGeneratorType: 'ObjectID' }".to_owned());
        }
        Holds::Key => {
            parts.push("isPrimaryKey: true".to_owned());
            parts.push("isAutoIncrementByDB: true".to_owned());
        }
        _ => {}
    }
    let mut validations = Vec::new();
    if column.required {
        validations.push("required: true".to_owned());
    }
    if column.unique {
        validations.push("unique: true".to_owned());
    }
    if !column.validations.is_empty() {
        validations.push(column.validations.to_owned());
    }
    if !validations.is_empty() {
        parts.push(format!("validations: {}", braced(&validations)));
    }
    let mut conversions = Vec::new();
    if !column.conversions.is_empty() {
        conversions.push(column.conversions.to_owned());
    }
    if let Some(default) = column.defaults_to {
        conversions.push(format!("defaults: {{ defaultValue: {} }}", default_code(default)));
    }
    if !conversions.is_empty() {
        parts.push(format!("conversions: {}", braced(&conversions)));
    }
    if let Some(start) = column.counts_from {
        parts.push(format!("isAutoIncrementByAM: {{ start: {start}, step: 1 }}"));
    }
    if let Holds::Link(target) = column.holds {
        parts.push(format!("database: '{database}'"));
        parts.push(format!("collection: '{}'", table_name(kind, target)));
        parts.push(format!("column: '{}'", key(kind)));
    }
    lines.push(format!("    {name}: <ISchemaProperty>{},", braced(&parts)));
    lines
}

/// The code of the schema of a table of the shop : its first line marks it as tour data, its second says where it
/// sits. `made` : the tour made the database.
#[must_use]
pub(crate) fn schema_code(kind: Kind, table: &Table, database: &str, made: bool, name: &str) -> String {
    let mut lines = vec![
        "import { EType, ISchemaType, ISchemaProperty } from 'types';".to_owned(),
        String::new(),
        MARK.to_owned(),
        if made {
            format!("{MADE} {database} for it : removing the tour data removes the database too.")
        } else {
            format!("// It sits in your database {database}, which stays when the tour data is removed.")
        },
        format!("// {} : {}", table.name, table.about),
        String::new(),
        format!("let name: string = '{name}'; // Folder name of this schema in git. It has to be unique."),
        String::new(),
        "let schema: ISchemaType = {".to_owned(),
    ];
    for column in table.columns {
        lines.extend(property(kind, database, column));
    }
    for many in table.many {
        lines.push(format!("    // {} Virtual : read it with deep.", many.about));
        let parts = [
            format!("__type: {}", key_type(kind)),
            "isVirtualField: true".to_owned(),
            format!("database: '{database}'"),
            format!("collection: '{}'", table_name(kind, many.table)),
            format!("s_columnVirtualLinker: '{}'", key(kind)),
            format!("t_columnVirtualLinker: '{}'", many.column),
        ];
        lines.push(format!("    {}: <ISchemaProperty>{},", many.name, braced(&parts)));
    }
    lines.push("};".to_owned());
    lines.push(String::new());
    lines.push("module.exports = { name, schema };".to_owned());
    lines.join("\n")
}

// ── The rows ─────────────────────────────────────────────────────────────────────────────────────────────────────────

/// The keys of the rows saved so far : by table, and the number of the row in the shop.
pub(crate) type Keys = HashMap<(&'static str, usize), Bson>;

/// A row of the shop as the APIs of the table take it : the rows it points at by their keys. A key which is not known
/// yet leaves the column out.
#[must_use]
pub(crate) fn row_for(table: &Table, row: &Document, keys: &Keys) -> Document {
    let mut written = Document::new();
    for (name, value) in row {
        let Some(column) = table.columns.iter().find(|column| column.name == name) else { continue };
        let value = match (column.holds, value) {
            (Holds::Link(target), Bson::Int64(number)) => {
                let Some(key) = usize::try_from(*number).ok().and_then(|number| keys.get(&(target, number))) else {
                    continue;
                };
                key.clone()
            }
            (_, value) => value.clone(),
        };
        written.insert(name.clone(), value);
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::product_tour::tour_data::shop::TABLES;

    #[test]
    fn every_table_is_a_design_the_server_makes_on_every_kind() {
        for kind in Kind::ALL {
            for table in &TABLES {
                let made = am_ddl::table(kind, &design(kind, table));
                let errors: Vec<_> = made.issues.iter().filter(|issue| issue.is_error()).collect();
                assert!(errors.is_empty(), "{kind:?} {} : {errors:?}", table.name);
                assert!(!made.statements.is_empty(), "{kind:?} {}", table.name);
            }
        }
    }

    /// A table the tour made is told from one of the person with the same name, on every kind of database.
    #[test]
    fn a_table_is_not_of_the_tour_for_its_name_alone() {
        for kind in Kind::ALL {
            for table in &TABLES {
                let is_ours = |found: &Document| is_made_by_the_tour(kind, table, found);
                assert!(is_ours(&design(kind, table)), "{kind:?} {}", table.name);
                assert!(!is_ours(&doc! { "name": table.name }), "{kind:?} {}", table.name);
                let own = doc! { "name": table.name, "comment": "Mine", "indexes": [{ "name": "email_1" }] };
                assert!(!is_ours(&own), "{kind:?} {}", table.name);
            }
        }
    }

    #[test]
    fn the_statements_say_what_each_kind_needs() {
        let script = |kind: Kind, table: &Table| am_ddl::table(kind, &design(kind, table)).script;
        let pg = script(Kind::PostgreSql, &shop::ORDER_ITEMS);
        assert!(pg.contains("CREATE TABLE public.order_items"), "{pg}");
        assert!(pg.contains("GENERATED BY DEFAULT AS IDENTITY"), "{pg}");
        assert!(pg.contains("REFERENCES public.orders (id) ON DELETE CASCADE"), "{pg}");
        assert!(pg.contains("CREATE INDEX ix_order_items_product_id ON public.order_items (product_id)"), "{pg}");
        let products = script(Kind::PostgreSql, &shop::PRODUCTS);
        assert!(products.contains("details jsonb"), "{products}");
        assert!(products.contains("CONSTRAINT uq_products_sku UNIQUE (sku)"), "{products}");

        let mysql = script(Kind::MySql, &shop::CUSTOMERS);
        assert!(mysql.contains("`is_vip` BOOLEAN NULL"), "{mysql}");
        assert!(mysql.contains("AUTO_INCREMENT"), "{mysql}");
        assert!(mysql.contains("ENGINE = InnoDB DEFAULT CHARSET = utf8mb4"), "{mysql}");

        let mongo = script(Kind::MongoDb, &shop::CUSTOMERS);
        assert!(mongo.starts_with("db.createCollection(\"customers\")"), "{mongo}");
        assert!(mongo.contains("{ \"name\": \"uq_customers_email\", \"unique\": true }"), "{mongo}");
        assert!(!mongo.contains("validator"), "the schemas check the rows : {mongo}");
    }

    /// The statements of every table split again into the statements they are : what the designer runs is what it shows.
    #[test]
    fn the_script_of_the_tables_splits_into_their_statements() {
        for kind in Kind::ALL.into_iter().filter(|kind| kind.is_sql()) {
            for table in &TABLES {
                let made = am_ddl::table(kind, &design(kind, table));
                assert_eq!(
                    am_ddl::script::split(kind, &made.script).len(),
                    made.statements.len(),
                    "{kind:?} {}",
                    table.name
                );
            }
        }
        for table in &TABLES {
            let made = am_ddl::table(Kind::MongoDb, &design(Kind::MongoDb, table));
            assert!(am_ddl::mongo::parse(&made.script).is_ok(), "{}", table.name);
        }
    }

    #[test]
    fn a_database_is_made_on_every_kind() {
        for kind in Kind::ALL {
            let made = am_ddl::database::generate(kind, &database_design(kind, DEFAULT_DATABASE), "x");
            assert!(!am_ddl::has_errors(&made.issues), "{kind:?} : {:?}", made.issues);
        }
    }

    #[test]
    fn names_follow_the_kind() {
        assert_eq!(table_name(Kind::PostgreSql, "orders"), "public.orders");
        for kind in [Kind::MongoDb, Kind::MySql, Kind::MariaDb] {
            assert_eq!(table_name(kind, "orders"), "orders");
        }
        assert_eq!(key(Kind::MongoDb), "_id");
        assert_eq!(key(Kind::MySql), "id");
    }

    /// A schema says of a column what Get Schema says of the column of the table (`am_ddl::sync::etype_of`). A column of JSON
    /// holds free data also where its database keeps a text it checks (MariaDB).
    #[test]
    fn a_schema_types_each_column_as_its_table_does() {
        for kind in Kind::ALL.into_iter().filter(|kind| kind.is_sql()) {
            for table in &TABLES {
                for column in table.columns {
                    let made = match column.holds {
                        Holds::Json(_) => "json",
                        holds => am_ddl::sync::etype_of(kind, sql_type(kind, holds).name),
                    };
                    assert_eq!(
                        etype(kind, column.holds),
                        format!("EType.{made}"),
                        "{kind:?} {}.{}",
                        table.name,
                        column.name
                    );
                }
            }
        }
    }

    #[test]
    fn the_code_of_a_schema_holds_its_mark_its_rules_and_its_relations() {
        let code = schema_code(Kind::PostgreSql, &shop::ORDERS, "tour_shop", true, "pg_tour_s_orders");
        assert!(code.contains(&format!("\n{MARK}\n")), "{code}");
        assert!(code.contains("// The tour made the database tour_shop for it"), "{code}");
        assert!(code.contains("let name: string = 'pg_tour_s_orders';"), "{code}");
        assert!(
            code.contains(
                "id: <ISchemaProperty>{ __type: EType.number, isPrimaryKey: true, isAutoIncrementByDB: true },"
            ),
            "{code}"
        );
        assert!(
            code.contains(
                "order_no: <ISchemaProperty>{ __type: EType.number, isAutoIncrementByAM: { start: 1001, step: 1 } },"
            ),
            "{code}"
        );
        assert!(
            code.contains("customer_id: <ISchemaProperty>{ __type: EType.number, validations: { required: true }, database: 'tour_shop', collection: 'public.customers', column: 'id' },"),
            "{code}"
        );
        assert!(
            code.contains("conversions: { trim: true, toUpperCase: true, defaults: { defaultValue: 'PENDING' } }"),
            "{code}"
        );
        assert!(code.contains("shipping: <ISchemaProperty>{ __type: EType.json },"), "{code}");
        assert!(
            code.contains("items: <ISchemaProperty>{ __type: EType.number, isVirtualField: true, database: 'tour_shop', collection: 'public.order_items', s_columnVirtualLinker: 'id', t_columnVirtualLinker: 'order_id' },"),
            "{code}"
        );
        assert!(code.ends_with("module.exports = { name, schema };"));

        let mongo = schema_code(Kind::MongoDb, &shop::PRODUCTS, "appdb", false, "m_products");
        assert!(mongo.contains("// It sits in your database appdb, which stays"), "{mongo}");
        assert!(!mongo.contains(MADE), "{mongo}");
        assert!(mongo.contains("_id: <ISchemaProperty>{ __type: EType.objectId, isPrimaryKey: true, isAutoGenerateByAM: { valueGeneratorType: 'ObjectID' } },"), "{mongo}");
        assert!(mongo.contains("    details: {\n        color: EType.string,"), "{mongo}");
        assert!(mongo.contains("        tags: [EType.string],\n    },"), "{mongo}");
        assert!(mongo.contains("category_id: <ISchemaProperty>{ __type: EType.objectId, validations: { required: true }, database: 'appdb', collection: 'categories', column: '_id' },"), "{mongo}");

        let mysql = schema_code(Kind::MySql, &shop::CUSTOMERS, "tour_shop", true, "m_customers");
        assert!(mysql.contains("is_vip: <ISchemaProperty>{ __type: EType.boolean, conversions: { defaults: { defaultValue: false } } },"), "{mysql}");
        assert!(
            mysql.contains("phone: <ISchemaProperty>{ __type: EType.string, conversions: { encryption: true } },"),
            "{mysql}"
        );
        assert!(mysql.contains("email: <ISchemaProperty>{ __type: EType.string, validations: { required: true, unique: true, email: true, maxLength: 120 }"), "{mysql}");
    }

    /// A schema names only what a schema may say : the keys the server takes of a property, of its validations and of
    /// its conversions.
    #[test]
    fn a_schema_says_only_what_the_server_takes() {
        let known = [
            "__type",
            "validations",
            "conversions",
            "database",
            "collection",
            "column",
            "isPrimaryKey",
            "isAutoIncrementByDB",
            "isVirtualField",
            "s_columnVirtualLinker",
            "t_columnVirtualLinker",
            "isAutoIncrementByAM",
            "isAutoGenerateByAM",
            "required",
            "unique",
            "email",
            "min",
            "max",
            "minLength",
            "maxLength",
            "enum",
            "trim",
            "toLowerCase",
            "toUpperCase",
            "defaults",
            "defaultValue",
            "encryption",
            "hashing",
            "start",
            "step",
            "valueGeneratorType",
        ];
        for kind in Kind::ALL {
            for table in &TABLES {
                let code = schema_code(kind, table, "tour_shop", true, "n");
                for line in code.lines().filter(|line| line.contains("<ISchemaProperty>")) {
                    let (_, object) = line.split_once("<ISchemaProperty>").expect("a property");
                    for word in object.split(|letter: char| !(letter.is_ascii_alphanumeric() || letter == '_')) {
                        let key = object.contains(&format!("{word}:"));
                        if key && !word.is_empty() {
                            assert!(known.contains(&word), "{kind:?} {} : {word}", table.name);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_row_points_by_keys() {
        let mut keys = Keys::new();
        keys.insert(("customers", 3), Bson::Int32(17));
        let order = doc! { "customer_id": 3_i64, "status": "PAID", "shipping": { "city": "Pune" } };
        let made = row_for(&shop::ORDERS, &order, &keys);
        assert_eq!(made, doc! { "customer_id": 17, "status": "PAID", "shipping": { "city": "Pune" } });
        let unknown = row_for(&shop::ORDERS, &doc! { "customer_id": 4_i64 }, &keys);
        assert!(unknown.is_empty(), "a key not saved yet is left out");
        let customer = doc! { "name": "a", "is_vip": true };
        assert_eq!(row_for(&shop::CUSTOMERS, &customer, &keys).get("is_vip"), Some(&Bson::Boolean(true)));
    }
}
