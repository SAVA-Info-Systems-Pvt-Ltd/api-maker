//! Supabase Queues : pgmq, queues of messages kept in PostgreSQL, as Supabase offers them.
//!
//! - **Apps** reach the queues with supabase-js through the functions of the schema `pgmq_public`
//!   (`supabase.schema('pgmq_public').rpc('send', { queue_name, message })`) : calls of `/rest/v1/rpc` like any
//!   other, run as the caller's role, so the grants and the policies of a queue's table decide who sends and reads.
//!   `pgmq_public` is one of the exposed schemas (`[api] schemas`).
//! - **The panel** (page Queues) does what Supabase's dashboard does : turns pgmq on, exposes the queues to the API
//!   ([`EXPOSE`] : the same functions and grants as the dashboard makes, and `pgmq_public` added to `[api] schemas`
//!   of `config.toml`), makes and drops queues, sends, reads, archives and deletes messages. It works as the owner of
//!   the database.

use serde_json::{Value, json};

use super::{Context, SqlError};

/// The schema the functions of the queues are exposed in.
pub const SCHEMA: &str = "pgmq_public";

/// The functions of [`SCHEMA`].
pub const FUNCTIONS: [&str; 6] = ["send", "send_batch", "read", "pop", "archive", "delete"];

/// The most messages a page of the panel lists.
pub const MOST_MESSAGES: i64 = 100;

/// What exposes the queues to the API, as Supabase's dashboard does it : the functions of `pgmq_public` (the names of
/// their arguments are the ones supabase-js sends), their grants and those of pgmq to the roles of the API. Run as
/// the owner, more than once without harm.
pub const EXPOSE: &str = r#"
create schema if not exists pgmq_public;
grant usage on schema pgmq_public to postgres, anon, authenticated, service_role;

create or replace function pgmq_public.pop(queue_name text)
  returns setof pgmq.message_record language plpgsql set search_path = ''
as $$ begin return query select * from pgmq.pop(queue_name := queue_name); end; $$;
comment on function pgmq_public.pop(queue_name text) is 'Retrieves and locks the next message from the specified queue.';

create or replace function pgmq_public.send(queue_name text, message jsonb, sleep_seconds integer default 0)
  returns setof bigint language plpgsql set search_path = ''
as $$ begin return query select * from pgmq.send(queue_name := queue_name, msg := message, delay := sleep_seconds); end; $$;
comment on function pgmq_public.send(queue_name text, message jsonb, sleep_seconds integer) is 'Sends a message to the specified queue, optionally delaying its availability by a number of seconds.';

create or replace function pgmq_public.send_batch(queue_name text, messages jsonb[], sleep_seconds integer default 0)
  returns setof bigint language plpgsql set search_path = ''
as $$ begin return query select * from pgmq.send_batch(queue_name := queue_name, msgs := messages, delay := sleep_seconds); end; $$;
comment on function pgmq_public.send_batch(queue_name text, messages jsonb[], sleep_seconds integer) is 'Sends a batch of messages to the specified queue, optionally delaying their availability by a number of seconds.';

create or replace function pgmq_public.archive(queue_name text, message_id bigint)
  returns boolean language plpgsql set search_path = ''
as $$ begin return pgmq.archive(queue_name := queue_name, msg_id := message_id); end; $$;
comment on function pgmq_public.archive(queue_name text, message_id bigint) is 'Archives a message by moving it from the queue to a permanent archive.';

create or replace function pgmq_public.delete(queue_name text, message_id bigint)
  returns boolean language plpgsql set search_path = ''
as $$ begin return pgmq.delete(queue_name := queue_name, msg_id := message_id); end; $$;
comment on function pgmq_public.delete(queue_name text, message_id bigint) is 'Permanently deletes a message from the specified queue.';

create or replace function pgmq_public.read(queue_name text, sleep_seconds integer, n integer)
  returns setof pgmq.message_record language plpgsql set search_path = ''
