//! MySQL and MariaDB. What the user of the instance may not see they say nothing of, or not what it does : a view without a
//! text, a routine without a body. (Of a trigger they say nothing without the `TRIGGER` privilege on its table.)

use std::collections::{BTreeMap, BTreeSet};

use super::catalog::{Asked, as_the_server_writes, by_database};
use super::graph::{Action, Facts, Reference, RoutineId, Runs, Shows, Trigger, table};
use super::sql::{Columns, Event};
use crate::error::Outcome;

/// `?, ?, …`
fn places(count: usize) -> String {
    vec!["?"; count].join(", ")
}

pub(super) async fn facts(asked: &Asked<'_>, databases: &BTreeSet<String>) -> Outcome<Facts> {
    let mut facts = Facts::default();
    let names = asked.rows("SELECT SCHEMA_NAME AS name FROM information_schema.SCHEMATA", &[]).await?;
    let names = as_the_server_writes(names, databases);
    if names.is_empty() {
        return Ok(facts);
    }
    let values: Vec<&str> = names.iter().map(String::as_str).collect();
    let of = places(values.len());

    let sql = format!(
        "SELECT TABLE_SCHEMA AS of_database, TABLE_NAME AS name FROM information_schema.TABLES WHERE TABLE_SCHEMA IN ({of})"
    );
    for row in asked.rows(sql, &values).await? {
        facts.tables.insert(table(&row.text("of_database"), "", &row.text("name")));
    }
    let sql = format!(
        "SELECT TABLE_SCHEMA AS of_database, TABLE_NAME AS name, VIEW_DEFINITION AS text FROM information_schema.VIEWS \
         WHERE TABLE_SCHEMA IN ({of})"
    );
    for row in asked.rows(sql, &values).await? {
        let text = row.text_or_none("text").filter(|text| !text.is_empty());
        facts.shows.push((table(&row.text("of_database"), "", &row.text("name")), Shows::Text(text)));
    }
    let sql = format!(
        "SELECT TRIGGER_SCHEMA AS of_database, EVENT_OBJECT_SCHEMA AS table_database, EVENT_OBJECT_TABLE AS of_table, \
         EVENT_MANIPULATION AS on_what, ACTION_STATEMENT AS text FROM information_schema.TRIGGERS \
         WHERE EVENT_OBJECT_SCHEMA IN ({of})"
    );
    for row in asked.rows(sql, &values).await? {
        let on = match row.text("on_what").as_str() {
            "INSERT" => Event::Insert,
            "UPDATE" => Event::Update(Columns::All),
            _ => Event::Delete,
        };
        facts.triggers.push(Trigger {
            table: table(&row.text("table_database"), "", &row.text("of_table")),
            home: (row.text("of_database").to_lowercase(), String::new()),
            on: BTreeSet::from([on]),
            runs: Runs::Text(row.text_or_none("text").filter(|text| !text.is_empty())),
            can_wait: false,
        });
    }
    references(asked, &of, &values, &mut facts).await?;
    let sql = format!(
        "SELECT DISTINCT ROUTINE_SCHEMA AS of_database, ROUTINE_NAME AS name FROM information_schema.ROUTINES \
         WHERE ROUTINE_SCHEMA IN ({of})"
    );
    for row in asked.rows(sql, &values).await? {
        let name = row.text("name");
        let id = RoutineId { database: row.text("of_database").to_lowercase(), id: name.to_lowercase() };
        facts.routines.push((id, String::new(), name));
    }
    Ok(facts)
}

