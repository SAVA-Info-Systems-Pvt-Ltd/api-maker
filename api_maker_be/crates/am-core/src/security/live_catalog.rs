//! What the databases of an account say of their tables, for the tables no schema of API Maker describes and for the
//! relations a schema leaves out : the columns and which of them always have a value, their types, the ones whose values
//! are unique, the ones an index starts with, and the foreign keys. A database is asked once for all of its tables, never
//! table by table, and never for a row.
//!
//! (A collection of MongoDB has no catalog : the names of the fields of a few of its documents are read by
//! `fill_live_columns` of the scan.)

use std::collections::HashMap;
use std::sync::Arc;

use am_sql::Built;
use am_value::js::value::{is_truthy, to_text};
use bson::{Bson, Document, doc};

use crate::app::App;
use crate::engine::Engine;
use crate::error::Outcome;
use crate::request::AmData;

/// What a database says of one of its tables.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct LiveTable {
    /// Its columns, in their order.
    pub columns: Vec<String>,
    /// The type of each, as the database names it.
    pub types: Vec<(String, String)>,
    /// The columns which always have a value.
    pub required: Vec<String>,
    /// The columns whose values are unique, each by itself.
    pub unique: Vec<String>,
    /// The columns an index starts with.
    pub indexed: Vec<String>,
    /// Its primary key, when it is one column.
    pub primary_key: Option<String>,
    /// The columns which refer to another table, with that table.
    pub relations: Vec<(String, String)>,
}

/// The tables of a database, by their names as the instance lists them (`public.orders`, `orders`).
pub(super) type LiveTables = HashMap<String, LiveTable>;

/// What each kind of database is asked. A row of `columns` : `of_schema`, `of_table`, `name`, `required`, `type`. A row of
/// `keys` : `of_schema`, `of_table`, `name` (the column), `kind` (`P` the primary key, `U` a unique key, `I` an index which
/// starts with it, `R` a foreign key), `of_key` (which key), `to_schema`, `to_table`.
struct Questions {
    columns: String,
    keys: Vec<String>,
    values: Vec<Bson>,
}

fn questions(kind: &str, database: &str) -> Option<Questions> {
    let text = Bson::String(database.to_owned());
    Some(match kind {
        "POSTGRE_SQL_DB" => Questions {
            columns: "SELECT n.nspname::text AS of_schema, c.relname::text AS of_table, a.attname::text AS name, \
                    a.attnotnull AS required, pg_catalog.format_type(a.atttypid, a.atttypmod)::text AS type \
                FROM pg_catalog.pg_attribute a JOIN pg_catalog.pg_class c ON c.oid = a.attrelid \
                JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace \
                WHERE c.relkind IN ('r', 'p', 'v', 'm', 'f') AND a.attnum > 0 AND NOT a.attisdropped \
                    AND n.nspname NOT IN ('pg_catalog', 'information_schema') AND n.nspname !~ '^pg_(toast|temp)' \
                ORDER BY a.attrelid, a.attnum"
                .to_owned(),
            keys: vec![
                "SELECT n.nspname::text AS of_schema, c.relname::text AS of_table, a.attname::text AS name, \
                        CASE k.contype WHEN 'p' THEN 'P' WHEN 'u' THEN 'U' ELSE 'R' END AS kind, k.oid::text AS of_key, \
                        q.nspname::text AS to_schema, p.relname::text AS to_table \
                    FROM pg_catalog.pg_constraint k JOIN pg_catalog.pg_class c ON c.oid = k.conrelid \
                    JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace \
                    JOIN pg_catalog.pg_attribute a ON a.attrelid = k.conrelid AND a.attnum = ANY (k.conkey) \
                    LEFT JOIN pg_catalog.pg_class p ON p.oid = k.confrelid \
                    LEFT JOIN pg_catalog.pg_namespace q ON q.oid = p.relnamespace \
                    WHERE k.contype IN ('p', 'u', 'f') ORDER BY k.oid, a.attnum"
                    .to_owned(),
                // (`indkey` counts from 0.)
                "SELECT n.nspname::text AS of_schema, c.relname::text AS of_table, a.attname::text AS name, \
                        CASE WHEN i.indisunique AND i.indnatts = 1 AND i.indpred IS NULL THEN 'U' ELSE 'I' END AS kind, \
                        i.indexrelid::text AS of_key \
                    FROM pg_catalog.pg_index i JOIN pg_catalog.pg_class c ON c.oid = i.indrelid \
                    JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace \
                        AND n.nspname NOT IN ('pg_catalog', 'information_schema') AND n.nspname !~ '^pg_(toast|temp)' \
                    JOIN pg_catalog.pg_attribute a ON a.attrelid = i.indrelid AND a.attnum = i.indkey[0]"
                    .to_owned(),
            ],
            values: Vec::new(),
        },
        "MYSQL_DB" | "MARIA_DB" => Questions {
            columns: "SELECT TABLE_NAME AS of_table, COLUMN_NAME AS name, \
                    CASE WHEN IS_NULLABLE = 'NO' THEN 1 ELSE 0 END AS required, DATA_TYPE AS type \
                FROM information_schema.COLUMNS WHERE TABLE_SCHEMA = ? ORDER BY TABLE_NAME, ORDINAL_POSITION"
                .to_owned(),
            keys: vec![
                "SELECT TABLE_NAME AS of_table, COLUMN_NAME AS name, 'R' AS kind, CONSTRAINT_NAME AS of_key, \
                        REFERENCED_TABLE_NAME AS to_table \
                    FROM information_schema.KEY_COLUMN_USAGE \
                    WHERE TABLE_SCHEMA = ? AND REFERENCED_TABLE_NAME IS NOT NULL ORDER BY TABLE_NAME, ORDINAL_POSITION"
                    .to_owned(),
                "SELECT TABLE_NAME AS of_table, INDEX_NAME AS of_key, MIN(CASE WHEN SEQ_IN_INDEX = 1 THEN COLUMN_NAME END) AS name, \
                        CASE WHEN COUNT(*) > 1 OR MAX(NON_UNIQUE) = 1 THEN 'I' WHEN INDEX_NAME = 'PRIMARY' THEN 'P' \
                            ELSE 'U' END AS kind \
                    FROM information_schema.STATISTICS WHERE TABLE_SCHEMA = ? GROUP BY TABLE_NAME, INDEX_NAME"
                    .to_owned(),
            ],
            values: vec![text],
        },
        _ => return None,
    })
}