as $$ begin return query select * from pgmq.read(queue_name := queue_name, vt := sleep_seconds, qty := n); end; $$;
comment on function pgmq_public.read(queue_name text, sleep_seconds integer, n integer) is 'Reads up to "n" messages from the specified queue with an optional "sleep_seconds" (visibility timeout).';

grant execute on function pgmq_public.pop(text), pgmq_public.send(text, jsonb, integer),
  pgmq_public.send_batch(text, jsonb[], integer), pgmq_public.archive(text, bigint),
  pgmq_public.delete(text, bigint), pgmq_public.read(text, integer, integer)
  to postgres, service_role, anon, authenticated;

do $$
declare
  found regprocedure;
begin
  -- Every form of the functions the wrappers call : their arguments change between the versions of pgmq.
  for found in select p.oid::regprocedure from pg_proc p
    where p.pronamespace = 'pgmq'::regnamespace and p.proname in ('pop', 'send', 'send_batch', 'archive', 'delete', 'read')
  loop
    execute format('grant execute on function %s to postgres, service_role, anon, authenticated', found);
  end loop;
end $$;

grant all privileges on all tables in schema pgmq to postgres, service_role;
alter default privileges in schema pgmq grant all privileges on tables to postgres, service_role;
grant usage on schema pgmq to postgres, anon, authenticated, service_role;
grant usage, select, update on all sequences in schema pgmq to anon, authenticated, service_role;
alter default privileges in schema pgmq grant usage, select, update on sequences to anon, authenticated, service_role;
"#;

/// What the changes of the page run first ([`expose`], [`create`], [`drop_queue`]) : a lock of their transaction, the
/// same for every process. Two of them at once (two panels, two processes) would change the same rights and tables at
/// the same moment : PostgreSQL refuses one (`tuple concurrently updated`, a deadlock). The second waits instead.
pub const DDL_LOCK: &str = "SELECT pg_advisory_xact_lock(hashtext('api-maker : pgmq'))";

/// What the list of the queues takes first : the same lock, shared. pgmq counts the messages of every queue in turn,
/// a drop takes the tables of its queue whole : side by side they wait for each other (a deadlock). Lists do not wait
/// for each other.
pub const LIST_LOCK: &str = "SELECT pg_advisory_xact_lock_shared(hashtext('api-maker : pgmq'))";

/// Why an action of the page Queues was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// What the person gave is wrong : in words.
    Asked(String),
    /// The database refused it, or did not answer.
    Database(String),
}

impl From<SqlError> for Refused {
    fn from(error: SqlError) -> Self {
        Self::Database(error.to_string())
    }
}

/// Whether a name is one of a queue : small letters, digits and `_`, fewer than 48 (pgmq's own limit), as the
/// dashboard takes them.
#[must_use]
pub fn name_ok(name: &str) -> bool {
    !name.is_empty()
        && name.len() < 48
        && name.chars().all(|letter| letter.is_ascii_lowercase() || letter.is_ascii_digit() || letter == '_')
}

fn checked(name: &str) -> Result<&str, Refused> {
    let name = name.trim();
    if name_ok(name) {
        Ok(name)
    } else {
        Err(Refused::Asked("A queue's name has small letters, digits and _ only, fewer than 48 of them.".to_owned()))
    }
}

/// The table of a queue (`q_<name>`), or of its archive (`a_<name>`), as SQL names it.
#[must_use]
pub fn table_of(name: &str, archive: bool) -> String {
    format!("pgmq.\"{}_{name}\"", if archive { "a" } else { "q" })
}

