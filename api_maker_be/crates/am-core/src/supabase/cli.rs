//! What the commands of a project (`api_maker_be project <verb>`, `api_maker_be project supabase <verb>`) take from
//! the engine : the names `status` prints (Supabase's, or API Maker's), the types of the database as `supabase gen
//! types typescript` writes them, `engine.json` (what a running engine says of itself), the settings the engine of a
//! project runs with, and the files `init` writes.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use am_supabase::config::Project;

use super::Context;

/// The file a running engine describes itself in : `api_maker/.run/engine.json`.
#[must_use]
pub fn engine_json_path(folder: &Path) -> PathBuf {
    folder.join(".run").join("engine.json")
}

/// The local socket of the engine of a folder : `.run/engine.sock`, or a shorter path in the temporary folder when that
/// one is longer than a socket's path may be (104 bytes on macOS, 108 on Linux).
#[must_use]
pub fn socket_path(folder: &Path) -> PathBuf {
    let path = folder.join(".run").join("engine.sock");
    if path.as_os_str().len() < 100 {
        return path;
    }
    use sha2::Digest as _;
    let hash = hex::encode(sha2::Sha256::digest(folder.to_string_lossy().as_bytes()));
    std::env::temp_dir().join("api-maker").join(format!("{}.sock", &hash[..16]))
}

/// The header which carries the local token of `engine.json` on the local socket.
pub const LOCAL_TOKEN_HEADER: &str = "x-am-local-token";

/// What a running engine writes of itself : its process, its version, where it answers, the keys of the project and
/// the local token. Read by `attach`, `status`, `stop` and the clients of every language.
#[must_use]
pub fn engine_json(context: &Context, pid: u32, version: &str, token: &str, socket: Option<&Path>) -> Value {
    let project = &context.project;
    let keys = &context.keys;
    json!({
        "pid": pid,
        "version": version,
        "project": project.name,
        "folder": context.folder.to_string_lossy(),
        "socket": socket.map(|socket| socket.to_string_lossy().into_owned()),
        "api": api_url(project),
        "panel": format!("http://127.0.0.1:{}", project.panel_port),
        "mail": format!("http://127.0.0.1:{}", project.mail_port),
        "keys": {
            "anon": keys.anon_key,
            "service_role": keys.service_role_key,
            "publishable": keys.publishable.first(),
            "secret": keys.secret.first(),
        },
        "token": token,
    })
}

/// Writes `engine.json`, readable by its owner alone (it holds the keys and the local token).
///
/// # Errors
///
/// When the file can not be written.
pub fn write_engine_json(folder: &Path, value: &Value) -> std::io::Result<()> {
    let path = engine_json_path(folder);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let text = serde_json::to_string_pretty(value).unwrap_or_default();
    write_private(&path, &format!("{text}\n"))
}

/// What `engine.json` says, when there is one.
#[must_use]
pub fn read_engine_json(folder: &Path) -> Option<Value> {
    serde_json::from_str(&std::fs::read_to_string(engine_json_path(folder)).ok()?).ok()
}

/// Where the API is reached : `[api] external_url`, else 127.0.0.1 and its port.
#[must_use]
pub fn api_url(project: &Project) -> String {
    project.external_url.clone()
}

/// What the programs of PostgreSQL (psql, pg_prove) read their database from, for a `postgresql://` URL : `PGHOST`,
/// `PGPORT`, `PGUSER`, `PGPASSWORD`, `PGDATABASE`, and `PGSSLMODE` when the URL says one.
///
/// # Errors
///
/// When the text is no such URL.
pub fn postgres_environment(url: &str) -> Result<Vec<(&'static str, String)>, String> {
    let parsed = url::Url::parse(url)
        .ok()
        .filter(|parsed| matches!(parsed.scheme(), "postgresql" | "postgres"))
        .ok_or("the database is named by a URL : postgresql://user:password@host:5432/database")?;
    let decoded = |text: &str| am_supabase::rest::parse::decode(text);
    let mut environment = vec![
        ("PGHOST", parsed.host_str().unwrap_or("127.0.0.1").to_owned()),
        ("PGPORT", parsed.port().unwrap_or(5432).to_string()),
        ("PGUSER", decoded(parsed.username())),
        ("PGPASSWORD", decoded(parsed.password().unwrap_or_default())),
        ("PGDATABASE", decoded(parsed.path().trim_start_matches('/'))),
    ];
    if let Some((_, mode)) = parsed.query_pairs().find(|(name, _)| name == "sslmode") {
        environment.push(("PGSSLMODE", mode.into_owned()));
    }
    environment.retain(|(_, value)| !value.is_empty());
    Ok(environment)
}

