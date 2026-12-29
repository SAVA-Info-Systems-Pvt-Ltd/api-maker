//! The table of the messages of Realtime (`realtime.messages`), which is split by day. Supabase's own Realtime makes the tables
//! of yesterday, today and the next three days, and drops those older than three days ; a database it no longer serves
//! has none of today after a while : then the policies of private channels can not be asked (their rows are written there and
//! rolled back) and what the database says (`realtime.send`) is lost. The engine makes and drops them in its place.
//!
//! A database the engine made itself has one table for every day (`realtime.messages_default`), whose old rows go.

use chrono::{Days, NaiveDate};
use serde_json::Value;

use super::super::Context;

/// For how many days the messages are kept.
const KEPT: u64 = 3;

/// What there is : whether the table is split at all, its table for every other day, the names of its parts, today (UTC).
const LOOK: &str = "SELECT json_build_object(
  'split', coalesce(messages.relkind = 'p', false),
  'default', (SELECT t.partdefid::regclass::text FROM pg_partitioned_table t WHERE t.partrelid = messages.oid AND t.partdefid <> 0),
  'parts', coalesce((SELECT json_agg(c.relname) FROM pg_inherits i JOIN pg_class c ON c.oid = i.inhrelid WHERE i.inhparent = messages.oid), '[]'),
  'today', (now() AT TIME ZONE 'utc')::date)::text
FROM (SELECT to_regclass('realtime.messages') AS oid) named LEFT JOIN pg_class messages ON messages.oid = named.oid";

/// The rows of a table which are older than the messages are kept.
fn old_rows(table: &str) -> String {
    format!("FROM {table} WHERE inserted_at < (now() AT TIME ZONE 'utc') - interval '{KEPT} days'")
}

/// The day of a part by its name : `messages_2026_12_28`.
fn day_of(part: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(part.strip_prefix("messages_")?, "%Y_%m_%d").ok()
}

/// The statements which make the days which are missing and drop the old ones. Empty : nothing is to be done.
fn script(found: &Value) -> Option<String> {
    let parts: Vec<&str> = found["parts"].as_array()?.iter().filter_map(Value::as_str).collect();
    let today = NaiveDate::parse_from_str(found["today"].as_str()?, "%Y-%m-%d").ok()?;
    if found["split"] != true {
        return None;
    }
    let mut script = String::new();
    if let Some(every) = found["default"].as_str() {
        script = format!("DELETE {};\n", old_rows(every));
    } else {
        for day in (0..5).filter_map(|ahead| today.checked_sub_days(Days::new(1))?.checked_add_days(Days::new(ahead))) {
            let (name, next) = (day.format("messages_%Y_%m_%d").to_string(), day.succ_opt()?);
            if !parts.contains(&name.as_str()) {
                script.push_str(&format!(
                    "CREATE TABLE IF NOT EXISTS realtime.{name} PARTITION OF realtime.messages FOR VALUES FROM ('{day}') TO ('{next}');\nALTER TABLE realtime.{name} OWNER TO supabase_realtime_admin;\n"
                ));
            }
        }
    }
    let first = today.checked_sub_days(Days::new(KEPT))?;
    for old in parts.into_iter().filter(|part| day_of(part).is_some_and(|day| day < first)) {
        script.push_str(&format!("DROP TABLE IF EXISTS realtime.{old};\n"));
    }
    Some(script).filter(|script| !script.is_empty())
}

/// Makes the days which are missing, and lets what is older than three days go. Nothing in a database without Realtime's
/// schema.
///
/// # Errors
///
/// Why it could not be done : the user of the database may not, and its owner can not be asked.
pub(super) async fn tend(context: &Context) -> Result<(), String> {
    let found = context.read_json(LOOK, &[]).await.map_err(|error| error.to_string())?.unwrap_or_default();
    let Some(script) = script(&found) else { return Ok(()) };
    // (Old rows which go make old what is kept of this table alone. A script makes everything old which is kept of the database, as
    // it changes its tables.)
    let rows_went = match found["default"].as_str().filter(|_| script.lines().all(|line| line.starts_with("DELETE "))) {
        Some(every) => {
            let there_are = format!("SELECT to_json(EXISTS (SELECT 1 {}))::text", old_rows(every));
            if context.read_json(&there_are, &[]).await.ok().flatten() == Some(Value::Bool(false)) {
                return Ok(());
            }
            Some(context.sql(script.trim_end().trim_end_matches(';'), &[]).await)
        }
        None => None,
    };
    let done = match rows_went {
        Some(done) if !matches!(&done, Err(error) if error.code() == Some("42501")) => done.map(|_| ()),
        _ => context.script_as_owner(&script).await,
    };
    match done {
        // (Another process of the installation made them at the same moment.)
        Err(error) if matches!(error.code(), Some("42P07" | "23505" | "42710")) => Ok(()),
        done => done.map_err(|error| {
            format!(
                "{error}. Ask the owner of the database to run : {}",
                script.lines().filter(|line| line.starts_with("CREATE")).collect::<Vec<_>>().join(" ")
            )
        }),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn the_days_which_are_missing_are_made_and_the_old_ones_dropped() {
        // A database whose Realtime stopped on the 24th.
        let left = json!({
            "split": true, "default": null, "today": "2026-12-28",
            "parts": ["messages_2026_12_23", "messages_2026_12_24", "messages_2026_12_25", "messages_2026_12_26", "messages_2026_12_27"],
        });
        let made = script(&left).unwrap();
        for day in ["2026_12_28", "2026_12_29", "2026_12_30", "2026_12_31"] {
            assert!(
                made.contains(&format!("CREATE TABLE IF NOT EXISTS realtime.messages_{day} PARTITION OF")),
                "{made}"
            );
        }
        assert!(
            made.contains("FROM ('2026-12-31') TO ('2027-01-01')")
                && !made.contains("EXISTS realtime.messages_2026_12_27 ")
        );
        assert!(
            made.contains("DROP TABLE IF EXISTS realtime.messages_2026_12_24;")
                && !made.contains("DROP TABLE IF EXISTS realtime.messages_2026_12_25")
        );
        // One Supabase's Realtime serves : nothing is to be done.
        let served = json!({
            "split": true, "default": null, "today": "2026-12-28",
            "parts": ["messages_2026_12_27", "messages_2026_12_28", "messages_2026_12_29", "messages_2026_12_30", "messages_2026_12_31"],
        });
        assert_eq!(script(&served), None);
        // One the engine made : no day is made (its rows are in the table of every day), the old rows go.
        let own = json!({ "split": true, "default": "realtime.messages_default", "today": "2026-12-28", "parts": ["messages_default"] });
        assert_eq!(
            script(&own).unwrap(),
            "DELETE FROM realtime.messages_default WHERE inserted_at < (now() AT TIME ZONE 'utc') - interval '3 days';\n"
        );
        // A database without Realtime.
        assert_eq!(script(&json!({ "split": false, "default": null, "today": "2026-12-28", "parts": [] })), None);
    }
}
