//! The steps of Supabase's services : how the file of them is read, and all of them taken on a database of the tests' own. The
//! second kind needs a PostgreSQL of Supabase's image (`AM_TEST_SUPABASE_DB`).

use std::time::Duration;

use serde_json::json;

use super::*;
use crate::engine::postgres::{Pools, rows};

#[test]
fn the_file_names_every_step_once() {
    let steps = &READ.all;
    for (schema, least, ends) in
        [("auth", 78, "20261116120000"), ("storage", 84, "83"), ("realtime", 101, "20261208120000")]
    {
        let of: Vec<&Step> = steps.iter().filter(|step| step.schema == schema).collect();
        assert!(of.len() >= least, "{schema} : {}", of.len());
        assert!(of.iter().any(|step| step.id == ends), "{schema} : {ends}");
        let ids: BTreeSet<&str> = of.iter().map(|step| step.id.as_str()).collect();
        assert_eq!(ids.len(), of.len(), "{schema} : a step twice");
        for step in of {
            // Storage notes a name and a hash too.
            assert_eq!(
                step.named.as_ref().is_some_and(|(_, hash)| hash.len() == 40),
                schema == "storage",
                "{}",
                step.id
            );
            // Each is one transaction.
            let script = step.script.to_lowercase();
            for word in ["index concurrently", "\ncommit;", "\nbegin;"] {
                assert!(!script.contains(word), "{schema} {} : {word}", step.id);
            }
        }
    }
    assert_eq!(READ.about.iter().map(|(schema, _)| schema.as_str()).collect::<Vec<_>>(), ["storage"]);
}

#[test]
fn a_step_is_noted_first_as_its_owner() {
    let step = |named| Step { schema: "x".to_owned(), id: "7".to_owned(), named, script: "SELECT 1;".to_owned() };
    let script = script_of(&SERVICES[0], &step(None), "");
    assert!(script.starts_with("SET LOCAL ROLE supabase_auth_admin;\nSET LOCAL search_path TO auth;"), "{script}");
    let noted = script.find("INSERT INTO auth.schema_migrations (version) VALUES ('7');").expect("it is noted");
    assert!(noted < script.find("SELECT 1;").expect("the step"), "another process waits before it takes the step too");
    let named = Some(("it's one".to_owned(), "ab".to_owned()));
    let script = script_of(&SERVICES[1], &step(named), "SELECT set_config('storage.anon_role', 'anon', true);");
    assert!(
        script.contains(
            "INSERT INTO storage.migrations (id, name, hash) VALUES (7, 'it''s one', 'ab');\nSELECT set_config("
        ),
        "{script}"
    );
}

#[test]
fn a_database_without_a_history_is_left_alone() {
    let found = json!({ "auth": ["00", "20260101000000"], "storage": null, "realtime": [] });
    assert_eq!(known(&found, "auth").map(|known| known.len()), Some(2));
    assert_eq!(known(&found, "storage"), None);
    assert_eq!(known(&found, "realtime"), None, "a table nothing was ever noted in");
    assert_eq!(counted_again(&json!({ "third": "storage-schema" })), None);
    assert!(
        counted_again(&json!({ "third": "pathtoken-column" }))
            .is_some_and(|script| script.contains("(2, 'storage-schema', '"))
    );
}