/// The foreign keys which do something with the rows which refer to a row.
async fn references(asked: &Asked<'_>, of: &str, values: &[&str], facts: &mut Facts) -> Outcome<()> {
    let sql = format!(
        "SELECT k.CONSTRAINT_SCHEMA AS of_database, k.CONSTRAINT_NAME AS name, k.TABLE_SCHEMA AS child_database, \
         k.TABLE_NAME AS child, k.COLUMN_NAME AS child_column, k.REFERENCED_TABLE_SCHEMA AS parent_database, \
         k.REFERENCED_TABLE_NAME AS parent, k.REFERENCED_COLUMN_NAME AS parent_column, r.DELETE_RULE AS on_delete, \
         r.UPDATE_RULE AS on_update \
         FROM information_schema.KEY_COLUMN_USAGE k JOIN information_schema.REFERENTIAL_CONSTRAINTS r \
         ON r.CONSTRAINT_SCHEMA = k.CONSTRAINT_SCHEMA AND r.CONSTRAINT_NAME = k.CONSTRAINT_NAME AND r.TABLE_NAME = k.TABLE_NAME \
         WHERE k.TABLE_SCHEMA IN ({of}) AND r.CONSTRAINT_SCHEMA IN ({of}) AND k.REFERENCED_TABLE_NAME IS NOT NULL"
    );
    let twice: Vec<&str> = values.iter().chain(values).copied().collect();
    let mut by_name: BTreeMap<(String, String, String), Reference> = BTreeMap::new();
    for row in asked.rows(sql, &twice).await? {
        let action = |name: &str| match row.text(name).as_str() {
            "CASCADE" => Action::Cascade,
            "SET NULL" | "SET DEFAULT" => Action::Empty,
            _ => Action::Nothing,
        };
        let (on_delete, on_update) = (action("on_delete"), action("on_update"));
        if (on_delete, on_update) == (Action::Nothing, Action::Nothing) {
            continue;
        }
        let name = (row.text("of_database"), row.text("child"), row.text("name"));
        let reference = by_name.entry(name).or_insert_with(|| Reference {
            child: table(&row.text("child_database"), "", &row.text("child")),
            columns: BTreeSet::new(),
            parent: table(&row.text("parent_database"), "", &row.text("parent")),
            parent_columns: BTreeSet::new(),
            on_delete,
            on_update,
        });
        reference.columns.insert(row.text("child_column").to_lowercase());
        reference.parent_columns.insert(row.text("parent_column").to_lowercase());
    }
    if by_name.values().any(|reference| reference.on_update != Action::Nothing) {
        // The columns which are worked out of other ones of their row : an update which names none of them changes them all the
        // same.
        let parents: BTreeSet<String> = by_name.values().map(|reference| reference.parent.1.clone()).collect();
        let sql = format!(
            "SELECT TABLE_SCHEMA AS of_database, TABLE_NAME AS name, COLUMN_NAME AS made FROM information_schema.COLUMNS \
             WHERE TABLE_SCHEMA IN ({of}) AND LOWER(TABLE_NAME) IN ({}) AND GENERATION_EXPRESSION <> ''",
            places(parents.len())
        );
        let values: Vec<&str> = values.iter().copied().chain(parents.iter().map(String::as_str)).collect();
        for row in asked.rows_if_known(sql, &values).await?.unwrap_or_default() {
            let (parent, column) =
                (table(&row.text("of_database"), "", &row.text("name")), row.text("made").to_lowercase());
            for reference in by_name.values_mut().filter(|reference| reference.parent == parent) {
                if reference.parent_columns.contains(&column) {
                    reference.parent_columns.clear();
                }
            }
        }
    }
    facts.references.extend(by_name.into_values());
    Ok(())
}

pub(super) async fn texts(
    asked: &Asked<'_>,
    routines: &BTreeSet<RoutineId>,
) -> Outcome<BTreeMap<RoutineId, Option<String>>> {
    let mut texts: BTreeMap<RoutineId, Option<String>> = BTreeMap::new();
    for (database, routines) in by_database(routines) {
        // (Names of routines are the same in any letters. The ones of databases are not, on some servers.)
        let sql = format!(
            "SELECT ROUTINE_NAME AS name, ROUTINE_BODY AS body, ROUTINE_DEFINITION AS text FROM information_schema.ROUTINES \
             WHERE LOWER(ROUTINE_SCHEMA) = ? AND ROUTINE_NAME IN ({})",
            places(routines.len())
        );
        let values: Vec<&str> =
            std::iter::once(database).chain(routines.iter().map(|routine| routine.id.as_str())).collect();
        for row in asked.rows(sql, &values).await? {
            let id = RoutineId { database: database.to_owned(), id: row.text("name").to_lowercase() };
            // (`EXTERNAL` : in another language than SQL.)
            let text = row.text_or_none("text").filter(|text| !text.is_empty() && row.text("body") == "SQL");
            // A procedure and a function can have the same name.
            let texts = texts.entry(id).or_insert_with(|| Some(String::new()));
            *texts = texts.take().zip(text).map(|(before, text)| format!("{before}{text};\n"));
        }
    }
    Ok(texts)
}