/// The values `status` prints : with Supabase's names (`supabase status -o env`), or API Maker's. A running engine's
/// `engine.json` gives the addresses it answers at ; the settings give them else.
#[must_use]
pub fn status_values(context: &Context, running: Option<&Value>, supabase_names: bool) -> Vec<(String, String)> {
    let project = &context.project;
    let keys = &context.keys;
    let said = |name: &str| running.and_then(|running| running.get(name)).and_then(Value::as_str).map(str::to_owned);
    let api = said("api").unwrap_or_else(|| api_url(project));
    let mail = said("mail").unwrap_or_else(|| format!("http://127.0.0.1:{}", project.mail_port));
    let panel = said("panel").unwrap_or_else(|| format!("http://127.0.0.1:{}", project.panel_port));
    let mut values: Vec<(String, String)> = vec![
        ("ANON_KEY".to_owned(), keys.anon_key.clone()),
        ("API_URL".to_owned(), api.clone()),
        ("DB_URL".to_owned(), context.db_url.clone()),
        ("JWT_SECRET".to_owned(), keys.jwt_secret.clone()),
        ("PUBLISHABLE_KEY".to_owned(), keys.publishable.first().cloned().unwrap_or_default()),
        ("SECRET_KEY".to_owned(), keys.secret.first().cloned().unwrap_or_default()),
        ("SERVICE_ROLE_KEY".to_owned(), keys.service_role_key.clone()),
    ];
    // The S3 protocol of Storage : its address and the project's access keys, with Supabase's names.
    let s3 = super::s3::keys(context);
    values.push(("S3_PROTOCOL_ACCESS_KEY_ID".to_owned(), s3.access_key_id));
    values.push(("S3_PROTOCOL_ACCESS_KEY_SECRET".to_owned(), s3.secret_access_key));
    values.push(("S3_PROTOCOL_REGION".to_owned(), super::s3::REGION.to_owned()));
    values.push(("STORAGE_S3_URL".to_owned(), format!("{api}/storage/v1/s3")));
    // GraphQL (pg_graphql) : the address the gateway of Supabase gives it.
    values.push(("GRAPHQL_URL".to_owned(), format!("{api}{}", super::graphql::PATH)));
    if supabase_names {
        values.push(("FUNCTIONS_URL".to_owned(), format!("{api}/functions/v1")));
        // (The name of the mail catcher before Mailpit : scripts of tests ask for it still.)
        values.push(("INBUCKET_URL".to_owned(), mail.clone()));
        values.push(("MAILPIT_URL".to_owned(), mail));
        values.push(("REST_URL".to_owned(), format!("{api}/rest/v1")));
        // The admin panel stands where Studio stood.
        values.push(("STUDIO_URL".to_owned(), panel));
    } else {
        values.push(("MAIL_URL".to_owned(), mail));
        values.push(("PANEL_URL".to_owned(), panel));
        values.push(("PROJECT".to_owned(), project.name.clone()));
        values.push(("FOLDER".to_owned(), context.folder.to_string_lossy().into_owned()));
        if let Some(socket) = said("socket") {
            values.push(("SOCKET".to_owned(), socket));
        }
        if let Some(pid) = running.and_then(|running| running.get("pid")).and_then(Value::as_u64) {
            values.push(("PID".to_owned(), pid.to_string()));
        }
        values.push(("RUNNING".to_owned(), running.is_some().to_string()));
    }
    values.sort();
    values
}

/// The values [`status_values`] gives by the names `supabase status --override-name api.url=NEXT_PUBLIC_SUPABASE_URL` knows them by.
const SETTINGS_OF_STATUS: [(&str, &str); 18] = [
    ("api.url", "API_URL"),
    ("api.rest_url", "REST_URL"),
    ("api.graphql_url", "GRAPHQL_URL"),
    ("api.storage_s3_url", "STORAGE_S3_URL"),
    ("api.functions_url", "FUNCTIONS_URL"),
    // (Of Supabase's Studio : there is no such address here.)
    ("api.mcp_url", "MCP_URL"),
    ("db.url", "DB_URL"),
    ("studio.url", "STUDIO_URL"),
    ("mailpit.url", "MAILPIT_URL"),
    ("inbucket.url", "INBUCKET_URL"),
    ("auth.publishable_key", "PUBLISHABLE_KEY"),
    ("auth.secret_key", "SECRET_KEY"),
    ("auth.jwt_secret", "JWT_SECRET"),
    ("auth.anon_key", "ANON_KEY"),
    ("auth.service_role_key", "SERVICE_ROLE_KEY"),
    ("storage.s3_access_key_id", "S3_PROTOCOL_ACCESS_KEY_ID"),
    ("storage.s3_secret_access_key", "S3_PROTOCOL_ACCESS_KEY_SECRET"),
    ("storage.s3_region", "S3_PROTOCOL_REGION"),
];

