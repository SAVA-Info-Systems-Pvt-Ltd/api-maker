//! The schemas of Supabase's services (`auth`, `storage`, `realtime`), as new as the endpoints of the engine need them. Each of
//! Supabase's services brings its own up to date when it starts. A database which was copied from an older Supabase, and which the
//! engine alone serves since, stayed as it was : a sign-in through a provider then missed the columns a newer Auth keeps it in.
//!
//! So the engine takes the steps which are missing, in the services' place : the statements of Supabase's own migrations
//! (`machine/service_steps.sql`, which `tools/supabase_compat/migrations.mjs` takes from the services themselves), each as the user
//! of its service and noted in the history of its service. Supabase's services find such a database as if they had served it.

use std::collections::BTreeSet;
use std::sync::LazyLock;

use am_packed::{Packed, packed};
use serde_json::Value;

use super::{Context, SqlError};

static STEPS: Packed = packed!("src/supabase/machine/service_steps.sql");

/// A service : its schema, the user who owns it, where its statements look for names.
struct Service {
    schema: &'static str,
    owner: &'static str,
    search_path: &'static str,
}

const SERVICES: [Service; 3] = [
    Service { schema: "auth", owner: "supabase_auth_admin", search_path: "auth" },
    Service { schema: "storage", owner: "supabase_storage_admin", search_path: "storage, public, extensions" },
    Service { schema: "realtime", owner: "supabase_admin", search_path: "public, auth, extensions" },
];

/// A step of a service.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Step {
    schema: String,
    /// What its history calls it : the version, for Storage its number.
    id: String,
    /// Its name and its hash, which Storage notes too.
    named: Option<(String, String)>,
    script: String,
}

/// Every step, in its order, and what each step of a schema is told first.
#[derive(Debug, Default)]
struct Steps {
    all: Vec<Step>,
    about: Vec<(String, String)>,
}

static READ: LazyLock<Steps> = LazyLock::new(|| read(&STEPS.text()));

/// The steps of the file : `-- >>> <schema> <id> [<name> <hash>]` starts one, `about` what each one of a schema is told.
fn read(text: &str) -> Steps {
    let mut steps = Steps::default();
    for part in text.split("\n-- >>> ").skip(1) {
        let (head, script) = part.split_once('\n').unwrap_or((part, ""));
        let mut words = head.split(' ').map(str::to_owned);
        let (Some(schema), Some(id)) = (words.next(), words.next()) else { continue };
        let script = script.trim().to_owned();
        if id == "about" {
            steps.about.push((schema, script));
        } else {
            steps.all.push(Step { schema, id, named: words.next().zip(words.next()), script });
        }
    }
    steps
}

/// The script of a step, for one transaction. It is noted first : another process which takes it at the same moment waits
/// there, and finds it taken.
fn script_of(service: &Service, step: &Step, about: &str) -> String {
    let Service { schema, owner, search_path } = service;
    let quoted = |text: &str| format!("'{}'", text.replace('\'', "''"));
    let noted = match &step.named {
        Some((name, hash)) => {
            format!(
                "INSERT INTO {schema}.migrations (id, name, hash) VALUES ({}, {}, {})",
                step.id,
                quoted(name),
                quoted(hash)
            )
        }
        None => format!("INSERT INTO {schema}.schema_migrations (version) VALUES ({})", quoted(&step.id)),
    };
    format!(
        "SET LOCAL ROLE {owner};\nSET LOCAL search_path TO {search_path};\nSET LOCAL statement_timeout TO 0;\n{noted};\n{about}\n{}\n",
        step.script
    )
}

/// Storage put a step before one it had taken already, once (`storage-schema`, its third) : a history from before counts one less
/// from there on. The script which counts it as Storage does since ; `None` : it is counted so.
fn counted_again(found: &Value) -> Option<String> {
    if found["third"] != "pathtoken-column" {
        return None;
    }
    let step = READ.all.iter().find(|step| step.schema == "storage" && step.id == "2")?;
    let (name, hash) = step.named.as_ref()?;
    Some(format!(
        "UPDATE storage.migrations SET id = -(id + 1) WHERE id >= 2;\nUPDATE storage.migrations SET id = -id WHERE id < 0;\n\
         INSERT INTO storage.migrations (id, name, hash) VALUES (2, '{name}', '{hash}');\n"
    ))
}