/// Whether a database belongs to the server itself, by the type of its instance. A scan does not look into it : it holds no
/// rows of persons, and a connection which stays in a template keeps PostgreSQL from making databases.
/// What a group, a schema or a hook names there is known without.
pub(super) fn is_of_the_server(kind: &str, database: &str) -> bool {
    let names: &[&str] = match kind {
        "MONGO_DB" => &["admin", "local", "config"],
        "POSTGRE_SQL_DB" => &["template0", "template1"],
        "MYSQL_DB" | "MARIA_DB" => &["information_schema", "metrics_schema", "mysql", "performance_schema", "sys"],
        _ => &[],
    };
    names.iter().any(|name| name.eq_ignore_ascii_case(database))
}

/// The tables of a database with what its catalog says of them. `None` for a database without a catalog (MongoDB).
pub(super) async fn tables_of(
    app: &App,
    am: &AmData,
    engine: &Arc<dyn Engine>,
    database: &str,
) -> Outcome<Option<LiveTables>> {
    let (Some(driver), Some(asked)) = (engine.sql(), questions(engine.name(), database)) else { return Ok(None) };
    let rows = |sql: &str| {
        let built = Built { sql: sql.to_owned(), values: asked.values.clone(), ..Built::default() };
        async move {
            let rows = driver.rows(app, am, &built).await?;
            Ok::<Vec<Document>, crate::error::Thrown>(
                rows.into_iter()
                    .filter_map(|row| if let Bson::Document(row) = row { Some(row) } else { None })
                    .collect(),
            )
        }
    };
    let (columns, keys) =
        tokio::join!(rows(&asked.columns), futures_util::future::try_join_all(asked.keys.iter().map(|sql| rows(sql))));
    Ok(Some(tables_from(&columns?, &keys?.concat())))
}

