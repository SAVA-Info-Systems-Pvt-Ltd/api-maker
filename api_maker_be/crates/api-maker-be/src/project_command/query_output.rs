//! What `supabase db query` prints of the rows of a statement : a table, CSV, or JSON.

use std::fmt::Write as _;

use am_core::engine::postgres::{Rows, objects};
use serde_json::Value;

/// The type `int8` : the driver reads one as a text, the Supabase CLI writes a number.
const INT8: u32 = 20;
/// The type `bytea` : the driver reads one as bytes, here it stays the text PostgreSQL writes (`\x0102`).
const BYTEA: u32 = 17;

/// The rows as `output` says (`json`, `csv`, else a table) ; a statement with no rows : what it did, as PostgreSQL says it.
///
/// # Errors
///
/// A value JSON has no word for.
pub(super) fn written(found: Rows, sql: &str, output: &str) -> Result<String, String> {
    if found.columns.is_empty() {
        return Ok(format!("{}\n", done(sql, found.affected)));
    }
    if output == "json" {
        return json(found);
    }
    let head: Vec<String> = found.columns.iter().map(|column| column.name.clone()).collect();
    let cell = |value: Option<String>| value.unwrap_or_else(|| "NULL".to_owned());
    let rows = found.rows.into_iter().map(|row| row.into_iter().map(cell).collect());
    let lines: Vec<Vec<String>> = std::iter::once(head).chain(rows).collect();
    if output == "csv" {
        let lines: Vec<String> =
            lines.iter().map(|line| line.iter().map(|value| quoted(value)).collect::<Vec<_>>().join(",")).collect();
        return Ok(format!("{}\n", lines.join("\n")));
    }
    Ok(table(&lines))
}

/// A value of CSV : between quotes when it holds what ends one.
fn quoted(value: &str) -> String {
    if value.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_owned()
    }
}

/// A table with lines around its cells, the names of the columns first. A value of several lines takes as many of them.
fn table(rows: &[Vec<String>]) -> String {
    let width = |cell: &String| cell.lines().map(|line| line.chars().count()).max().unwrap_or(0);
    let columns = rows.first().map_or(0, Vec::len);
    let widths: Vec<usize> = (0..columns).map(|at| rows.iter().map(|row| width(&row[at])).max().unwrap_or(0)).collect();
    let border = |left: &str, between: &str, right: &str| {
        let parts: Vec<String> = widths.iter().map(|width| "─".repeat(width + 2)).collect();
        format!("{left}{}{right}\n", parts.join(between))
    };
    let mut text = border("┌", "┬", "┐");
    for (at, row) in rows.iter().enumerate() {
        let height = row.iter().map(|cell| cell.lines().count()).max().unwrap_or(0).max(1);
        for line in 0..height {
            for (cell, width) in row.iter().zip(&widths) {
                let _ = write!(text, "│ {:<width$} ", cell.lines().nth(line).unwrap_or_default());
            }
            text.push_str("│\n");
        }
        if at == 0 {
            text.push_str(&border("├", "┼", "┤"));
        }
    }
    text.push_str(&border("└", "┴", "┘"));
    text
}

/// The rows as a list of objects, each value by the type of its column.
fn json(found: Rows) -> Result<String, String> {
    let columns = found.columns.clone();
    let texts = found.rows.clone();
    let rows = objects(found, |time| time).map_err(|thrown| format!("{thrown:?}"))?;
    let mut rows: Vec<Value> = rows.iter().map(am_core::configuration::json_of).collect();
    for (row, texts) in rows.iter_mut().zip(texts) {
        for (column, text) in columns.iter().zip(texts) {
            let Some(text) = text else { continue };
            let value = match column.type_oid {
                INT8 => text.parse::<i64>().ok().map(Value::from),
                BYTEA => Some(text.into()),
                _ => None,
            };
            if let (Some(value), Some(row)) = (value, row.as_object_mut()) {
                row.insert(column.name.clone(), value);
            }
        }
    }
    let text = serde_json::to_string_pretty(&rows).map_err(|error| error.to_string())?;
    Ok(format!("{text}\n"))
}

