//! PostgreSQL. It says itself what a view shows (`pg_depend`), whatever its text is.

use std::collections::{BTreeMap, BTreeSet};

use super::catalog::{Asked, Row};
use super::graph::{Action, Facts, Reference, RoutineId, Runs, Shows, Table, Trigger, table};
use super::sql::{Columns, Event};
use crate::error::Outcome;

/// Every table and view somebody made.
const TABLES: &str = "SELECT c.oid::text AS id, n.nspname::text AS of_schema, c.relname::text AS name, \
        c.relkind = 'v' AS is_view \
    FROM pg_catalog.pg_class c JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace \
    WHERE c.relkind IN ('r', 'p', 'v', 'm', 'f') AND n.nspname NOT IN ('pg_catalog', 'information_schema') \
    AND n.nspname !~ '^pg_(toast|temp)'";

/// What is shown by a view, and by a table of its partitions (and of the ones which inherit from it). A materialized view shows
/// what it was made of last : it is written itself (`REFRESH`).
const SHOWS: &str = "SELECT r.ev_class::text AS id, d.refobjid::text AS shown, true AS through, \
        d.refclassid = 'pg_catalog.pg_proc'::pg_catalog.regclass AS is_routine \
    FROM pg_catalog.pg_rewrite r \
    JOIN pg_catalog.pg_class v ON v.oid = r.ev_class AND v.relkind = 'v' \
    JOIN pg_catalog.pg_depend d ON d.classid = 'pg_catalog.pg_rewrite'::pg_catalog.regclass AND d.objid = r.oid \
        AND d.deptype = 'n' AND d.refobjid <> r.ev_class \
        AND d.refclassid IN ('pg_catalog.pg_class'::pg_catalog.regclass, 'pg_catalog.pg_proc'::pg_catalog.regclass) \
    WHERE r.ev_type = '1' \
    UNION SELECT i.inhparent::text, i.inhrelid::text, true, false FROM pg_catalog.pg_inherits i";

/// Where the rows a caller sees of a table go by a policy : what the policy reads.
const POLICIES: &str = "SELECT DISTINCT p.polrelid::text AS id, d.refobjid::text AS shown, false AS through, \
        d.refclassid = 'pg_catalog.pg_proc'::pg_catalog.regclass AS is_routine \
    FROM pg_catalog.pg_policy p \
    JOIN pg_catalog.pg_class t ON t.oid = p.polrelid AND t.relrowsecurity \
    JOIN pg_catalog.pg_depend d ON d.classid = 'pg_catalog.pg_policy'::pg_catalog.regclass AND d.objid = p.oid \
        AND d.refobjid <> p.polrelid \
        AND d.refclassid IN ('pg_catalog.pg_class'::pg_catalog.regclass, 'pg_catalog.pg_proc'::pg_catalog.regclass) \
    WHERE p.polcmd IN ('r', '*')";

/// The triggers which run, with the columns they are for. (The ones in C write no table, but for some of known extensions :
/// `temporal_tables` keeps the rows as they were in a table of its own, `refint` removes the ones which refer to a row.)
const TRIGGERS: &str = "SELECT t.tgrelid::text AS id, t.tgfoid::text AS routine, t.tgtype::int4 AS on_what, \
        t.tgdeferrable AS can_wait, \
        (SELECT pg_catalog.string_agg(a.attname::text, pg_catalog.chr(10)) FROM pg_catalog.pg_attribute a \
            WHERE a.attrelid = t.tgrelid AND a.attnum = ANY (t.tgattr)) AS columns \
    FROM pg_catalog.pg_trigger t \
    JOIN pg_catalog.pg_proc p ON p.oid = t.tgfoid \
    JOIN pg_catalog.pg_language l ON l.oid = p.prolang \
        AND (l.lanname NOT IN ('internal', 'c') OR p.proname IN ('versioning', 'check_foreign_key')) \
    WHERE t.tgenabled <> 'D'";

/// What is done besides a write, or instead of it (`CREATE RULE`).
const RULES: &str = "SELECT r.ev_class::text AS id, r.ev_type::text AS on_what, pg_catalog.pg_get_ruledef(r.oid) AS text \
    FROM pg_catalog.pg_rewrite r \
    JOIN pg_catalog.pg_class c ON c.oid = r.ev_class \
    JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace AND n.nspname NOT IN ('pg_catalog', 'information_schema') \
    WHERE r.ev_type <> '1' AND r.ev_enabled <> 'D'";