/// Gives values of `status` other names (`supabase status --override-name api.url=MY_URL`).
///
/// # Errors
///
/// A name nothing has.
pub fn rename_status(values: &mut [(String, String)], names: &[String]) -> Result<(), String> {
    for name in names {
        let (setting, new) = name
            .split_once('=')
            .ok_or_else(|| format!("{name} must be formatted as name=NEW_NAME (api.url=MY_URL)"))?;
        let Some((_, known)) = SETTINGS_OF_STATUS.iter().find(|(known, _)| *known == setting) else {
            let names: Vec<&str> = SETTINGS_OF_STATUS.iter().map(|(name, _)| *name).collect();
            return Err(format!("{setting} : --override-name takes {}", names.join(", ")));
        };
        if let Some((name, _)) = values.iter_mut().find(|(name, _)| name == known) {
            new.clone_into(name);
        }
    }
    values.sort();
    Ok(())
}

/// The values as `-o env` (`NAME="value"`), `-o json`, `-o toml`, `-o yaml`, or as lines for a person (`pretty`, the default).
#[must_use]
pub fn format_status(values: &[(String, String)], output: &str) -> String {
    match output {
        "toml" => values.iter().map(|(name, value)| format!("{name} = {}\n", Value::String(value.clone()))).collect(),
        // (A text between double quotes is written in YAML as in JSON.)
        "yaml" => values.iter().map(|(name, value)| format!("{name}: {}\n", Value::String(value.clone()))).collect(),
        "env" => values.iter().map(|(name, value)| format!("{name}={}\n", Value::String(value.clone()))).collect(),
        "json" => {
            let object: Map<String, Value> =
                values.iter().map(|(name, value)| (name.clone(), Value::String(value.clone()))).collect();
            format!("{}\n", serde_json::to_string_pretty(&Value::Object(object)).unwrap_or_default())
        }
        _ => {
            let width = values.iter().map(|(name, _)| name.len()).max().unwrap_or(0);
            values.iter().map(|(name, value)| format!("{:>width$} : {value}\n", name.replace('_', " "))).collect()
        }
    }
}

/// What `supabase gen bearer-jwt` is asked.
#[derive(Debug, Clone, Copy, Default)]
pub struct BearerToken<'a> {
    /// `--role`.
    pub role: Option<&'a str>,
    /// `--sub` : the id of a user.
    pub sub: Option<&'a str>,
    /// `--exp` : a time as `2030-01-01T00:00:00Z`.
    pub exp: Option<&'a str>,
    /// `--valid-for` : a duration as `30m`.
    pub valid_for: Option<&'a str>,
    /// `--payload` : more claims, a JSON object. They win over the others.
    pub payload: Option<&'a str>,
}

/// A token of the project with these claims, signed with its signing key, as `supabase gen bearer-jwt` makes one. `authenticated`
/// with no id is an anonymous user.
///
/// # Errors
///
/// An option which is missing or can not be read.
pub fn bearer_token(context: &Context, asked: BearerToken<'_>, now: i64) -> Result<String, String> {
    let role = asked.role.filter(|role| !role.is_empty()).ok_or("required flag(s) \"role\" not set")?;
    let valid_for = super::auth::go_duration(asked.valid_for.unwrap_or("30m"))?;
    #[expect(clippy::cast_possible_truncation, reason = "seconds of a duration a person wrote")]
    let valid_for = valid_for as i64;
    let expires = match asked.exp {
        Some(exp) => chrono::DateTime::parse_from_rfc3339(exp)
            .map_err(|_| format!("invalid time format `{exp}` : write it as 2030-01-01T00:00:00Z"))?
            .timestamp(),
        None => now + valid_for,
    };
    let mut claims = Map::new();
    claims.insert("exp".to_owned(), expires.into());
    claims.insert("iat".to_owned(), (expires - valid_for).into());
    claims.insert("role".to_owned(), role.into());
    match asked.sub {
        Some(sub) => drop(claims.insert("sub".to_owned(), sub.into())),
        None if role == "authenticated" => drop(claims.insert("is_anonymous".to_owned(), true.into())),
        None => {}
    }
    if let Some(payload) = asked.payload {
        let given = serde_json::from_str::<Map<String, Value>>(payload);
        claims.extend(given.map_err(|error| format!("failed to parse payload: {error}"))?);
    }
    context.keys.signing.sign(&claims).map_err(|error| error.to_string())
}