/// The statements which make a queue : `unlogged` for one which is not written to the log of the database (faster,
/// lost when the database stops badly), `rls` to turn row level security on for its tables, `signed_in` to let the
/// role `authenticated` use it (grants, and a policy when `rls`).
#[must_use]
pub fn creation(name: &str, unlogged: bool, rls: bool, signed_in: bool) -> Vec<String> {
    let (queue, archive) = (table_of(name, false), table_of(name, true));
    let mut statements = vec![format!("SELECT pgmq.{}('{name}')", if unlogged { "create_unlogged" } else { "create" })];
    if rls {
        statements.push(format!("ALTER TABLE {queue} ENABLE ROW LEVEL SECURITY"));
        statements.push(format!("ALTER TABLE {archive} ENABLE ROW LEVEL SECURITY"));
    }
    if signed_in {
        statements.push(format!("GRANT SELECT, INSERT, UPDATE, DELETE ON TABLE {queue} TO authenticated"));
        statements.push(format!("GRANT SELECT, INSERT ON TABLE {archive} TO authenticated"));
        if rls {
            for table in [&queue, &archive] {
                statements.push(format!(
                    "CREATE POLICY \"Signed-in users use the queue\" ON {table} FOR ALL TO authenticated USING (true) WITH CHECK (true)"
                ));
            }
        }
    }
    statements
}

/// What the page Queues shows : pgmq (installed, available), whether the queues are exposed to the API, and each
/// queue with its numbers.
///
/// # Errors
///
/// A database which does not answer.
pub async fn state(context: &Context) -> Result<Value, SqlError> {
    let found = context
        .sql_json(
            "SELECT json_build_object('installed', (SELECT extversion FROM pg_extension WHERE extname = 'pgmq'), \
             'available', (SELECT default_version FROM pg_available_extensions WHERE name = 'pgmq'), \
             'functions', (SELECT count(*) FROM pg_proc p JOIN pg_namespace n ON n.oid = p.pronamespace \
               WHERE n.nspname = 'pgmq_public' AND p.proname = ANY ($1::text[])))::text",
            &[Some(format!("{{{}}}", FUNCTIONS.join(",")))],
        )
        .await?
        .unwrap_or_default();
    let installed = found.get("installed").and_then(Value::as_str).is_some();
    let functions = found.get("functions").and_then(Value::as_i64).unwrap_or(0);
    let in_schemas = context.schemas().iter().any(|schema| schema == SCHEMA);
    let queues = if installed { listed(context).await? } else { json!([]) };
    Ok(json!({
        "installed": found.get("installed").cloned().unwrap_or(Value::Null),
        "available": found.get("available").cloned().unwrap_or(Value::Null),
        "functions": functions >= i64::try_from(FUNCTIONS.len()).unwrap_or(6),
        "inSchemas": in_schemas,
        "exposed": in_schemas && functions >= i64::try_from(FUNCTIONS.len()).unwrap_or(6),
        "schema": SCHEMA,
        "queues": queues,
    }))
}

/// Each queue with its numbers. pgmq counts the messages of every queue in turn : a queue dropped meanwhile (by
/// another person, another process) fails the count (`42P01`), and the list is read again.
async fn listed(context: &Context) -> Result<Value, SqlError> {
    let mut tries = 0;
    loop {
        tries += 1;
        let read = after_list_lock(
            context,
                "SELECT coalesce(json_agg(json_build_object('name', q.queue_name, 'partitioned', q.is_partitioned, \
                 'unlogged', q.is_unlogged, 'createdAt', q.created_at, 'length', (to_jsonb(m) ->> 'queue_length')::bigint, \
                 'total', (to_jsonb(m) ->> 'total_messages')::bigint, 'oldest', (to_jsonb(m) ->> 'oldest_msg_age_sec')::bigint, \
                 'newest', (to_jsonb(m) ->> 'newest_msg_age_sec')::bigint, 'rls', coalesce(c.relrowsecurity, false)) \
                 ORDER BY q.queue_name), '[]')::text \
                 FROM pgmq.list_queues() q LEFT JOIN pgmq.metrics_all() m ON m.queue_name = q.queue_name \
                 LEFT JOIN pg_class c ON c.oid = to_regclass(format('pgmq.%I', 'q_' || q.queue_name))",
        )
        .await;
        match read {
            Err(error) if error.code() == Some("42P01") && tries < 3 => {}
            read => return read.map(|found| found.unwrap_or_else(|| json!([]))),
        }
    }
}

