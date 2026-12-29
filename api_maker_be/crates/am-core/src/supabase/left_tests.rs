//! How the scripts of a project run (its migrations, its roles, its start scripts), and that what they and its functions leave on
//! a connection of the pool goes before anybody else gets that : on a database of its own on a scratch server
//! (`AM_TEST_POSTGRESQL`). The pool has one connection, so everybody gets the same one.

use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};

use super::{Asked, Context, importer, migrations};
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
        let server = crate::supabase::test_services::postgresql()?;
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

/// What Supabase's command line takes in a migration, each of them seen there (3.6, 29 Dec 2026).
#[tokio::test]
async fn a_statement_which_stands_in_no_transaction_runs_between_two() {
    let Some(database) = Database::open("alone").await else { return };
    let at_first = database.says(SETTINGS).await;
    database.writes(&[
        (
            "supabase/migrations/20260101000000_index.sql",
            "SET search_path = public;\nCREATE TABLE one (id int PRIMARY KEY, note text);\nCREATE INDEX CONCURRENTLY one_note ON one (note);\n\
             INSERT INTO one VALUES (1, 'a;b');\nVACUUM one;\n-- the end",
        ),
        ("supabase/migrations/20260102000000_first.sql", "create index concurrently one_id on public.one (id);"),
        (
            "supabase/migrations/20260103000000_atomic.sql",
            "create function public.next(a int) returns int language sql\nbegin atomic\n  select case when a > 1 then a + 1 else 2 end;\nend;\n\
             create rule twice as on insert to public.one do also (select 1; select 2);",
        ),
        (
            "supabase/migrations/20260104000000_own.sql",
            "begin;\ninsert into public.one values (2, public.next(5)::text);\ncommit;\ninsert into public.one values (3, 'c');",
        ),
    ]);
    let done = importer::migration_up(&database.context).await.expect("the migrations");
    assert_eq!(done.len(), 4);
    assert_eq!(database.says("SELECT string_agg(id || note, ' ' ORDER BY id) FROM public.one").await, "1a;b 26 3c");
    let indexes = "SELECT string_agg(indexrelid::regclass::text, ' ' ORDER BY indexrelid::regclass::text) FROM pg_index WHERE indrelid = 'public.one'::regclass AND indisvalid";
    assert_eq!(database.says(indexes).await, "one_id one_note one_pkey");
    let history = "SELECT string_agg(version || ' ' || name || ' ' || cardinality(statements), ', ' ORDER BY version) FROM supabase_migrations.schema_migrations";
    assert_eq!(
        database.says(history).await,
        "20260101000000 index 6, 20260102000000 first 1, 20260103000000 atomic 2, 20260104000000 own 4"
    );
    assert_eq!(database.says(SETTINGS).await, at_first, "the settings of the script are its own");

    // One which fails : what stands before the index is committed, what comes after it is taken back, and the history knows nothing.
    database.writes(&[(
        "supabase/migrations/20260105000000_fails.sql",
        "create table public.stays (id int);\ncreate index concurrently stays_id on public.stays (id);\ncreate table public.goes (id int);\nselect 1/0;",
    )]);
    let said = importer::migration_up(&database.context).await.expect_err("it fails");
    assert_eq!(said, "statement 4 of 20260105000000_fails.sql : division by zero (22012)");
    assert_eq!(
        database
            .says("SELECT to_regclass('public.stays') || ' ' || coalesce(to_regclass('public.goes')::text, '-')")
            .await,
        "stays -"
    );
    assert_eq!(database.says(history).await.matches("fails").count(), 0);
    assert_eq!(database.says(SETTINGS).await, at_first);
    database.clear().await;
}

#[tokio::test]
async fn the_history_of_the_migrations_is_written_right() {
    let Some(database) = Database::open("history").await else { return };
    let context = &database.context;
    assert_eq!(migrations::history(context).await, Ok(vec![]), "a database with no history");
    let one = "-- the first\ncreate table public.one (id int);\ninsert into public.one values (1);\n";
    database.writes(&[
        ("supabase/migrations/20260101000000_one.sql", one),
        ("supabase/migrations/20260102000000_two.sql", "create table public.two (id int);"),
    ]);
    // The history of an older command line : the versions alone.
    database.context.sql_script("create schema supabase_migrations; create table supabase_migrations.schema_migrations (version text not null primary key); insert into supabase_migrations.schema_migrations values ('20250101000000');").await.unwrap();
    assert_eq!(
        migrations::history(context).await.unwrap(),
        [migrations::Applied { version: "20250101000000".to_owned(), name: None, statements: None }]
    );
    let compared =
        migrations::compare(migrations::files(&context.folder), &migrations::applied(context).await.unwrap());
    assert_eq!((compared.pending.len(), compared.earlier.len()), (2, 0));
    assert_eq!(compared.without_file, ["20250101000000"]);
    // The database has the first one already (somebody ran it by hand) : noted, not run.
    let named = |versions: &[&str]| versions.iter().map(|version| (*version).to_owned()).collect::<Vec<_>>();
    migrations::repair(context, &named(&["20250101000000"]), false).await.unwrap();
    migrations::repair(context, &named(&["20260101000000"]), true).await.unwrap();
    assert_eq!(database.says("SELECT coalesce(to_regclass('public.one')::text, '-')").await, "-", "nothing ran");
    let history = migrations::history(context).await.unwrap();
    assert_eq!(history.len(), 1);
    assert_eq!(migrations::written_again(&history[0]), ("20260101000000_one.sql".to_owned(), one.to_owned()));
    assert_eq!(importer::migration_up(context).await.unwrap(), ["20260102000000"]);
    // What can not be right changes nothing.
    for (versions, said) in [
        (["2026-01"], "failed to parse 2026-01: invalid version number"),
        (["20260109000000"], "supabase/migrations/20260109000000_*.sql : no such file"),
    ] {
        assert_eq!(migrations::repair(context, &named(&versions), true).await, Err(said.to_owned()));
    }
    // The whole history : out, then as the files are.
    migrations::repair(context, &[], false).await.unwrap();
    assert_eq!(migrations::applied(context).await.unwrap(), Vec::<String>::new());
    migrations::repair(context, &[], true).await.unwrap();
    assert_eq!(migrations::applied(context).await.unwrap(), ["20260101000000", "20260102000000"]);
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
