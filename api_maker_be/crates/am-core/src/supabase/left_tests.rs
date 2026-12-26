//! What the scripts of a project (its migrations, its roles, its start scripts) and its functions leave on a connection of the
//! pool goes before anybody else gets that : on a database of its own on a scratch server (`AM_TEST_POSTGRESQL`), else the tests
//! do nothing. The pool has one connection, so everybody gets the same one.

use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};

use super::{Asked, Context, importer};
use crate::engine::postgres::{Pool, Pools, rows};

struct Database {
    admin: Arc<Pool>,
    name: String,
    folder: tempfile::TempDir,
    context: Context,
}

impl Database {
    /// `None` : there is no scratch server.
    async fn open(test: &str) -> Option<Self> {
        let server = std::env::var("AM_TEST_POSTGRESQL").ok()?;
        let name = format!("am_left_{test}_{}", std::process::id());
        let admin = Pools::new(Duration::from_secs(600)).get(&server, "postgres", 1).expect("a connection string");
        for statement in [format!("DROP DATABASE IF EXISTS {name}"), format!("CREATE DATABASE {name}")] {
            rows(&admin, &statement, &[], false).await.unwrap_or_else(|thrown| panic!("{statement} : {thrown:?}"));
        }
        // (The roles of the API are the ones of the whole server.)
        for role in ["anon", "authenticated", "service_role"] {
            // Another test may make the same role at this moment.
            let makes = format!(
                "DO $$ BEGIN IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = '{role}') THEN CREATE ROLE {role} NOLOGIN; END IF; EXCEPTION WHEN duplicate_object OR unique_violation THEN NULL; END $$"
            );
            rows(&admin, &makes, &[], false).await.expect("a role");
        }
        let folder = tempfile::tempdir().expect("a folder");
        let own = folder.path().join("api_maker");
        std::fs::create_dir_all(own.join("migrations")).expect("a folder");
        let at = server.rfind('/').expect("a connection string with a database");
        let url = format!("{}/{name}", &server[..at]);
        let settings = format!(
            "[project]\nname = \"{name}\"\n\n[api]\nschemas = [\"public\"]\n\n[db]\nurl = \"{url}\"\nmax_connections = 1\n"
        );
        std::fs::write(own.join("config.toml"), settings).expect("its settings");
        let context = Context::of_folder(&own, &|_| None).expect("a project");
        Some(Self { admin, name, folder, context })
    }

    /// Files of the project, by their paths in its folder.
    fn writes(&self, files: &[(&str, &str)]) {
        for (path, text) in files {
            let path = self.folder.path().join(path);
            std::fs::create_dir_all(path.parent().expect("a folder")).expect("a folder");
            std::fs::write(path, text).expect("a file");
        }
    }

    /// The first value of a statement of API Maker.
    async fn says(&self, sql: &str) -> String {
        let said = self.context.sql(sql, &[]).await.unwrap_or_else(|error| panic!("{sql} : {error}"));
        said.rows.into_iter().next().and_then(|row| row.into_iter().next().flatten()).unwrap_or_default()
    }

    /// Calls a function over `/rest/v1`.
    async fn rpc(&self, function: &str, arguments: &Value) -> (u16, Value) {
        let key = self.context.keys.anon_key.clone();
        let asked = Asked {
            method: "POST".to_owned(),
            path: format!("/rest/v1/rpc/{function}"),
            query: String::new(),
            headers: vec![
                ("apikey".to_owned(), key.clone()),
                ("authorization".to_owned(), format!("Bearer {key}")),
                ("content-type".to_owned(), "application/json".to_owned()),
            ],
            body: bytes::Bytes::from(arguments.to_string()),
            remote: std::net::IpAddr::from([127, 0, 0, 1]),
        };
        let reply = super::rest::handle(&self.context, &asked, chrono::Utc::now().timestamp()).await;
        (reply.status, serde_json::from_slice(&reply.body).unwrap_or(Value::Null))
    }