/// Runs one statement on the database of a project as it is written (`supabase db query`) : in no transaction of ours, or in one which
/// only reads.
///
/// # Errors
///
/// What the database says of it.
pub async fn query(
    context: &Context,
    sql: &str,
    read_only: bool,
) -> Result<crate::engine::postgres::Rows, super::SqlError> {
    use crate::engine::postgres::{Failed, Transaction};
    let unreachable = |thrown: crate::error::Thrown| super::SqlError::Unreachable(super::said(&thrown));
    let pool = context.pool().map_err(|error| super::SqlError::Unreachable(error.message))?;
    let begin = if read_only { "BEGIN READ ONLY" } else { "" };
    let mut transaction = Transaction::open(pool, begin).await.map_err(unreachable)?;
    let ran = transaction.run(&[(sql, &[])], read_only).await;
    if !read_only {
        super::kept_answers::changed(context).await;
    }
    ran.map(|mut rows| rows.pop().unwrap_or_default()).map_err(|failed| match failed {
        Failed::Statement(_, error) => super::SqlError::Server(error),
        Failed::Other(thrown) => unreachable(thrown),
    })
}

/// The TypeScript types of a database.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Types {
    /// The file.
    pub text: String,
    /// The schemas which were asked for and are not in the database : the file has none of them.
    pub missing: Vec<String>,
}

/// The TypeScript types of the database, as `supabase gen types typescript --schema …` writes them.
///
/// # Errors
///
/// When the database can not be read.
pub async fn gen_types(context: &Context, schemas: &[String]) -> Result<Types, String> {
    use am_supabase::rest::types_ts::{MORE, More, database_types};
    let schemas: Vec<String> = if schemas.is_empty() { vec!["public".to_owned()] } else { schemas.to_vec() };
    let cache = context.read_schema_cache(&schemas).await.map_err(|error| error.message)?;
    let listed = am_supabase::ident::array_literal(schemas.iter().map(|schema| Some(schema.as_str())));
    let read = context.sql(MORE, &[Some(listed)]).await.map_err(|error| error.to_string())?;
    let read = read.rows.first().and_then(|row| row.first().cloned().flatten()).unwrap_or_default();
    let text = database_types(&cache, &schemas, &More::from_json(&read)?);
    Ok(Types { text, missing: cache.missing })
}

/// A Redis named by a URL (`redis://[:password@]host[:port]`), as the engine's settings name it
/// (`am__redisInternal`). `None` for a text which is no such URL.
#[must_use]
pub fn redis_setting(url: &str) -> Option<String> {
    let rest = url.strip_prefix("redis://")?;
    let rest = rest.split(['/', '?']).next().unwrap_or_default();
    let (credentials, address) =
        rest.rsplit_once('@').map_or(("", rest), |(credentials, address)| (credentials, address));
    let password = credentials.split_once(':').map_or(credentials, |(_, password)| password);
    let (host, port) = match address.rsplit_once(':') {
        Some((host, port)) => (host, port.parse::<u16>().ok()?),
        None => (address, 6379),
    };
    let host = if host.is_empty() { "127.0.0.1" } else { host };
    let password = am_supabase::rest::parse::decode(password);
    Some(json!({ "nodes": [{ "host": host, "port": port, "pass": password }] }).to_string())
}

/// The secrets of the engine of a project (`passCommunication`, `passJWT`, `passDBEncryptDecrypt`) : made at the first
/// start, kept in `data/engine.secrets.json` (its owner alone reads it).
///
/// # Errors
///
/// When the file can not be read or written.
pub fn engine_secrets(folder: &Path) -> std::io::Result<Vec<(String, String)>> {
    let path = folder.join("data").join("engine.secrets.json");
    let names = ["passCommunication", "passJWT", "passDBEncryptDecrypt"];
    let kept: Map<String, Value> =
        std::fs::read_to_string(&path).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default();
    let mut secrets = kept.clone();
    for name in names {
        if secrets.get(name).and_then(Value::as_str).is_none_or(str::is_empty) {
            // 32 characters : `passDBEncryptDecrypt` is a key of AES-256.
            secrets.insert(name.to_owned(), Value::String(uuid::Uuid::new_v4().simple().to_string()));
        }
    }
    if secrets != kept {
        std::fs::create_dir_all(folder.join("data"))?;
        write_private(
            &path,
            &format!("{}\n", serde_json::to_string_pretty(&Value::Object(secrets.clone())).unwrap_or_default()),
        )?;
    }
    Ok(names
        .iter()
        .filter_map(|name| {
            secrets.get(*name).and_then(Value::as_str).map(|value| (format!("am__{name}"), value.to_owned()))
        })
        .collect())
}