/// Runs a statement after a lock ([`DDL_LOCK`], [`LIST_LOCK`]), in one transaction : the first column of its first
/// row.
async fn after_lock(
    context: &Context,
    lock: &str,
    sql: &str,
    values: &[Option<String>],
) -> Result<Option<String>, SqlError> {
    use crate::engine::postgres::{Failed, Transaction};
    let pool = context.pool().map_err(|error| SqlError::Unreachable(error.message))?;
    let mut transaction =
        Transaction::open(pool, "BEGIN").await.map_err(|thrown| SqlError::Unreachable(format!("{thrown:?}")))?;
    let statements: [(&str, &[Option<String>]); 2] = [(lock, &[]), (sql, values)];
    let rows = match transaction.run(&statements, true).await {
        Ok(rows) => rows,
        Err(Failed::Statement(_, error)) => return Err(SqlError::Server(error)),
        Err(Failed::Other(thrown)) => return Err(SqlError::Unreachable(format!("{thrown:?}"))),
    };
    Ok(rows.get(1).and_then(|found| found.rows.first()).and_then(|row| row.first().cloned().flatten()))
}

/// Runs a statement whose first column of its first row is a JSON text after [`LIST_LOCK`], in one transaction : that
/// value, `None` for none.
async fn after_list_lock(context: &Context, sql: &str) -> Result<Option<Value>, SqlError> {
    let Some(text) = after_lock(context, LIST_LOCK, sql, &[]).await? else {
        return Ok(None);
    };
    serde_json::from_str(&text)
        .map(Some)
        .map_err(|error| SqlError::Unreachable(format!("the answer is no JSON : {error}")))
}

/// Turns pgmq on.
///
/// # Errors
///
/// A database without pgmq, or which refused it.
pub async fn turn_on(context: &Context) -> Result<(), Refused> {
    // A `CREATE EXTENSION` which would find pgmq there is not run : Supabase's supautils runs pgmq's script at every
    // one, and it takes every table of the queues whole. A first one waits for the lists and the changes of the page.
    let installed = context
        .sql_json("SELECT to_json(EXISTS (SELECT 1 FROM pg_extension WHERE extname = 'pgmq'))::text", &[])
        .await?
        .and_then(|found| found.as_bool())
        .unwrap_or(false);
    if installed {
        return Ok(());
    }
    match context.sql_script(&format!("{DDL_LOCK};\nCREATE EXTENSION IF NOT EXISTS pgmq")).await {
        Err(error) if error.code() == Some("23505") => Ok(()),
        done => done.map_err(Refused::from),
    }
}

/// Exposes the queues to the API : [`EXPOSE`], `pgmq_public` added to the exposed schemas (and to `[api] schemas` of
/// `config.toml`), the schema cache read again.
///
/// # Errors
///
/// pgmq is off, the database refused the statements, or `config.toml` could not be written.
pub async fn expose(context: &Context) -> Result<(), Refused> {
    context.sql_script(&format!("{DDL_LOCK};\n{EXPOSE}")).await.map_err(Refused::from)?;
    if context.expose(SCHEMA) {
        let schemas: Vec<String> = context.schemas().as_ref().clone();
        super::config_file::write_keys(
            &context.folder,
            "api",
            &[("schemas", Some(super::config_file::Toml::Texts(schemas)))],
        )
        .map_err(|error| Refused::Database(format!("config.toml could not be written : {error}")))?;
    }
    context.reload_schema_cache().await.map_err(|error| Refused::Database(error.message))?;
    Ok(())
}