    async fn clear(self) {
        let Self { admin, name, folder, context } = self;
        drop(context);
        drop(folder);
        // (Its connections say goodbye in the background.)
        for _ in 0..50 {
            if rows(&admin, &format!("DROP DATABASE IF EXISTS {name}"), &[], false).await.is_ok() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("{name} is still used");
    }
}

/// The first line of every dump of `pg_dump`, and what else a script can leave.
const SETTINGS: &str = "SELECT current_setting('search_path') || ' ' || current_setting('statement_timeout') || ' ' || current_setting('row_security') || ' ' || coalesce(current_setting('app.tenant', true), '') || ' ' || current_user || ' ' || (SELECT count(*) FROM pg_locks WHERE locktype = 'advisory' AND pid = pg_backend_pid())";

#[tokio::test]
async fn a_migration_leaves_nothing_for_the_next_one() {
    let Some(database) = Database::open("migration").await else { return };
    let at_first = database.says(SETTINGS).await;
    database.writes(&[
        (
            "api_maker/migrations/20240101000000_dump.sql",
            "SELECT pg_catalog.set_config('search_path', '', false);\nSET statement_timeout = 0;\nSET row_security = off;\n\
             CREATE TABLE public.one (n int);\nSELECT pg_advisory_lock(471100);\nCREATE TEMP TABLE two (n int);",
        ),
        (
            "api_maker/migrations/20240102000000_by_name.sql",
            "CREATE TABLE two (n int);\nINSERT INTO one VALUES (1);\nSET statement_timeout = '1min';\nSET ROLE anon;\nRESET ROLE;",
        ),
        // What is left by functions a migration made itself, and by ones an earlier one made.
        (
            "api_maker/migrations/20240103000000_functions.sql",
            "CREATE FUNCTION public.goes_away() RETURNS void LANGUAGE plpgsql AS $$ BEGIN PERFORM set_config('search_path', '', false); PERFORM set_config('app.tenant', '7', false); END $$;\n\
             CREATE FUNCTION public.calls_it() RETURNS void LANGUAGE sql AS $$ SELECT public.goes_away() $$;\nSELECT public.calls_it();",
        ),
        ("api_maker/migrations/20240104000000_by_name.sql", "CREATE TABLE three (n int);\nSELECT calls_it();"),
        ("api_maker/migrations/20240105000000_by_name.sql", "INSERT INTO three VALUES (1);"),
    ]);
    let done = importer::migration_up(&database.context).await.expect("every migration finds its tables");
    assert_eq!(done.len(), 5);
    assert_eq!(database.says(SETTINGS).await, at_first);
    let tables = "SELECT string_agg(schemaname || '.' || tablename, ' ' ORDER BY tablename) FROM pg_tables WHERE tablename IN ('one', 'two', 'three')";
    assert_eq!(database.says(tables).await, "public.one public.three public.two");
    database.clear().await;
}

#[tokio::test]
async fn a_script_of_a_project_leaves_nothing_for_whoever_comes_next() {
    let Some(database) = Database::open("script").await else { return };
    let at_first = database.says(SETTINGS).await;
    let leaves = "SET search_path TO nowhere;\nSET app.tenant = '7';\nSET ROLE anon;";
    database.writes(&[("supabase/roles.sql", leaves)]);
    importer::prepare(&database.context).await.expect("the roles");
    assert_eq!(database.says(SETTINGS).await, at_first, "supabase/roles.sql");
    database.context.sql_script(leaves).await.expect("a script");
    assert_eq!(database.says(SETTINGS).await, at_first, "a script of the panel");
    // One which fails is undone, and what holds beyond that goes as well.
    let fails = format!("{leaves}\nRESET ROLE;\nSELECT pg_advisory_lock(471100);\nSELECT 1 / 0;");
    database.context.sql_script(&fails).await.expect_err("it fails");
    assert_eq!(database.says(SETTINGS).await, at_first, "a script which fails");
    database.clear().await;
}

/// `supabase.rpc('goes_to', { tenant: '7' })` : what the function sets for its session is nobody else's.
#[tokio::test]
async fn a_function_called_over_the_api_leaves_nothing_for_the_next_caller() {
    let Some(database) = Database::open("rpc").await else { return };
    let makes = "CREATE FUNCTION public.goes_to(tenant text) RETURNS text LANGUAGE sql AS $$ SELECT set_config('app.tenant', $1, false) $$;
        CREATE FUNCTION public.calls_it(tenant text) RETURNS text LANGUAGE plpgsql AS $$ BEGIN RETURN public.goes_to(tenant); END $$;
        CREATE FUNCTION public.is_of() RETURNS text LANGUAGE sql STABLE AS $$ SELECT coalesce(current_setting('app.tenant', true), '') $$;
        CREATE TABLE public.guarded (name text);
        CREATE FUNCTION public.notes_it() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN PERFORM public.goes_to(NEW.name); RETURN NEW; END $$;
        CREATE TRIGGER notes BEFORE INSERT ON public.guarded FOR EACH ROW EXECUTE FUNCTION public.notes_it();
        CREATE FUNCTION public.writes(name text) RETURNS text LANGUAGE sql AS $$ INSERT INTO public.guarded VALUES ($1) RETURNING name $$;
        GRANT USAGE ON SCHEMA public TO anon;
        GRANT EXECUTE ON ALL FUNCTIONS IN SCHEMA public TO anon;
        GRANT INSERT, SELECT ON public.guarded TO anon;";
    database.context.sql_script(makes).await.expect("the functions");
    assert_eq!(database.rpc("is_of", &json!({})).await, (200, json!("")));
    for (function, arguments) in [
        ("goes_to", json!({ "tenant": "7" })),
        ("calls_it", json!({ "tenant": "7" })),
        ("writes", json!({ "name": "7" })),
    ] {
        for round in 0..2 {
            assert_eq!(database.rpc(function, &arguments).await, (200, json!("7")), "{function}, {round}");
            assert_eq!(database.rpc("is_of", &json!({})).await, (200, json!("")), "{function}, {round}");
            assert_eq!(database.says("SELECT current_setting('app.tenant', true)").await, "", "{function}, {round}");
        }
    }
    database.clear().await;
}