const REFERENCES: &str = "SELECT k.conrelid::text AS child, k.confrelid::text AS parent, \
        k.confdeltype::text AS on_delete, k.confupdtype::text AS on_update, \
        (SELECT pg_catalog.string_agg(a.attname::text, pg_catalog.chr(10)) FROM pg_catalog.pg_attribute a \
            WHERE a.attrelid = k.conrelid AND a.attnum = ANY (k.conkey)) AS columns, \
        (SELECT pg_catalog.string_agg(a.attname::text, pg_catalog.chr(10)) FROM pg_catalog.pg_attribute a \
            WHERE a.attrelid = k.confrelid AND a.attnum = ANY (k.confkey)) AS parent_columns \
    FROM pg_catalog.pg_constraint k WHERE k.contype = 'f'";

/// The columns PostgreSQL works out of other ones of their row, by their tables : an update which names none of them changes them
/// all the same. (Since version 12.)
const MADE_COLUMNS: &str = "SELECT a.attrelid::text AS id, \
        pg_catalog.string_agg(a.attname::text, pg_catalog.chr(10)) AS columns \
    FROM pg_catalog.pg_attribute a WHERE a.attgenerated <> '' AND NOT a.attisdropped GROUP BY a.attrelid";

/// The routines somebody made. PostgreSQL refuses every write of one which is not `VOLATILE`. (The ones in C are left out, but
/// for the ones which are known to write tables : what `pg_graphql` is asked for can be a mutation.)
const ROUTINES: &str = "SELECT p.oid::text AS id, n.nspname::text AS of_schema, p.proname::text AS name, \
        p.provolatile IN ('i', 's') AS only_reads \
    FROM pg_catalog.pg_proc p \
    JOIN pg_catalog.pg_namespace n ON n.oid = p.pronamespace AND n.nspname NOT IN ('pg_catalog', 'information_schema') \
    JOIN pg_catalog.pg_language l ON l.oid = p.prolang AND (l.lanname NOT IN ('internal', 'c') \
        OR p.proname IN ('versioning', 'check_foreign_key') OR n.nspname = 'graphql' AND p.proname = '_internal_resolve')";

/// (A function whose body is no text says it with the statement which made it. What is in another language nobody reads.)
const TEXTS: &str = "SELECT p.oid::text AS id, CASE WHEN l.lanname NOT IN ('sql', 'plpgsql') THEN NULL \
        WHEN p.prosrc = '' THEN pg_catalog.pg_get_functiondef(p.oid) ELSE p.prosrc END AS text \
    FROM pg_catalog.pg_proc p JOIN pg_catalog.pg_language l ON l.oid = p.prolang WHERE p.oid IN (";

/// The bits of `tgtype`, each with what it says the trigger is for.
const INSERT: i64 = 4;
const DELETE: i64 = 8;
const UPDATE: i64 = 16;
const TRUNCATE: i64 = 32;