/// Makes a queue.
///
/// # Errors
///
/// A name which is none, a queue of that name, a database which refused it.
pub async fn create(context: &Context, name: &str, unlogged: bool, rls: bool, signed_in: bool) -> Result<(), Refused> {
    let name = checked(name)?;
    let exists = context
        .sql_json(
            "SELECT to_json(EXISTS (SELECT 1 FROM pgmq.list_queues() WHERE queue_name = $1::text))::text",
            &[Some(name.to_owned())],
        )
        .await?
        .and_then(|found| found.as_bool())
        .unwrap_or(false);
    if exists {
        return Err(Refused::Asked(format!("There is a queue {name} already.")));
    }
    let script = format!("{DDL_LOCK};\n{}", creation(name, unlogged, rls, signed_in).join(";\n"));
    context.sql_script(&script).await.map_err(Refused::from)
}

/// Drops a queue, its messages and its archive.
///
/// # Errors
///
/// A name which is none, a database which refused it.
pub async fn drop_queue(context: &Context, name: &str) -> Result<(), Refused> {
    let name = checked(name)?;
    context.sql_script(&format!("{DDL_LOCK};\nSELECT pgmq.drop_queue('{name}')")).await.map_err(Refused::from)
}

/// Removes every message of a queue : how many.
///
/// # Errors
///
/// A name which is none, a database which refused it.
pub async fn purge(context: &Context, name: &str) -> Result<i64, Refused> {
    let name = checked(name)?;
    // pgmq empties the table with TRUNCATE : a change of the table, as an expose's grants are. One waits for the other.
    let purged =
        after_lock(context, DDL_LOCK, "SELECT pgmq.purge_queue($1::text)::text", &[Some(name.to_owned())]).await?;
    Ok(purged.and_then(|text| text.parse().ok()).unwrap_or(0))
}

/// The messages of a queue, or of its archive, the newest first : [`MOST_MESSAGES`] at most, and how many there are.
///
/// # Errors
///
/// A name which is none, a database which refused it.
pub async fn messages(context: &Context, name: &str, archived: bool) -> Result<Value, Refused> {
    let name = checked(name)?;
    let table = table_of(name, archived);
    let found = context
        .sql_json(
            &format!(
                "SELECT json_build_object('total', (SELECT count(*) FROM {table}), 'messages', coalesce((SELECT json_agg(to_jsonb(m) ORDER BY m.msg_id DESC) \
                 FROM (SELECT * FROM {table} ORDER BY msg_id DESC LIMIT $1::bigint) m), '[]'))::text"
            ),
            &[Some(MOST_MESSAGES.to_string())],
        )
        .await?
        .unwrap_or_else(|| json!({ "total": 0, "messages": [] }));
    Ok(found)
}

/// Sends a message to a queue, seen after `delay` seconds : its id.
///
/// # Errors
///
/// A name which is none, a delay below 0, a database which refused it.
pub async fn send(context: &Context, name: &str, message: &Value, delay: i64) -> Result<i64, Refused> {
    let name = checked(name)?;
    if delay < 0 {
        return Err(Refused::Asked("The delay is 0 seconds or more.".to_owned()));
    }
    let rows = context
        .sql(
            "SELECT pgmq.send($1::text, $2::jsonb, $3::integer)::text",
            &[Some(name.to_owned()), Some(message.to_string()), Some(delay.to_string())],
        )
        .await?;
    rows.rows
        .first()
        .and_then(|row| row.first().cloned().flatten())
        .and_then(|text| text.parse().ok())
        .ok_or_else(|| Refused::Database("pgmq gave no id".to_owned()))
}

/// Deletes a message, or moves it to the archive : whether it was there.
///
/// # Errors
///
/// A name which is none, a database which refused it.
pub async fn settle(context: &Context, name: &str, id: i64, archive: bool) -> Result<bool, Refused> {
    let name = checked(name)?;
    let call = if archive { "archive" } else { "delete" };
    let rows = context
        .sql(&format!("SELECT pgmq.{call}($1::text, $2::bigint)::text"), &[Some(name.to_owned()), Some(id.to_string())])
        .await?;
    Ok(rows.rows.first().and_then(|row| row.first().cloned().flatten()).as_deref() == Some("true"))
}

#[cfg(test)]
#[path = "queues_tests.rs"]
mod tests;