/// The settings the engine of a project runs with, as variables of its environment : its folder, its ports, its own
/// store (SQLite in `data/`), its Redis, its secrets. `redis` is the setting of the Redis it uses.
#[must_use]
pub fn engine_settings(
    folder: &Path,
    project: &Project,
    redis: &str,
    secrets: &[(String, String)],
) -> Vec<(String, String)> {
    let data = folder.join("data");
    let mut settings = vec![
        ("am__project".to_owned(), folder.to_string_lossy().into_owned()),
        ("am__port".to_owned(), project.port.to_string()),
        ("am__adminPanel__port".to_owned(), project.panel_port.to_string()),
        // The admin panel reaches the engine on its port, by the host the browser used.
        ("BE_HOST_PORT".to_owned(), format!("http://__ip_address__:{}", project.port)),
        ("am__dataStore".to_owned(), format!("sqlite:{}", data.join("api_maker.db").to_string_lossy())),
        ("am__redisInternal".to_owned(), redis.to_owned()),
        // What is kept for a while goes to the same Redis : the cached answers of the APIs, and the keys of the code
        // (`g.sys.cache`). Without it nothing is kept, and the code is told of nothing.
        ("am__redisExternal".to_owned(), redis.to_owned()),
    ];
    // The admin panel of the package (`admin-panel/` next to the program), served on its port. A program built from
    // the sources has none : its port then stays closed.
    if let Some(panel) = panel_of_the_package() {
        settings.push(("am__adminPanel__folder".to_owned(), panel.to_string_lossy().into_owned()));
    }
    settings.extend(secrets.iter().cloned());
    settings
}

/// The `admin-panel` folder next to the running program (or the library of the engine an app loaded), when it holds
/// the panel.
fn panel_of_the_package() -> Option<std::path::PathBuf> {
    let folder = crate::program::path()?.parent()?.join("admin-panel");
    folder.join("index.html").is_file().then_some(folder)
}

/// `api_maker/config.toml` as `init` writes it : the name and the ports of the Supabase project kept, so `.env` needs
/// no change.
#[must_use]
pub fn config_toml(name: &str, supabase: Option<&Project>) -> String {
    let (port, panel_port, mail_port) =
        supabase.map_or((48246, 4626, 54324), |project| (project.port, project.panel_port, project.mail_port));
    let from = if supabase.is_some() {
        "# The settings of supabase/ (config.jsonc or config.toml) are the defaults : what is written here wins.\n"
    } else {
        ""
    };
    format!(
        "# API Maker : the settings of this project (https://docs.apimaker.dev).\n{from}\
[project]\nname = {}\nadmin_path = \"admin\"\n\n\
[api]\nport = {port}\npanel_port = {panel_port}\n# sum(), avg(), count() in `select` of /rest/v1 : off on Supabase unless it was turned on.\n# aggregates = true\n\n\
[db]\n# An existing PostgreSQL (a Supabase database, any other), or one in Docker : docker = true\nurl = \"env(SUPABASE_DB_URL)\"\n\n\
[redis]\n# A Redis of this machine, or one in Docker : docker = true\nurl = \"env(REDIS_URL)\"\n\n\
[mail]\n# The mail catcher (Mailpit's API) keeps every mail and SMS of sign-in : on your machine, nothing else has to be set.\n# Before people use the app on the Internet, send them with your own provider :\n#   npx api-maker hook new send-email --provider=resend\n#   npx api-maker hook new send-sms --provider=twilio\nport = {mail_port}\n\n\
[auth.rate_limit]\n# How often one address may sign in, sign up and ask for codes, once people reach the project from the Internet.\n# On your own machine nothing is counted.\nenabled = true\n",
        Value::String(name.to_owned())
    )
}

/// `api_maker/.gitignore` : what the engine keeps for itself on this machine.
pub const GITIGNORE: &str = "# Written by API Maker : what the engine keeps for itself on this machine.\n.run/\ndata/\n.env.secrets\nedge_functions/.env\n";

/// `api_maker/AGENTS.md` : project mode, for AI coding assistants.
pub const AGENTS_MD: &str = "# API Maker project mode

This folder is the API Maker project of the app : the engine answers Supabase's APIs (`/rest/v1`, `/auth/v1`,
`/storage/v1`, `/realtime/v1`, `/functions/v1`) for it, from the files here.

