//! A new database of a project, as the settings of its Supabase project want it before and after its migrations
//! (`[api] auto_expose_new_tables`, `[db.vault]`, `supabase/roles.sql`, `[db.seed]`) : on a PostgreSQL of Supabase's own
//! image, in a container of the test's own. Needs `AM_TEST_DOCKER=1` and the image on the machine ([`super::test_services`]).

use std::process::Command;
use std::time::Duration;

use am_supabase::config::SUPABASE_POSTGRES_IMAGE;

use super::*;

/// The password of the database of the test.
const PASSWORD: &str = "Fresh4711";

/// A PostgreSQL of Supabase of a test's own : its container, removed with it.
struct Database {
    name: String,
    port: u16,
}

impl Drop for Database {
    fn drop(&mut self) {
        let _ = docker(&["rm", "-f", "-v", &self.name]);
    }
}

/// Runs `docker` : what it printed, or why it failed.
fn docker(args: &[&str]) -> Result<String, String> {
    let ran = Command::new("docker").args(args).output().map_err(|error| error.to_string())?;
    let said = |bytes: &[u8]| String::from_utf8_lossy(bytes).trim_matches('\n').to_owned();
    if ran.status.success() { Ok(said(&ran.stdout)) } else { Err(said(&ran.stderr)) }
}