/// What a statement with no rows did, as PostgreSQL says it : `INSERT 0 2`, `UPDATE 1`, `CREATE TABLE`.
fn done(sql: &str, affected: u64) -> String {
    let words: Vec<String> =
        am_supabase::import::sql::words(sql).into_iter().take(8).map(|word| word.to_uppercase()).collect();
    let word = words.first().map(String::as_str).unwrap_or_default();
    match word {
        "INSERT" => format!("INSERT 0 {affected}"),
        "UPDATE" | "DELETE" | "MERGE" | "COPY" => format!("{word} {affected}"),
        "CREATE" | "ALTER" | "DROP" => {
            // What stands between it and what is made : `create or replace function`, `create unique index`.
            let between = ["OR", "REPLACE", "UNIQUE", "TEMP", "TEMPORARY", "GLOBAL", "LOCAL", "UNLOGGED", "RECURSIVE"];
            let mut of = words.iter().skip(1).map(String::as_str).filter(|word| !between.contains(word));
            let first = of.next().unwrap_or_default();
            let of_two = ["MATERIALIZED", "FOREIGN", "EVENT", "DEFAULT", "ACCESS", "USER"].contains(&first);
            let second = if of_two { of.next().unwrap_or_default() } else { "" };
            format!("{word} {first} {second}").trim_end().to_owned()
        }
        _ => word.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use am_core::engine::postgres::{Column, Columns};

    use super::*;

    fn rows(columns: &[(&str, u32)], rows: &[&[Option<&str>]]) -> Rows {
        let columns = columns.iter().map(|(name, oid)| Column { name: (*name).to_owned(), type_oid: *oid });
        let mut found = Rows::default();
        found.columns = Arc::new(columns.collect::<Columns>());
        found.rows = rows.iter().map(|row| row.iter().map(|value| value.map(str::to_owned)).collect()).collect();
        found
    }

    #[test]
    fn rows_are_a_table_csv_or_json() {
        let found = || {
            rows(
                &[("a", 23), ("b", 25), ("c", 25)],
                &[&[Some("1"), Some("x"), None], &[Some("2"), Some("y,\"z\nw"), Some("é")]],
            )
        };
        assert_eq!(
            written(found(), "select", "table").unwrap(),
            "┌───┬──────┬──────┐\n│ a │ b    │ c    │\n├───┼──────┼──────┤\n│ 1 │ x    │ NULL │\n│ 2 │ y,\"z │ é    │\n│   │ w    │      │\n└───┴──────┴──────┘\n"
        );
        assert_eq!(written(found(), "select", "csv").unwrap(), "a,b,c\n1,x,NULL\n2,\"y,\"\"z\nw\",é\n");
        let read: Value = serde_json::from_str(&written(found(), "select", "json").unwrap()).unwrap();
        assert_eq!(read, serde_json::json!([{ "a": 1, "b": "x", "c": null }, { "a": 2, "b": "y,\"z\nw", "c": "é" }]));
        assert_eq!(written(rows(&[("a", 23)], &[]), "select", "table").unwrap(), "┌───┐\n│ a │\n├───┤\n└───┘\n");
        assert_eq!(written(rows(&[("a", 23)], &[]), "select", "json").unwrap(), "[]\n");
    }

    #[test]
    fn json_has_the_types_of_the_columns() {
        let found = rows(
            &[("i", 20), ("n", 1700), ("t", 16), ("j", 3802), ("l", 1007), ("at", 1184), ("b", 17)],
            &[&[
                Some("9007199254740993"),
                Some("1.50"),
                Some("t"),
                Some("{\"x\": [1]}"),
                Some("{1,2}"),
                Some("2026-01-01 10:00:00+00"),
                Some("\\x0102"),
            ]],
        );
        let read: Value = serde_json::from_str(&written(found, "select", "json").unwrap()).unwrap();
        assert_eq!(
            read,
            serde_json::json!([{ "i": 9_007_199_254_740_993_i64, "n": "1.50", "t": true, "j": { "x": [1] }, "l": [1, 2], "at": "2026-01-01T10:00:00.000Z", "b": "\\x0102" }])
        );
    }

    #[test]
    fn a_statement_with_no_rows_says_what_it_did() {
        for (sql, said) in [
            ("insert into a values (1)", "INSERT 0 2"),
            ("-- now\nupdate a set b = 1", "UPDATE 2"),
            ("create or replace function f() returns int", "CREATE FUNCTION"),
            ("create unique index i on a (b)", "CREATE INDEX"),
            ("drop materialized view v", "DROP MATERIALIZED VIEW"),
            ("alter default privileges in schema public grant select on tables to anon", "ALTER DEFAULT PRIVILEGES"),
            ("vacuum a", "VACUUM"),
        ] {
            let mut done = Rows::default();
            done.affected = 2;
            assert_eq!(written(done, sql, "json").unwrap(), format!("{said}\n"));
        }
    }
}