- `config.toml` : the settings of the project. Those of `../supabase/` (`config.jsonc` or `config.toml`) are the defaults.
- `src/` : every item of the project as files (migration scripts, hooks, custom APIs, schedulers, WebSocket events,
  groups). The files are the truth : the engine reads them at start and when they change ; a save in the admin panel
  is written back here.
- `edge_functions/` : the Edge Functions, served at `/functions/v1/<name>`, run by Deno. They are not custom APIs : the
  admin panel shows them in its Supabase section.
- `types/database.types.ts` : the types of the database, as `supabase gen types typescript` writes them.
- `reports/import.md` : what the importer converted from `../supabase/`, kept, or wants a person to look at.
- `.run/` and `data/` are the engine's own (not committed).

Commands (put `npx api-maker` in front of a Supabase command) :

- `npx api-maker supabase import --convert-only` writes this folder again from `../supabase/` (`--dry-run` : the
  report only). `npx api-maker supabase import` is the whole move (a restore point, the database copied ; `--plan`
  first), `npx api-maker supabase restore` goes back.
- `npx api-maker supabase status -o env` prints the URLs and keys with Supabase's names.
- `npx api-maker supabase gen types typescript` prints the `Database` type.
- `npx api-maker dev` runs the engine in the foreground ; `npx api-maker project start` / `stop` in the background.
- `npx api-maker doctor` checks the machine, the ports and this folder.
- `npx api-maker hook new send-email --provider=resend` (or `send-sms --provider=twilio`) : the mails and SMS of sign-in
  go out with your own provider. On a developer's machine the mail catcher keeps them, nothing has to be set.