impl Database {
    /// Starts the container : `None` without `AM_TEST_DOCKER=1` or without the image.
    async fn start() -> Option<Self> {
        if !std::env::var("AM_TEST_DOCKER").is_ok_and(|value| value == "1")
            || docker(&["image", "inspect", SUPABASE_POSTGRES_IMAGE]).is_err()
        {
            test_services::left_out(&format!(
                "AM_TEST_DOCKER=1 is not set, or the image {SUPABASE_POSTGRES_IMAGE} is not here"
            ));
            return None;
        }
        let free = std::net::TcpListener::bind("127.0.0.1:0").expect("a free port");
        let port = free.local_addr().expect("its address").port();
        drop(free);
        let made = Self { name: format!("am-test-fresh-{}", uuid::Uuid::new_v4().simple()), port };
        let published = format!("127.0.0.1:{port}:5432");
        let password = format!("POSTGRES_PASSWORD={PASSWORD}");
        docker(&["run", "-d", "--name", &made.name, "-p", &published, "-e", &password, SUPABASE_POSTGRES_IMAGE])
            .expect("the container");
        // The image runs its scripts on a server which listens on no port : the event trigger of its last one says
        // they are done.
        let ready = "select 1 from pg_event_trigger where evtname = 'pgrst_drop_watch'";
        for _ in 0..240 {
            if made.psql("supabase_admin", ready).is_ok_and(|said| said == "1") {
                return Some(made);
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        panic!("the database did not start : {:?}", docker(&["logs", "--tail", "20", &made.name]));
    }

    /// Runs statements as a user : what they printed, or the first error.
    fn psql(&self, user: &str, sql: &str) -> Result<String, String> {
        let password = format!("PGPASSWORD={PASSWORD}");
        docker(&[
            "exec",
            "-e",
            &password,
            &self.name,
            "psql",
            "-X",
            "-A",
            "-t",
            "-q",
            "-h",
            "127.0.0.1",
            "-v",
            "ON_ERROR_STOP=1",
            "-U",
            user,
            "-d",
            "postgres",
            "-c",
            sql,
        ])
    }

    /// What a statement says to a role of the API : its answer, or the first line of its error.
    fn as_role(&self, role: &str, sql: &str) -> String {
        let said = self.psql("supabase_admin", &format!("set role {role}; {sql}"));
        said.unwrap_or_else(|error| error.lines().next().unwrap_or_default().to_owned())
    }

    /// The default privileges of `postgres` in `public`, a line each : `r|postgres|{…}`.
    fn defaults_of_postgres(&self) -> Vec<String> {
        let sql = "select d.defaclobjtype::text || '|' || d.defaclrole::regrole::text || '|' || d.defaclacl::text from pg_default_acl d \
                   where d.defaclnamespace = 'public'::regnamespace and d.defaclrole = 'postgres'::regrole order by d.defaclobjtype::text collate \"C\"";
        self.psql("supabase_admin", sql).expect("the default privileges").lines().map(str::to_owned).collect()
    }
}

/// An app whose settings are `config` and whose `supabase/` has these files, its project on the database.
fn app(database: &Database, config: &str, files: &[(&str, &str)]) -> tempfile::TempDir {
    let app = tempfile::tempdir().unwrap();
    let own = format!(
        "[project]\nname = \"fresh\"\n\n[db]\nurl = \"postgresql://postgres:{PASSWORD}@127.0.0.1:{}/postgres\"\n",
        database.port
    );
    for (path, text) in [("api_maker/config.toml", own.as_str()), ("supabase/config.toml", config)].iter().chain(files)
    {
        let path = app.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    app
}

/// The context of the app, with these variables.
fn context(app: &tempfile::TempDir, variables: &[(&str, &str)]) -> Context {
    let variables: Vec<(String, String)> =
        variables.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect();
    let env = |name: &str| variables.iter().find(|(known, _)| known == name).map(|(_, value)| value.clone());
    Context::of_folder(&app.path().join("api_maker"), &env).unwrap()
}

/// What the tables of the test hold, as `supabase_admin` reads them.
fn rows(database: &Database) -> String {
    let sql = "select (select string_agg(id::text, ',' order by id) from public.closed) || ' ; ' \
               || (select string_agg(note, ',' order by id) from public.opened)";
    database.psql("supabase_admin", sql).unwrap_or_else(|error| error)
}

/// The migration of the test : a table nobody opened, one opened to `anon`, a function, a sequence.
const MIGRATION: &str = "create table public.closed (id int primary key);
create table public.opened (id int primary key, note text);
grant select on public.opened to anon;
create function public.who() returns text language sql as $$ select current_user::text $$;
create sequence public.counter;";

#[tokio::test]
async fn a_new_database_is_made_as_the_settings_of_the_supabase_project_say() {
    let Some(database) = Database::start().await else { return };
    let files = [
        ("supabase/migrations/20260101000000_tables.sql", MIGRATION),
        ("supabase/roles.sql", "create role fresh_reader nologin;"),
        (
            "supabase/seeds/01_rows.sql",
            "insert into public.closed values (1);\ninsert into public.opened values (1, 'one');",
        ),
        ("supabase/seed.sql", "insert into public.opened values (2, 'two');"),
    ];
    let open_defaults = database.defaults_of_postgres();
    assert!(
        open_defaults.iter().any(|line| line.starts_with("r|postgres|") && line.contains("anon=arwdDxtm")),
        "{open_defaults:?}"
    );

    // The defaults : nothing happens before the migrations, and a seed which is off does not run.
    let without_roles: Vec<(&str, &str)> =
        files.iter().copied().filter(|(path, _)| *path != "supabase/roles.sql").collect();
    let off = app(&database, "project_id = \"fresh\"\n\n[db.seed]\nenabled = false\n", &without_roles);
    let plain = context(&off, &[]);
    assert_eq!(importer::prepare(&plain).await.unwrap(), Vec::<String>::new());
    assert_eq!(database.defaults_of_postgres(), open_defaults, "nothing is changed when the settings say nothing");
    assert_eq!(importer::seed(&plain).await.unwrap(), importer::Seeded::default());
    assert!(
        database.psql("supabase_admin", "select to_regclass('supabase_migrations.seed_files')").unwrap().is_empty()
    );

    // The settings of the test : what a new database gets before and after its migrations.
    let config = "project_id = \"fresh\"\n\n[api]\nauto_expose_new_tables = false\n\n[db.vault]\napi_key = \"env(FRESH_API_KEY)\"\nplain = \"kept\"\nunset = \"env(FRESH_NOT_SET)\"\n\n[db.seed]\nsql_paths = [\"./seeds/*.sql\", \"./seed.sql\", \"./missing.sql\"]\n";
    let made = app(&database, config, &files);
    let project = context(&made, &[("FRESH_API_KEY", "first")]);
    let done = importer::prepare(&project).await.unwrap();
    assert_eq!(
        done,
        [
            "New tables, views, sequences and functions of public are closed to anon, authenticated and service_role until a grant opens them ([api] auto_expose_new_tables = false).",
            "Wrote 2 secret(s) of [db.vault] into Vault.",
            "Ran supabase/roles.sql (1 statements).",
        ]
    );
    // Byte for byte what the Supabase CLI 3.6 left in a new database with this setting (16 Dec 2026).
    assert_eq!(
        database.defaults_of_postgres(),
        [
            "S|postgres|{postgres=rwU/postgres,anon=w/postgres,authenticated=w/postgres,service_role=w/postgres}",
            "f|postgres|{postgres=X/postgres}",
            "r|postgres|{postgres=arwdDxtm/postgres,anon=Dxtm/postgres,authenticated=Dxtm/postgres,service_role=Dxtm/postgres}",
        ]
    );
    assert_eq!(
        database.psql("supabase_admin", "select count(*) from pg_roles where rolname = 'fresh_reader'").unwrap(),
        "1"
    );
    let secrets = "select string_agg(name || '=' || decrypted_secret, ', ' order by name) from vault.decrypted_secrets";
    assert_eq!(database.psql("supabase_admin", secrets).unwrap(), "api_key=first, plain=kept");

    assert_eq!(importer::migration_up(&project).await.unwrap(), ["20260101000000"]);
    let seeded = importer::seed(&project).await.unwrap();
    assert_eq!(
        seeded,
        importer::Seeded {
            files: vec![("supabase/seeds/01_rows.sql".to_owned(), 2), ("supabase/seed.sql".to_owned(), 1)],
            warnings: vec!["no files matched pattern: supabase/missing.sql".to_owned()],
        }
    );
    assert_eq!(rows(&database), "1 ; one,two");
    // What the roles of the API may do now : only what the migration opened.
    for (role, sql, expected) in [
        ("anon", "select count(*) from public.closed", "ERROR:  permission denied for table closed"),
        ("service_role", "select count(*) from public.closed", "ERROR:  permission denied for table closed"),
        ("authenticated", "insert into public.closed values (9)", "ERROR:  permission denied for table closed"),
        ("anon", "select string_agg(note, ',' order by id) from public.opened", "one,two"),
        ("anon", "select public.who()", "anon"),
        ("anon", "select last_value from public.counter", "ERROR:  permission denied for sequence counter"),
    ] {
        assert_eq!(database.as_role(role, sql), expected, "{role} : {sql}");
    }
    // The CLI's record of the seed : its files with their SHA-256.
    let record = database
        .psql(
            "supabase_admin",
            "select string_agg(path || ' ' || hash, ', ' order by path) from supabase_migrations.seed_files",
        )
        .unwrap();
    use sha2::Digest as _;
    let hash = |text: &str| hex::encode(sha2::Sha256::digest(text.as_bytes()));
    assert_eq!(
        record,
        format!(
            "supabase/seed.sql {}, supabase/seeds/01_rows.sql {}",
            hash("insert into public.opened values (2, 'two');"),
            hash("insert into public.closed values (1);\ninsert into public.opened values (1, 'one');")
        )
    );

    // Again : a secret of the same name gets the new value, a file of the seed which ran does not run twice, and one
    // whose text changed gets its new hash only.
    std::fs::write(made.path().join("supabase/seed.sql"), "insert into public.opened values (3, 'three');").unwrap();
    let again = context(&made, &[("FRESH_API_KEY", "second")]);
    assert_eq!(
        importer::prepare(&again).await.map_err(|error| error.contains("already exists")),
        Err(true),
        "roles.sql is run as it is written"
    );
    std::fs::remove_file(made.path().join("supabase/roles.sql")).unwrap();
    importer::prepare(&again).await.unwrap();
    assert_eq!(database.psql("supabase_admin", secrets).unwrap(), "api_key=second, plain=kept");
    assert_eq!(importer::seed(&again).await.unwrap().files, Vec::<(String, usize)>::new());
    assert_eq!(rows(&database), "1 ; one,two");
    assert!(
        database
            .psql("supabase_admin", "select hash from supabase_migrations.seed_files where path = 'supabase/seed.sql'")
            .unwrap()
            == hash("insert into public.opened values (3, 'three');")
    );

    // SQL which signs tokens itself finds the secret of the project, as in a database the Supabase CLI made. A project whose SQL
    // does not name it (all of the ones above) keeps it out of its database.
    let setting = |name: &str| {
        database
            .psql("supabase_admin", &format!("select coalesce(current_setting('app.settings.{name}', true), '-')"))
            .unwrap()
    };
    assert_eq!((setting("jwt_secret").as_str(), setting("jwt_exp").as_str()), ("-", "-"));
    let signs = "create function public.signs() returns text language sql as $$ select current_setting('app.settings.jwt_secret') $$;";
    let settings = "project_id = \"fresh\"\n\n[auth]\njwt_expiry = 900\n";
    let signing = app(&database, settings, &[("supabase/migrations/20260101000001_signs.sql", signs)]);
    let signing = context(&signing, &[]);
    let told = |of: &Context| importer::token_settings(&of.folder, &of.project).unwrap();
    assert_eq!(told(&again), None);
    database.psql("supabase_admin", &told(&signing).unwrap()).unwrap();
    assert_eq!((setting("jwt_secret"), setting("jwt_exp").as_str()), (signing.keys.jwt_secret, "900"));
}