/// The steps the histories of a database know. `None` : it has no history of that schema.
fn known(found: &Value, schema: &str) -> Option<BTreeSet<String>> {
    let ids = found[schema].as_array()?;
    let ids: BTreeSet<String> = ids.iter().filter_map(Value::as_str).map(str::to_owned).collect();
    (!ids.is_empty()).then_some(ids)
}

/// What the histories say. A schema whose history the user may not read, or which has none, is left as it is.
async fn histories(context: &Context) -> Result<Value, SqlError> {
    let tables = "SELECT json_build_object(\
        'auth', coalesce(has_table_privilege(to_regclass('auth.schema_migrations'), 'SELECT'), false), \
        'storage', coalesce(has_table_privilege(to_regclass('storage.migrations'), 'SELECT'), false), \
        'realtime', coalesce(has_table_privilege(to_regclass('realtime.schema_migrations'), 'SELECT'), false))::text";
    let there = context.sql_json(tables, &[]).await?.unwrap_or_default();
    let of = |schema: &str| match (there[schema] == true, schema) {
        (false, _) => "NULL::json".to_owned(),
        (true, "storage") => "(SELECT json_agg(id::text) FROM storage.migrations)".to_owned(),
        (true, schema) => format!("(SELECT json_agg(version::text) FROM {schema}.schema_migrations)"),
    };
    let mut read: Vec<String> =
        SERVICES.iter().map(|service| format!("'{}', {}", service.schema, of(service.schema))).collect();
    if there["storage"] == true {
        read.push("'third', (SELECT name FROM storage.migrations WHERE id = 2)".to_owned());
    }
    Ok(context
        .sql_json(&format!("SELECT json_build_object({})::text", read.join(", ")), &[])
        .await?
        .unwrap_or_default())
}

/// Whether what a step was refused for is that another process took it meanwhile.
fn is_taken(error: &SqlError) -> bool {
    error.code() == Some("23505")
}

/// Takes the steps the database lacks.
///
/// # Errors
///
/// When the database does not answer. (What it refuses is told in the log : the endpoints work on what there is.)
pub(super) async fn bring_up_to_date(context: &Context) -> Result<(), SqlError> {
    let mut found = histories(context).await?;
    if let Some(script) = counted_again(&found) {
        match context.script_as_owner(&script).await {
            Ok(()) => {}
            Err(error @ SqlError::Unreachable(_)) => return Err(error),
            // (Another process did it, or nobody may.)
            Err(error) => tracing::warn!(%error, "the history of the schema storage could not be counted again"),
        }
        found = histories(context).await?;
    }
    for service in &SERVICES {
        let Some(known) = known(&found, service.schema) else { continue };
        let about = READ.about.iter().find(|(schema, _)| schema == service.schema).map_or("", |(_, about)| about);
        let missing: Vec<&Step> =
            READ.all.iter().filter(|step| step.schema == service.schema && !known.contains(&step.id)).collect();
        let mut taken = 0;
        for step in &missing {
            match context.script_as_owner(&script_of(service, step, about)).await {
                Ok(()) => taken += 1,
                Err(error) if is_taken(&error) => {}
                Err(error @ SqlError::Unreachable(_)) => return Err(error),
                Err(error) => {
                    tracing::warn!(
                        %error,
                        step = step.id,
                        missing = missing.len() - taken,
                        "the schema {} of the database is older than the endpoints, and could not be brought up to date",
                        service.schema
                    );
                    break;
                }
            }
        }
        if taken > 0 {
            tracing::info!(steps = taken, "the schema {} of the database was brought up to date", service.schema);
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "service_schemas_tests.rs"]
mod tests;