Code keeps using supabase-js (or API Maker's JavaScript client, the same client) against `SUPABASE_URL`.
";

/// Writes a file only its owner reads.
pub(crate) fn write_private(path: &Path, text: &str) -> std::io::Result<()> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let mut file = options.open(path)?;
    std::io::Write::write_all(&mut file, text.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_programs_of_postgresql_are_told_the_database_of_a_url() {
        let of = |url: &str| {
            postgres_environment(url)
                .map(|all| all.into_iter().map(|(n, v)| format!("{n}={v}")).collect::<Vec<_>>().join(" "))
        };
        assert_eq!(
            of("postgresql://postgres:p%40ss@127.0.0.1:54322/postgres").unwrap(),
            "PGHOST=127.0.0.1 PGPORT=54322 PGUSER=postgres PGPASSWORD=p@ss PGDATABASE=postgres"
        );
        assert_eq!(
            of("postgres://reader@db.example.com/shop?sslmode=require").unwrap(),
            "PGHOST=db.example.com PGPORT=5432 PGUSER=reader PGDATABASE=shop PGSSLMODE=require"
        );
        assert!(of("mysql://root@127.0.0.1/shop").is_err());
        assert!(of("nothing").is_err());
    }

    fn context() -> (tempfile::TempDir, Context) {
        let app = tempfile::tempdir().unwrap();
        let own = app.path().join("api_maker");
        std::fs::create_dir_all(&own).unwrap();
        std::fs::write(app.path().join("supabase.toml.unused"), "").unwrap();
        std::fs::create_dir_all(app.path().join("supabase")).unwrap();
        std::fs::write(
            app.path().join("supabase").join("config.toml"),
            "project_id = \"teamboard\"\n[api]\nport = 54321\n",
        )
        .unwrap();
        std::fs::write(
            own.join("config.toml"),
            "[db]\nurl = \"postgresql://postgres:postgres@127.0.0.1:54322/postgres\"\n",
        )
        .unwrap();
        let context = Context::of_folder(&own, &|_| None).unwrap();
        (app, context)
    }

    #[test]
    fn status_prints_supabase_names() {
        let (_app, context) = context();
        let mut values = status_values(&context, None, true);
        let names: Vec<&str> = values.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(
            names,
            [
                "ANON_KEY",
                "API_URL",
                "DB_URL",
                "FUNCTIONS_URL",
                "GRAPHQL_URL",
                "INBUCKET_URL",
                "JWT_SECRET",
                "MAILPIT_URL",
                "PUBLISHABLE_KEY",
                "REST_URL",
                "S3_PROTOCOL_ACCESS_KEY_ID",
                "S3_PROTOCOL_ACCESS_KEY_SECRET",
                "S3_PROTOCOL_REGION",
                "SECRET_KEY",
                "SERVICE_ROLE_KEY",
                "STORAGE_S3_URL",
                "STUDIO_URL"
            ]
        );
        let env = format_status(&values, "env");
        assert!(env.contains("STORAGE_S3_URL=\"http://127.0.0.1:54321/storage/v1/s3\"\n"), "{env}");
        assert!(env.contains("GRAPHQL_URL=\"http://127.0.0.1:54321/graphql/v1\"\n"), "{env}");
        assert!(env.contains("S3_PROTOCOL_REGION=\"local\"\n"), "{env}");
        // The local keys of the Supabase CLI : what the project's .env already holds.
        assert!(env.contains("API_URL=\"http://127.0.0.1:54321\"\n"), "{env}");
        assert!(env.contains("PUBLISHABLE_KEY=\"sb_publishable_ACJWlzQHlZjBrEguHvfOxg_3BJgxAaH\"\n"), "{env}");
        assert!(env.contains("JWT_SECRET=\"super-secret-jwt-token-with-at-least-32-characters-long\"\n"), "{env}");
        assert!(env.contains("MAILPIT_URL=\"http://127.0.0.1:54324\"\n"));
        let json: Value = serde_json::from_str(&format_status(&values, "json")).unwrap();
        assert_eq!(json["REST_URL"], "http://127.0.0.1:54321/rest/v1");
        assert!(format_status(&values, "toml").contains("API_URL = \"http://127.0.0.1:54321\"\n"));
        assert!(format_status(&values, "yaml").contains("API_URL: \"http://127.0.0.1:54321\"\n"));
        // `--override-name api.url=NEXT_PUBLIC_SUPABASE_URL` : the names an app asks for.
        let names = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect::<Vec<_>>();
        let given = names(&["api.url=NEXT_PUBLIC_SUPABASE_URL", "auth.anon_key=ANON", "api.mcp_url=MCP"]);
        rename_status(&mut values, &given).unwrap();
        let env = format_status(&values, "env");
        assert!(env.contains("NEXT_PUBLIC_SUPABASE_URL=\"http://127.0.0.1:54321\"\n") && !env.contains("\nAPI_URL="));
        assert!(env.starts_with("ANON=\"") && !env.contains("MCP"));
        for wrong in ["api.nothing=X", "api.url"] {
            assert!(rename_status(&mut values, &names(&[wrong])).is_err(), "{wrong}");
        }
        // A running engine says where it answers.
        let running =
            json!({ "api": "http://127.0.0.1:60000", "mail": "http://127.0.0.1:60004", "pid": 7, "socket": "/s" });
        let values = status_values(&context, Some(&running), false);
        let value = |name: &str| values.iter().find(|(found, _)| found == name).map(|(_, value)| value.as_str());
        assert_eq!(value("API_URL"), Some("http://127.0.0.1:60000"));
        assert_eq!(value("PID"), Some("7"));
        assert_eq!(value("SOCKET"), Some("/s"));
        assert_eq!(value("RUNNING"), Some("true"));
        assert!(format_status(&values, "pretty").contains("API URL : http://127.0.0.1:60000"));
    }

    /// Each of them as `supabase gen bearer-jwt` of the command line 3.6 answered it (29 Dec 2026).
    #[test]
    fn a_token_to_try_the_api_with_has_the_claims_which_were_asked() {
        let (_app, context) = context();
        let now = 1_798_502_285;
        let claims = |asked: BearerToken<'_>| {
            let token = bearer_token(&context, asked, now)?;
            assert!(context.keys.verify(&token, now).is_ok() || asked.payload.is_some(), "the project takes it");
            Ok::<_, String>(Value::Object(am_crypto::jws::read_unchecked(&token).expect("a token").1))
        };
        let of = |role| BearerToken { role: Some(role), ..BearerToken::default() };
        assert_eq!(
            claims(of("authenticated")).unwrap(),
            json!({ "exp": now + 1800, "iat": now, "is_anonymous": true, "role": "authenticated" })
        );
        assert_eq!(
            claims(BearerToken { sub: Some("notauuid"), valid_for: Some("1h5m"), ..of("x") }).unwrap(),
            json!({ "exp": now + 3900, "iat": now, "role": "x", "sub": "notauuid" })
        );
        assert_eq!(
            claims(BearerToken { exp: Some("2030-01-01T00:00:00Z"), valid_for: Some("1h"), ..of("a") }).unwrap(),
            json!({ "exp": 1_893_456_000, "iat": 1_893_452_400, "role": "a" })
        );
        assert_eq!(
            claims(BearerToken { payload: Some(r#"{"role":"b","exp":5,"sub":"z"}"#), ..of("a") }).unwrap(),
            json!({ "exp": 5, "iat": now, "role": "b", "sub": "z" })
        );
        for refused in [
            BearerToken::default(),
            BearerToken { valid_for: Some("5"), ..of("a") },
            BearerToken { exp: Some("1893456000"), ..of("a") },
            BearerToken { payload: Some("nojson"), ..of("a") },
            BearerToken { payload: Some("[1]"), ..of("a") },
        ] {
            assert!(claims(refused).is_err(), "{refused:?}");
        }
    }

    #[test]
    fn engine_json_is_written_for_its_owner_alone() {
        let (_app, context) = context();
        let value = engine_json(&context, 42, "4.9.0", "token", None);
        assert_eq!(value["api"], "http://127.0.0.1:54321");
        assert_eq!(value["keys"]["publishable"], "sb_publishable_ACJWlzQHlZjBrEguHvfOxg_3BJgxAaH");
        write_engine_json(&context.folder, &value).unwrap();
        assert_eq!(read_engine_json(&context.folder).unwrap()["pid"], 42);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = std::fs::metadata(engine_json_path(&context.folder)).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
    }

    #[test]
    fn sockets_have_a_short_path() {
        let short = Path::new("/srv/app/api_maker");
        assert_eq!(socket_path(short), PathBuf::from("/srv/app/api_maker/.run/engine.sock"));
        let long = PathBuf::from(format!("/{}/api_maker", "a".repeat(120)));
        let made = socket_path(&long);
        assert!(made.as_os_str().len() < 104, "{}", made.display());
        assert_eq!(made, socket_path(&long));
        assert!(made.to_string_lossy().ends_with(".sock"));
    }

    #[test]
    fn redis_urls_become_the_setting_of_the_engine() {
        let setting = |url: &str| {
            redis_setting(url).map(|text| serde_json::from_str::<Value>(&text).unwrap()["nodes"][0].clone())
        };
        assert_eq!(setting("redis://127.0.0.1:6391"), Some(json!({ "host": "127.0.0.1", "port": 6391, "pass": "" })));
        assert_eq!(
            setting("redis://:s%40cret@cache.local"),
            Some(json!({ "host": "cache.local", "port": 6379, "pass": "s@cret" }))
        );
        assert_eq!(
            setting("redis://user:pw@10.0.0.2:7000/2"),
            Some(json!({ "host": "10.0.0.2", "port": 7000, "pass": "pw" }))
        );
        assert_eq!(redis_setting("http://x"), None);
        assert_eq!(redis_setting("redis://host:port"), None);
    }

    #[test]
    fn what_is_kept_for_a_while_goes_to_the_redis_of_the_project() {
        let (_app, context) = context();
        let redis = redis_setting("redis://127.0.0.1:6391").unwrap();
        let settings = engine_settings(&context.folder, &context.project, &redis, &[]);
        for name in ["am__redisInternal", "am__redisExternal"] {
            assert!(settings.contains(&(name.to_owned(), redis.clone())), "{name} : {settings:?}");
        }
    }

    #[test]
    fn secrets_are_made_once_and_kept() {
        let folder = tempfile::tempdir().unwrap();
        let first = engine_secrets(folder.path()).unwrap();
        assert_eq!(first.len(), 3);
        assert!(first.iter().all(|(name, value)| name.starts_with("am__pass") && value.len() == 32));
        assert_eq!(engine_secrets(folder.path()).unwrap(), first);
    }

    #[test]
    fn init_writes_the_name_and_the_ports_of_the_supabase_project() {
        let (_app, context) = context();
        let text = config_toml("teamboard", Some(&context.project));
        assert!(text.contains("name = \"teamboard\""));
        assert!(text.contains("port = 54321"));
        assert!(text.contains("panel_port = 54323"));
        // What init writes is read back as the same project.
        let project = Project::read(Some(&text), None, &|_| Some("postgresql://x@127.0.0.1/db".to_owned())).unwrap();
        assert_eq!((project.name.as_str(), project.port, project.panel_port), ("teamboard", 54321, 54323));
        let settings =
            engine_settings(&context.folder, &context.project, "{}", &[("am__passJWT".to_owned(), "x".to_owned())]);
        let setting = |name: &str| settings.iter().find(|(found, _)| found == name).map(|(_, value)| value.clone());
        assert_eq!(setting("am__port").as_deref(), Some("54321"));
        assert_eq!(
            setting("BE_HOST_PORT").as_deref(),
            Some("http://__ip_address__:54321"),
            "the panel finds the engine"
        );
        // A test program has no admin-panel/ next to it : no folder is named, the panel's port stays closed.
        assert_eq!(setting("am__adminPanel__folder"), None);
        assert!(setting("am__dataStore").unwrap().ends_with("api_maker/data/api_maker.db"));
        assert_eq!(setting("am__passJWT").as_deref(), Some("x"));
    }
}