/// A connection is to one database : `databases` is that one.
pub(super) async fn facts(asked: &Asked<'_>, databases: &BTreeSet<String>) -> Outcome<Facts> {
    let Some(database) = databases.first() else { return Ok(Facts::default()) };
    let mut facts = Facts::default();
    let mut by_id: BTreeMap<String, Table> = BTreeMap::new();
    let mut views = Vec::new();
    for row in asked.rows(TABLES, &[]).await? {
        let table = table(database, &row.text("of_schema"), &row.text("name"));
        if row.is("is_view") {
            views.push(table.clone());
        }
        facts.tables.insert(table.clone());
        by_id.insert(row.text("id"), table);
    }
    let of = |row: &Row, name: &str| by_id.get(&row.text(name)).cloned();
    let routine = |id: String| RoutineId { database: database.clone(), id };
    let shown = asked.rows_if_known(SHOWS, &[]).await?;
    if shown.is_none() {
        // (A server which speaks as PostgreSQL does, and does not say what its views show.)
        facts.shows.extend(views.into_iter().map(|view| (view, Shows::Text(None))));
    }
    let of_policies = asked.rows_if_known(POLICIES, &[]).await?;
    for row in shown.into_iter().chain(of_policies).flatten() {
        let Some(view) = of(&row, "id") else { continue };
        if row.is("is_routine") {
            facts.shows.push((view, Shows::Routine(routine(row.text("shown")))));
        } else if let Some(shown) = of(&row, "shown") {
            facts.shows.push((view, Shows::Table { table: shown, through: row.is("through") }));
        }
    }
    let made_columns: BTreeMap<String, BTreeSet<String>> = asked
        .rows_if_known(MADE_COLUMNS, &[])
        .await?
        .into_iter()
        .flatten()
        .map(|row| (row.text("id"), row.names("columns")))
        .collect();
    // The columns of a table something goes by. None (any of them) when one is worked out of others.
    let of_table = |table: String, columns: BTreeSet<String>| match made_columns.get(&table) {
        Some(made) if !made.is_disjoint(&columns) => BTreeSet::new(),
        _ => columns,
    };
    for row in asked.rows_if_known(TRIGGERS, &[]).await?.unwrap_or_default() {
        let Some(table) = of(&row, "id") else { continue };
        let bits: i64 = row.text("on_what").parse().unwrap_or_default();
        let columns = of_table(row.text("id"), row.names("columns"));
        let update = Event::Update(if columns.is_empty() { Columns::All } else { Columns::Some(columns) });
        let events = [
            (INSERT, Event::Insert),
            (UPDATE, update),
            (DELETE, Event::Delete),
            (TRUNCATE, Event::Truncate { cascade: false }),
        ];
        let on = events.into_iter().filter(|(bit, _)| bits & bit != 0).map(|(_, event)| event).collect();
        let home = (database.clone(), String::new());
        let (runs, can_wait) = (Runs::Routine(routine(row.text("routine"))), row.is("can_wait"));
        facts.triggers.push(Trigger { table, home, on, runs, can_wait });
    }
    for row in asked.rows_if_known(RULES, &[]).await?.unwrap_or_default() {
        let Some(table) = of(&row, "id") else { continue };
        let on = match row.text("on_what").as_str() {
            "2" => Event::Update(Columns::All),
            "3" => Event::Insert,
            _ => Event::Delete,
        };
        let home = (database.clone(), String::new());
        facts.triggers.push(Trigger {
            table,
            home,
            on: BTreeSet::from([on]),
            runs: Runs::Text(row.text_or_none("text")),
            can_wait: false,
        });
    }
    let action = |code: String| match code.as_str() {
        "c" => Action::Cascade,
        "n" | "d" => Action::Empty,
        _ => Action::Nothing,
    };
    for row in asked.rows_if_known(REFERENCES, &[]).await?.unwrap_or_default() {
        let (Some(child), Some(parent)) = (of(&row, "child"), of(&row, "parent")) else { continue };
        facts.references.push(Reference {
            child,
            columns: row.names("columns"),
            parent,
            parent_columns: of_table(row.text("parent"), row.names("parent_columns")),
            on_delete: action(row.text("on_delete")),
            on_update: action(row.text("on_update")),
        });
    }
    for row in asked.rows_if_known(ROUTINES, &[]).await?.unwrap_or_default() {
        let id = routine(row.text("id"));
        if row.is("only_reads") {
            facts.only_read.insert(id.clone());
        }
        facts.routines.push((id, row.text("of_schema"), row.text("name")));
    }
    Ok(facts)
}

pub(super) async fn texts(
    asked: &Asked<'_>,
    routines: &BTreeSet<RoutineId>,
) -> Outcome<BTreeMap<RoutineId, Option<String>>> {
    let Some(database) = routines.first().map(|routine| routine.database.clone()) else { return Ok(BTreeMap::new()) };
    // (The numbers the catalog gave.)
    let ids: Vec<String> = routines.iter().filter_map(|id| Some(id.id.parse::<u32>().ok()?.to_string())).collect();
    let rows = asked.rows(format!("{TEXTS}{})", ids.join(", ")), &[]).await?;
    let text = |row: &Row| (RoutineId { database: database.clone(), id: row.text("id") }, row.text_or_none("text"));
    Ok(rows.iter().map(text).collect())
}