/// [`tables_of`] from the rows a catalog answers with.
fn tables_from(columns: &[Document], keys: &[Document]) -> LiveTables {
    let text = |row: &Document, name: &str| {
        row.get(name).filter(|value| !matches!(value, Bson::Null | Bson::Undefined)).map(to_text).unwrap_or_default()
    };
    let named = |row: &Document, schema: &str, table: &str| match (text(row, schema), text(row, table)) {
        (schema, table) if schema.is_empty() => table,
        (schema, table) => format!("{schema}.{table}"),
    };
    let push = |list: &mut Vec<String>, name: String| {
        if !name.is_empty() && !list.contains(&name) {
            list.push(name);
        }
    };
    let mut tables: LiveTables = HashMap::new();
    for row in columns {
        let table = tables.entry(named(row, "of_schema", "of_table")).or_default();
        let name = text(row, "name");
        if row.get("required").is_some_and(is_truthy) {
            table.required.push(name.clone());
        }
        table.types.push((name.clone(), text(row, "type").to_lowercase()));
        table.columns.push(name);
    }
    // How many columns each key has : a key of two columns makes none of them unique.
    let key_of = |row: &Document| (named(row, "of_schema", "of_table"), text(row, "kind"), text(row, "of_key"));
    let mut sizes: HashMap<(String, String, String), usize> = HashMap::new();
    for row in keys {
        *sizes.entry(key_of(row)).or_default() += 1;
    }
    for row in keys {
        let key = key_of(row);
        let is_alone = sizes.get(&key) == Some(&1);
        // A key of a table the columns do not tell of (no right to read it) says nothing useful.
        let Some(table) = tables.get_mut(&key.0) else { continue };
        let name = text(row, "name");
        match key.1.as_str() {
            "P" if is_alone => {
                table.primary_key = Some(name.clone());
                push(&mut table.unique, name.clone());
                push(&mut table.indexed, name);
            }
            "U" if is_alone => {
                push(&mut table.unique, name.clone());
                push(&mut table.indexed, name);
            }
            "I" => push(&mut table.indexed, name),
            "R" => {
                let target = named(row, "to_schema", "to_table");
                if !target.is_empty() && !table.relations.iter().any(|(column, to)| *column == name && *to == target) {
                    table.relations.push((name, target));
                }
            }
            _ => {}
        }
    }
    tables
}

/// Whether a group reaches a database of an instance at all, by its flags or its lists : only the catalog of such a database
/// is of use for the report.
pub(super) fn is_reached(groups: &[Document], instance: &str, database: &str) -> bool {
    let id = format!("{instance}:{database}");
    groups.iter().any(|group| {
        let flag =
            |name: &str| group.get_document("apisRegex").is_ok_and(|flags| flags.get(name).is_some_and(is_truthy));
        let lists = |name: &str, wanted: &str| {
            group
                .get_document("queryParams")
                .and_then(|lists| lists.get_array(name))
                .is_ok_and(|names| names.iter().any(|name| name.as_str() == Some(wanted)))
        };
        flag("allInstances")
            || (lists("instanceNames", instance) && (flag("allDatabases") || lists("databaseNames", &id)))
    })
}

/// Puts what a database says of a table into the collection of the snapshot : everything for a collection no schema
/// describes, and for one with a schema what the schema leaves out (a relation, a column which always has a value). What a
/// schema says stays.
pub(super) fn complete(collection: &mut Document, live: &LiveTable) {
    let has_schema = collection.get_bool("hasSchema").unwrap_or(false);
    let list = |names: &[String]| names.iter().cloned().map(Bson::String).collect::<Vec<_>>();
    if !has_schema {
        collection.insert("columns", list(&live.columns));
        if let Some(key) = &live.primary_key {
            collection.insert("primaryKey", key);
        }
    }
    let columns: Vec<String> =
        collection.get_array("columns").map(|names| names.iter().map(to_text).collect()).unwrap_or_default();
    let mut types = collection.get_document("columnTypes").cloned().unwrap_or_default();
    for (column, kind) in live.types.iter().filter(|(column, _)| columns.contains(column)) {
        types.insert(column.clone(), kind.clone());
    }
    collection.insert("columnTypes", types);
    for (key, names) in
        [("requiredColumns", &live.required), ("uniqueColumns", &live.unique), ("indexedColumns", &live.indexed)]
    {
        let mut all: Vec<Bson> = collection.get_array(key).cloned().unwrap_or_default();
        for name in names.iter().filter(|name| columns.contains(name)) {
            if !all.iter().any(|known| known.as_str() == Some(name)) {
                all.push(Bson::String(name.clone()));
            }
        }
        collection.insert(key, all);
    }
    for (key, name) in [("relations", "column"), ("links", "field")] {
        let mut all: Vec<Bson> = collection.get_array(key).cloned().unwrap_or_default();
        for (column, target) in live.relations.iter().filter(|(column, _)| columns.contains(column)) {
            let is_known =
                all.iter().filter_map(Bson::as_document).any(|known| known.get_str(name).ok() == Some(column.as_str()));
            if !is_known {
                all.push(Bson::Document(if key == "links" {
                    doc! { "field": column, "isVirtual": false, "targetCollection": target }
                } else {
                    doc! { "column": column, "targetCollection": target }
                }));
            }
        }
        collection.insert(key, all);
    }
}

#[cfg(test)]
#[path = "live_catalog_tests.rs"]
mod tests;