/// Every step, from the first one on, in a new database : what the endpoints need is there, a second look finds nothing to do, and
/// two processes at once take each step once.
#[tokio::test]
async fn an_old_database_is_brought_up_to_date() {
    let Some(server) = crate::supabase::test_services::supabase_database() else { return };
    let name = format!("am_steps_{}", std::process::id());
    let pools = Pools::new(Duration::from_secs(600));
    let admin = pools.get(&server, "postgres", 1).expect("a connection string");
    let at = server.rfind('/').expect("a connection string with a database");
    let url = format!("{}/{name}", &server[..at]);
    for statement in [format!("DROP DATABASE IF EXISTS {name}"), format!("CREATE DATABASE {name}")] {
        rows(&admin, &statement, &[], false).await.unwrap_or_else(|thrown| panic!("{statement} : {thrown:?}"));
    }
    let folder = tempfile::tempdir().expect("a folder");
    let own = folder.path().join("api_maker");
    std::fs::create_dir_all(&own).expect("a folder");
    std::fs::write(
        own.join("config.toml"),
        format!("[project]\nname = \"{name}\"\n\n[db]\nurl = \"{url}\"\nmax_connections = 4\n"),
    )
    .expect("its settings");
    let context = Context::of_folder(&own, &|_| None).expect("a project");
    // What Supabase's image makes before its services start.
    let begun = "CREATE SCHEMA extensions; CREATE EXTENSION \"uuid-ossp\" SCHEMA extensions; CREATE EXTENSION pgcrypto SCHEMA extensions; \
        GRANT USAGE ON SCHEMA extensions TO PUBLIC; \
        CREATE SCHEMA auth AUTHORIZATION supabase_auth_admin; CREATE SCHEMA storage AUTHORIZATION supabase_storage_admin; \
        CREATE SCHEMA realtime AUTHORIZATION supabase_admin; \
        SET LOCAL ROLE supabase_auth_admin; CREATE TABLE auth.schema_migrations (version text PRIMARY KEY); \
        INSERT INTO auth.schema_migrations VALUES ('1'); \
        SET LOCAL ROLE supabase_storage_admin; CREATE TABLE storage.migrations (id integer PRIMARY KEY, name varchar(100) UNIQUE NOT NULL, \
        hash varchar(40) NOT NULL, executed_at timestamp DEFAULT current_timestamp); INSERT INTO storage.migrations VALUES (1000, 'none', ''); \
        SET LOCAL ROLE supabase_admin; CREATE TABLE realtime.schema_migrations (version bigint PRIMARY KEY, inserted_at timestamp(0)); \
        INSERT INTO realtime.schema_migrations VALUES (1); GRANT SELECT ON realtime.schema_migrations TO postgres; GRANT USAGE ON SCHEMA realtime TO postgres; \
        GRANT USAGE ON SCHEMA auth, storage TO postgres; GRANT SELECT ON auth.schema_migrations, storage.migrations TO postgres; \
        CREATE PUBLICATION supabase_realtime";
    context.script_as_owner(&begun.replace("; ", ";\n")).await.expect("the schemas");
    let (one, other) = tokio::join!(bring_up_to_date(&context), bring_up_to_date(&context));
    one.and(other).expect("the database answers");
    let says = async |sql: &str| {
        let said = context.sql(sql, &[]).await.unwrap_or_else(|error| panic!("{sql} : {error}"));
        said.rows.into_iter().next().and_then(|row| row.into_iter().next().flatten()).unwrap_or_default()
    };
    let histories = "SELECT (SELECT count(*) FROM auth.schema_migrations) || ' ' || (SELECT count(*) FROM storage.migrations) || ' ' || \
        (SELECT count(*) FROM realtime.schema_migrations)";
    let of = |schema: &str| READ.all.iter().filter(|step| step.schema == schema).count() + 1;
    let all = format!("{} {} {}", of("auth"), of("storage"), of("realtime"));
    assert_eq!(says(histories).await, all);
    // What a sign-in through a provider is kept in, and the tables of the newest endpoints.
    for (table, column) in [
        ("auth.flow_state", "invite_token"),
        ("auth.flow_state", "oauth_client_state_id"),
        ("auth.oauth_client_states", "code_verifier"),
        ("auth.custom_oauth_providers", "issuer"),
        ("auth.webauthn_credentials", "public_key"),
        ("auth.mfa_factors", "last_webauthn_challenge_data"),
        ("storage.objects", "user_metadata"),
        ("realtime.messages", "private"),
    ] {
        let there = format!(
            "SELECT count(*) FROM pg_attribute WHERE attrelid = to_regclass('{table}') AND attname = '{column}'"
        );
        assert_eq!(says(&there).await, "1", "{table}.{column}");
    }
    let owner = "SELECT string_agg(DISTINCT tableowner, ' ') FROM pg_tables WHERE schemaname = 'auth'";
    assert_eq!(says(owner).await, "supabase_auth_admin");
    // A history of an older Storage, which counts one less.
    let older = "DELETE FROM storage.migrations WHERE id = 2;\nUPDATE storage.migrations SET id = -id WHERE id > 2;\n\
        UPDATE storage.migrations SET id = -id - 1 WHERE id < -1;\n";
    context.script_as_owner(older).await.expect("an older history");
    assert_eq!(says("SELECT name FROM storage.migrations WHERE id = 2").await, "pathtoken-column");
    bring_up_to_date(&context).await.expect("the database answers");
    assert_eq!(says("SELECT name FROM storage.migrations WHERE id = 2").await, "storage-schema");
    assert_eq!(says(histories).await, all);
    drop(context);
    let gone = format!("DROP DATABASE IF EXISTS {name} WITH (FORCE)");
    rows(&admin, &gone, &[], false).await.expect("the database goes");
}
