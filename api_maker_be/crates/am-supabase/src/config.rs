//! `api_maker/config.toml` : the settings of a project folder, read by the engine itself, so every language reads the
//! same file. When the folder sits beside a Supabase project, the settings file of that project ([`SupabaseFile`] :
//! `supabase/config.jsonc`, or `supabase/config.toml`) gives the defaults : ports, schemas, auth, storage, functions.
//! `env(NAME)` takes a value from the environment, as Supabase's config does, and a `SUPABASE_<SECTION>_<KEY>` variable
//! overrides a value of the Supabase file (`SUPABASE_AUTH_SITE_URL`).

use std::collections::BTreeMap;

use serde_json::Value as Json;
use toml::{Table, Value};

/// The API port of a project which has no Supabase project beside it.
pub const API_PORT: u16 = 48246;
/// Its admin panel's port.
pub const PANEL_PORT: u16 = 4626;
/// The API port of a Supabase project, kept so `SUPABASE_URL` does not change.
pub const SUPABASE_API_PORT: u16 = 54321;
/// The port of Supabase Studio, where the admin panel answers instead.
pub const SUPABASE_PANEL_PORT: u16 = 54323;
/// The port of the mail catcher (Supabase's Mailpit).
pub const MAIL_PORT: u16 = 54324;
/// The port of the database of a local Supabase.
pub const SUPABASE_DB_PORT: u16 = 54322;
/// `[api] max_rows` of the Supabase CLI, where the settings do not say.
const SUPABASE_MAX_ROWS: u64 = 1000;

/// How the policies of the tables are enforced on `/rest/v1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PolicyMode {
    /// By PostgreSQL : each request runs as the role of its caller, with the claims of its JWT.
    Native,
    /// By the pre hooks the importer wrote from the policies : the engine reads as the owner of the tables.
    Hooks,
    /// Both, and every difference is said.
    Both,
}

/// Where the changes of tables come from for Realtime and the events of webhooks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Changes {
    /// PostgreSQL's logical replication : every writer is seen.
    LogicalReplication,
    /// The writes made through the engine only.
    ApiOnly,
}

/// What database webhooks become.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WebhookMode {
    /// WebSocket events set on the write APIs of their table.
    Events,
    /// The triggers stay in PostgreSQL and call their URL with pg_net.
    Database,
}

/// PostgreSQL in Docker : `docker = { image = "…", port = 54322, volume = "…" }`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DockerDatabase {
    /// The image.
    pub image: String,
    /// The port on 127.0.0.1.
    pub port: u16,
    /// The volume its data lives in.
    pub volume: String,
}

/// Redis in Docker : `docker = true`, or `{ image, port }`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DockerRedis {
    /// The image.
    pub image: String,
    /// The port on 127.0.0.1.
    pub port: u16,
}

/// The settings file of a Supabase project. `supabase init` writes `config.jsonc`, JSON with comments ; its older
/// versions wrote `config.toml`. Both hold the same settings under the same names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SupabaseFile {
    /// Its name, one of [`SupabaseFile::NAMES`] : how its text is written.
    pub name: &'static str,
    /// Its text.
    pub text: String,
}

impl SupabaseFile {
    /// The names it may have, the one which wins first, as for the Supabase CLI.
    pub const NAMES: [&'static str; 3] = ["config.json", "config.jsonc", "config.toml"];

    /// The settings it holds.
    ///
    /// # Errors
    ///
    /// When it can not be read as what its name says.
    pub fn table(&self) -> Result<Table, String> {
        let failed = |why: String| format!("supabase/{} : {why}", self.name);
        if self.name == "config.toml" {
            return self.text.parse::<Table>().map_err(|error| failed(error.to_string()));
        }
        // JSON with comments, and with a comma after the last value : JSON5 has both.
        match json5::from_str(&self.text).map_err(|error| failed(error.to_string()))? {
            Json::Object(mut settings) => {
                // What an editor checks the file with : no setting.
                settings.remove("$schema");
                Ok(table_of(settings))
            }
            _ => Err(failed("its settings are one object, { … }".to_owned())),
        }
    }
}

/// The settings of an Edge Function (`[functions.<name>]`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FunctionSettings {
    /// Whether a caller needs a valid JWT.
    pub verify_jwt: bool,
    /// The file it starts from, when not `index.ts`.
    pub entrypoint: Option<String>,
    /// Its `deno.json` or import map, when not the one beside it.
    pub import_map: Option<String>,
    /// `enabled = false` : it is not served.
    pub enabled: bool,
    /// Files beside its code it reads.
    pub static_files: Vec<String>,
    /// Variables of the project's environment it reads (`[functions.<name>.env]`).
    pub env: BTreeMap<String, String>,
}

/// A bucket of Storage the settings make (`[storage.buckets.<name>]`) : made, or set as the settings say, when the
/// project starts, its files uploaded, as `supabase start` does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bucket {
    /// Its name, which is its id.
    pub name: String,
    /// Everybody reads its files : not changed when the settings do not say it (private for a new bucket).
    pub public: Option<bool>,
    /// The largest file it takes, as written (`"50MiB"`, `"500KB"`, or bytes) : `[storage] file_size_limit` unless said.
    pub file_size_limit: Option<String>,
    /// The kinds of files it takes (`image/png`, `image/*`) : every kind when there is none.
    pub allowed_mime_types: Vec<String>,
    /// A folder (or a file) of `supabase/` whose files are uploaded into the bucket.
    pub objects_path: Option<String>,
    /// A JSON file of `supabase/` which gives some of these files their metadata : `{ "<key>": { … } }`.
    pub objects_metadata_path: Option<String>,
}

/// An issuer of tokens of another service which the endpoints take, besides the project's own
/// (`[auth.third_party]`) : Firebase, Auth0, AWS Cognito, Clerk, WorkOS, or an issuer of OpenID Connect of one's own
/// (`custom.<name>`). Its keys are the ones its `/.well-known/openid-configuration` names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThirdParty {
    /// Where it is set : `auth.third_party.firebase`.
    pub setting: String,
    /// Its address, the `iss` of its tokens : `https://securetoken.google.com/<project_id>`.
    pub issuer: String,
}

/// The settings of a project folder, with the defaults of a Supabase project beside it.
#[derive(Debug, Clone, PartialEq)]
pub struct Project {
    /// `[project] name`, else Supabase's `project_id`.
    pub name: String,
    /// The admin account the project uses.
    pub admin_path: String,
    /// The settings file of a Supabase project gave the defaults.
    pub from_supabase: bool,
    /// The API port.
    pub port: u16,
    /// The admin panel's port.
    pub panel_port: u16,
    /// The mail catcher's port.
    pub mail_port: u16,
    /// The address the mail catcher listens on (`[mail] bind`) : this machine alone unless said, as it holds the codes
    /// people sign in with.
    pub mail_bind: String,
    /// The address the API is reached at from outside (`API_URL`).
    pub external_url: String,
    /// The schemas `/rest/v1` exposes, the default first.
    pub schemas: Vec<String>,
    /// The schemas after the request's one in `search_path`.
    pub extra_search_path: Vec<String>,
    /// The most rows of one answer. A project of Supabase which does not say has Supabase's (1,000), one of API Maker's own
    /// has no limit.
    pub max_rows: Option<u64>,
    /// `[db] url`, when it gives one.
    pub db_url: Option<String>,
    /// `[db] docker`.
    pub db_docker: Option<DockerDatabase>,
    /// `[redis] url`.
    pub redis_url: Option<String>,
    /// `[redis] docker`.
    pub redis_docker: Option<DockerRedis>,
    /// How policies are enforced.
    pub policies: PolicyMode,
    /// Where changes come from.
    pub changes: Changes,
    /// What webhooks become.
    pub webhooks: WebhookMode,
    /// The Edge Functions' settings.
    pub functions: BTreeMap<String, FunctionSettings>,
    /// `[secrets] env` : the names (with `*`) code may read from the environment.
    pub secrets_env: Vec<String>,
    /// `[api] enabled` : `false` turns the Data API off. `/rest/v1` and `/graphql/v1` answer 503 as on Supabase, and
    /// the project's keys open none of API Maker's own APIs of the tables.
    pub api_enabled: bool,
    /// `[api] auto_expose_new_tables` : `false` takes away, in a new database, the rights `anon`, `authenticated` and
    /// `service_role` get on what `postgres` makes in `public`. A new table is then closed until a `grant` opens it.
    pub auto_expose_new_tables: bool,
    /// `[db.seed] enabled`.
    pub seed_enabled: bool,
    /// `[db.seed] sql_paths` : files, folders and patterns (`./seeds/*.sql`) of `supabase/`, in order ;
    /// `./seed.sql` unless said.
    pub seed_paths: Vec<String>,
    /// `[db.vault]` : the secrets a new database gets in Vault, by name. One whose variable is not set is not there.
    pub vault: BTreeMap<String, String>,
    /// `[storage.buckets]`, in the order of their names.
    pub buckets: Vec<Bucket>,
    /// `[auth.third_party]` : the issuers whose tokens the endpoints take besides the project's own.
    pub third_party: Vec<ThirdParty>,
    /// Every setting, merged (the Supabase file under the project's own), `env()` resolved : `[auth]` and `[storage]`
    /// are read from here by their modules.
    pub merged: Table,
}

/// The image of PostgreSQL a project which came from a local Supabase starts : the one its CLI runs (3.8.0, the version of
/// `tools/supabase_compat/versions.json`).
pub const SUPABASE_POSTGRES_IMAGE: &str = "public.ecr.aws/supabase/postgres:17.12.0.012";
/// The one its CLI runs for a project of `[db] major_version = 15` : some extensions (`plv8`, `timescaledb`) are there alone.
pub const SUPABASE_POSTGRES_15_IMAGE: &str = "public.ecr.aws/supabase/postgres:15.20.0.012";
/// The image of Redis.
pub const REDIS_IMAGE: &str = "redis:7-alpine";

impl Project {
    /// Reads the settings : `api_maker` is the text of `api_maker/config.toml`, `supabase` the settings file of the
    /// Supabase project beside it, `env` the environment (the process, then the `.env` files).
    ///
    /// # Errors
    ///
    /// When a file can not be read as what its name says, or a value has the wrong kind.
    pub fn read(
        api_maker: Option<&str>,
        supabase: Option<&SupabaseFile>,
        env: &dyn Fn(&str) -> Option<String>,
    ) -> Result<Self, String> {
        let own: Table = match api_maker {
            Some(text) => text.parse::<Table>().map_err(|error| format!("api_maker/config.toml : {error}"))?,
            None => Table::new(),
        };
        let mut from = supabase.map(SupabaseFile::table).transpose()?.unwrap_or_default();
        let from_supabase = supabase.is_some();
        // `SUPABASE_AUTH_SITE_URL` overrides `[auth] site_url` of the Supabase file.
        override_from_env(&mut from, "SUPABASE", env);
        add_from_env(&mut from, env);
        let mut merged = from.clone();
        merge(&mut merged, own);
        resolve_env(&mut merged, env);

        let text =
            |path: &str| get(&merged, path).and_then(Value::as_str).map(str::to_owned).filter(|text| !text.is_empty());
        let number = |path: &str| get(&merged, path).and_then(whole);
        let port = |path: &str| -> Result<Option<u16>, String> {
            match number(path) {
                Some(found) => u16::try_from(found).map(Some).map_err(|_| format!("{path} is no port : {found}")),
                None => Ok(None),
            }
        };
        let list = |path: &str| -> Option<Vec<String>> {
            get(&merged, path)
                .and_then(Value::as_array)
                .map(|items| items.iter().filter_map(Value::as_str).map(str::to_owned).collect())
        };

        let name = text("project.name").or_else(|| text("project_id")).unwrap_or_else(|| "api-maker".to_owned());
        let admin_path = text("project.admin_path").unwrap_or_else(|| "admin".to_owned());
        let port_number = port("api.port")?.unwrap_or(if from_supabase { SUPABASE_API_PORT } else { API_PORT });
        let panel_port = port("api.panel_port")?.or(port("studio.port")?).unwrap_or(if from_supabase {
            SUPABASE_PANEL_PORT
        } else {
            PANEL_PORT
        });
        let mail_port = port("mail.port")?.or(port("local_smtp.port")?).or(port("inbucket.port")?).unwrap_or(MAIL_PORT);
        let mail_bind = text("mail.bind").unwrap_or_else(|| "127.0.0.1".to_owned());
        let external_url = text("api.external_url")
            .unwrap_or_else(|| format!("http://127.0.0.1:{port_number}"))
            .trim_end_matches('/')
            .to_owned();
        // Supabase's own default : `public`, and `graphql_public` for `/graphql/v1`.
        let mut schemas = list("api.schemas").unwrap_or_else(|| vec!["public".to_owned(), "graphql_public".to_owned()]);
        if schemas.is_empty() {
            schemas.push("public".to_owned());
        }
        let extra_search_path =
            list("api.extra_search_path").unwrap_or_else(|| vec!["public".to_owned(), "extensions".to_owned()]);
        let max_rows = match number("api.max_rows") {
            Some(most) => u64::try_from(most).ok().filter(|most| *most > 0),
            None => from_supabase.then_some(SUPABASE_MAX_ROWS),
        };

        let db_url = text("db.url");
        let db_docker = match get(&merged, "db.docker") {
            Some(Value::Table(docker)) => Some(DockerDatabase {
                image: docker.get("image").and_then(Value::as_str).unwrap_or(SUPABASE_POSTGRES_IMAGE).to_owned(),
                port: docker
                    .get("port")
                    .and_then(whole)
                    .and_then(|found| u16::try_from(found).ok())
                    .or(port("db.port")?)
                    .unwrap_or(SUPABASE_DB_PORT),
                volume: docker
                    .get("volume")
                    .and_then(Value::as_str)
                    .map_or_else(|| format!("{name}_db"), str::to_owned),
            }),
            Some(Value::Boolean(true)) => Some(DockerDatabase {
                image: SUPABASE_POSTGRES_IMAGE.to_owned(),
                port: port("db.port")?.unwrap_or(SUPABASE_DB_PORT),
                volume: format!("{name}_db"),
            }),
            _ => None,
        };
        let redis_url = text("redis.url");
        let redis_docker = match get(&merged, "redis.docker") {
            Some(Value::Table(docker)) => Some(DockerRedis {
                image: docker.get("image").and_then(Value::as_str).unwrap_or(REDIS_IMAGE).to_owned(),
                port: docker.get("port").and_then(whole).and_then(|found| u16::try_from(found).ok()).unwrap_or(6379),
            }),
            Some(Value::Boolean(true)) => Some(DockerRedis { image: REDIS_IMAGE.to_owned(), port: 6379 }),
            _ => None,
        };
        let policies = match text("policies.mode").as_deref() {
            None | Some("native") => PolicyMode::Native,
            Some("hooks") => PolicyMode::Hooks,
            Some("both") => PolicyMode::Both,
            Some(other) => {
                return Err(format!("[policies] mode is \"native\", \"hooks\" or \"both\", not \"{other}\""));
            }
        };
        let changes = match text("realtime.changes").as_deref() {
            None | Some("logical-replication") => Changes::LogicalReplication,
            Some("api-only") => Changes::ApiOnly,
            Some(other) => {
                return Err(format!("[realtime] changes is \"logical-replication\" or \"api-only\", not \"{other}\""));
            }
        };
        let webhooks = match text("webhooks.mode").as_deref() {
            None | Some("events") => WebhookMode::Events,
            Some("database") => WebhookMode::Database,
            Some(other) => return Err(format!("[webhooks] mode is \"events\" or \"database\", not \"{other}\"")),
        };
        let mut functions = BTreeMap::new();
        if let Some(Value::Table(found)) = merged.get("functions") {
            for (function, settings) in found {
                let Value::Table(settings) = settings else { continue };
                let text = |key: &str| {
                    settings.get(key).and_then(Value::as_str).filter(|text| !text.is_empty()).map(str::to_owned)
                };
                let flag = |key: &str| settings.get(key).and_then(yes_or_no).unwrap_or(true);
                let files = settings.get("static_files").and_then(Value::as_array);
                functions.insert(
                    function.clone(),
                    FunctionSettings {
                        verify_jwt: flag("verify_jwt"),
                        entrypoint: text("entrypoint"),
                        import_map: text("import_map"),
                        enabled: flag("enabled"),
                        static_files: files
                            .map(|files| files.iter().filter_map(Value::as_str).map(str::to_owned).collect())
                            .unwrap_or_default(),
                        env: texts_of(settings.get("env")),
                    },
                );
            }
        }
        let secrets_env = list("secrets.env").unwrap_or_default();
        let api_enabled = get(&merged, "api.enabled").and_then(yes_or_no).unwrap_or(true);
        let auto_expose_new_tables = get(&merged, "api.auto_expose_new_tables").and_then(yes_or_no).unwrap_or(true);
        let seed_enabled = get(&merged, "db.seed.enabled").and_then(yes_or_no).unwrap_or(true);
        // Supabase's default : `./seed.sql`. A list which is empty names no file.
        let seed_paths = list("db.seed.sql_paths").unwrap_or_else(|| vec!["./seed.sql".to_owned()]);
        let vault = texts_of(get(&merged, "db.vault"));
        let buckets = buckets_of(&merged);
        let third_party = third_party_of(&merged)?;
        Ok(Self {
            name,
            admin_path,
            from_supabase,
            port: port_number,
            panel_port,
            mail_port,
            mail_bind,
            external_url,
            schemas,
            extra_search_path,
            max_rows,
            db_url,
            db_docker,
            redis_url,
            redis_docker,
            policies,
            changes,
            webhooks,
            functions,
            secrets_env,
            api_enabled,
            auto_expose_new_tables,
            seed_enabled,
            seed_paths,
            vault,
            buckets,
            third_party,
            merged,
        })
    }

    /// Whether the project is reached on this machine or a private network only (`[api] external_url`) : a developer's
    /// machine. What has nobody behind it there (mails, SMS) is kept for the developer to read.
    #[must_use]
    pub fn is_local(&self) -> bool {
        is_private_host(self.host())
    }

    /// Whether the project is reached on this machine alone, as `[api] external_url` says (`127.0.0.1`, `localhost`).
    #[must_use]
    pub fn is_of_this_machine(&self) -> bool {
        let host = self.host();
        host.eq_ignore_ascii_case("localhost")
            || host.parse::<std::net::IpAddr>().is_ok_and(|address| address.is_loopback())
    }

    /// The host of `[api] external_url`.
    fn host(&self) -> &str {
        let address = self.external_url.split_once("://").map_or(self.external_url.as_str(), |(_, rest)| rest);
        let authority = address.split(['/', '?']).next().unwrap_or_default();
        match authority.strip_prefix('[') {
            Some(rest) => rest.split(']').next().unwrap_or_default(),
            None => authority.split(':').next().unwrap_or_default(),
        }
    }

    /// A text setting by its path (`auth.site_url`).
    #[must_use]
    pub fn text(&self, path: &str) -> Option<&str> {
        get(&self.merged, path).and_then(Value::as_str).filter(|text| !text.is_empty())
    }

    /// A boolean setting by its path.
    #[must_use]
    pub fn flag(&self, path: &str) -> Option<bool> {
        get(&self.merged, path).and_then(yes_or_no)
    }

    /// A number setting by its path.
    #[must_use]
    pub fn number(&self, path: &str) -> Option<i64> {
        get(&self.merged, path).and_then(whole)
    }

    /// A table of settings by its path (`auth.external.github`).
    #[must_use]
    pub fn table(&self, path: &str) -> Option<&Table> {
        get(&self.merged, path).and_then(Value::as_table)
    }

    /// A list of texts by its path.
    #[must_use]
    pub fn texts(&self, path: &str) -> Vec<String> {
        get(&self.merged, path)
            .and_then(Value::as_array)
            .map(|items| items.iter().filter_map(Value::as_str).map(str::to_owned).collect())
            .unwrap_or_default()
    }

    /// Whether code may read a variable of the environment : a name `[secrets] env` lists (`STRIPE_*`), a name of a value
    /// of the settings, or a name Supabase gives its functions.
    #[must_use]
    pub fn env_allowed(&self, name: &str) -> bool {
        self.secrets_env.iter().any(|pattern| match pattern.strip_suffix('*') {
            Some(prefix) => name.starts_with(prefix),
            None => pattern == name,
        }) || name.starts_with("SUPABASE_")
    }
}

/// Whether a host is this machine or one of a private network : an address which is not routed on the Internet, a name
/// without a dot (`localhost`, a service of Docker Compose), or one of the endings no public name has.
#[must_use]
pub fn is_private_host(host: &str) -> bool {
    let host = host.trim_start_matches('[').trim_end_matches(']').trim_end_matches('.').to_ascii_lowercase();
    if let Ok(address) = host.parse::<std::net::Ipv4Addr>() {
        return address.is_loopback() || address.is_private() || address.is_link_local() || address.is_unspecified();
    }
    if let Ok(address) = host.parse::<std::net::Ipv6Addr>() {
        let first = address.segments()[0];
        // `fc00::/7` : the private ones, `fe80::/10` : the ones of one network.
        return address.is_loopback()
            || address.is_unspecified()
            || first & 0xfe00 == 0xfc00
            || first & 0xffc0 == 0xfe80;
    }
    !host.contains('.') || [".localhost", ".local", ".test", ".internal"].iter().any(|ending| host.ends_with(ending))
}

/// The names of a table with their values as text, the empty ones left out.
fn texts_of(table: Option<&Value>) -> BTreeMap<String, String> {
    let Some(Value::Table(table)) = table else { return BTreeMap::new() };
    table
        .iter()
        .filter_map(|(name, value)| Some((name.clone(), scalar_text(value)?)))
        .filter(|(_, value)| !value.is_empty())
        .collect()
}

/// A value by its path of keys (`auth.external.github.client_id`).
#[must_use]
pub fn get<'a>(table: &'a Table, path: &str) -> Option<&'a Value> {
    let mut parts = path.split('.');
    let first = parts.next()?;
    let mut found = table.get(first)?;
    for part in parts {
        found = found.as_table()?.get(part)?;
    }
    Some(found)
}

/// A whole number, also one written as a text (`env(NAME)` gives a text) or as `1e3`, as the Supabase CLI takes them.
fn whole(value: &Value) -> Option<i64> {
    match value {
        Value::Integer(number) => Some(*number),
        Value::Float(number) => number.to_string().parse().ok(),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    }
}

/// A yes or no, also as the texts the Supabase CLI takes (`env(NAME)` gives a text).
#[must_use]
pub fn yes_or_no(value: &Value) -> Option<bool> {
    match value {
        Value::String(text) => match text.as_str() {
            "1" | "t" | "T" | "TRUE" | "true" | "True" => Some(true),
            "0" | "f" | "F" | "FALSE" | "false" | "False" => Some(false),
            _ => None,
        },
        value => value.as_bool(),
    }
}

/// A text, a number or a yes or no as a text : what a variable of the environment holds.
fn scalar_text(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Integer(number) => Some(number.to_string()),
        Value::Float(number) => Some(number.to_string()),
        Value::Boolean(flag) => Some(flag.to_string()),
        _ => None,
    }
}

/// The buckets of `[storage.buckets]`, as written : what a bucket does not say is the Supabase CLI's default (private,
/// the largest file `[storage] file_size_limit`, every kind of file).
fn buckets_of(merged: &Table) -> Vec<Bucket> {
    let Some(Value::Table(found)) = get(merged, "storage.buckets") else { return Vec::new() };
    let mut buckets = Vec::new();
    for (name, settings) in found {
        let Value::Table(settings) = settings else { continue };
        let text =
            |key: &str| settings.get(key).and_then(Value::as_str).filter(|text| !text.is_empty()).map(str::to_owned);
        let types = settings.get("allowed_mime_types").and_then(Value::as_array);
        buckets.push(Bucket {
            name: name.clone(),
            public: settings.get("public").and_then(yes_or_no),
            file_size_limit: settings
                .get("file_size_limit")
                .and_then(scalar_text)
                .filter(|limit| !limit.trim().is_empty()),
            allowed_mime_types: types
                .map(|types| types.iter().filter_map(Value::as_str).map(str::to_owned).collect())
                .unwrap_or_default(),
            objects_path: text("objects_path"),
            objects_metadata_path: text("objects_metadata_path"),
        });
    }
    buckets
}

/// Whether a domain is one of Clerk's, as the Supabase CLI checks it : `clerk.example.com`, or
/// `example.clerk.accounts.dev`.
fn is_clerk_domain(domain: &str) -> bool {
    let label = |part: &str| {
        !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
    };
    if let Some(rest) = domain.strip_prefix("clerk.") {
        let parts: Vec<&str> = rest.split('.').collect();
        if parts.len() >= 2 && parts.iter().all(|part| label(part)) {
            return true;
        }
    }
    domain.strip_suffix(".clerk.accounts.dev").is_some_and(|before| before.split('.').all(label))
}

/// Whether an address is one an issuer of one's own may have, as the Supabase CLI checks it : `http` or `https`, no
/// user or password, no query, no fragment, no blank.
fn is_issuer_address(address: &str) -> bool {
    if address.chars().any(|letter| letter.is_whitespace() || letter.is_control() || matches!(letter, '?' | '#' | '\\'))
    {
        return false;
    }
    let Some(rest) = address.strip_prefix("https://").or_else(|| address.strip_prefix("http://")) else {
        return false;
    };
    let authority = rest.split('/').next().unwrap_or_default();
    !authority.is_empty() && !authority.contains('@')
}

/// The issuers of `[auth.third_party]`, checked as the Supabase CLI checks them : one of the services at most, each
/// with what makes its address ; issuers of one's own (`custom.<name>`) besides.
fn third_party_of(merged: &Table) -> Result<Vec<ThirdParty>, String> {
    let Some(Value::Table(found)) = get(merged, "auth.third_party") else { return Ok(Vec::new()) };
    let enabled = |name: &str| {
        found
            .get(name)
            .and_then(Value::as_table)
            .and_then(|settings| settings.get("enabled"))
            .and_then(yes_or_no)
            .unwrap_or(false)
    };
    let text = |name: &str, key: &str| {
        found
            .get(name)
            .and_then(Value::as_table)
            .and_then(|settings| settings.get(key))
            .and_then(Value::as_str)
            .filter(|text| !text.is_empty())
            .map(str::to_owned)
    };
    let services = ["firebase", "auth0", "aws_cognito", "clerk", "workos"];
    let on: Vec<&str> = services.into_iter().filter(|name| enabled(name)).collect();
    if on.len() > 1 {
        return Err("Invalid config: Only one third_party provider allowed to be enabled at a time.".to_owned());
    }
    let without =
        |name: &str, what: &str| format!("Invalid config: auth.third_party.{name} is enabled but without a {what}.");
    let mut issuers = Vec::new();
    if let Some(service) = on.first() {
        let issuer = match *service {
            "firebase" => {
                let project = text("firebase", "project_id").ok_or_else(|| without("firebase", "project_id"))?;
                format!("https://securetoken.google.com/{project}")
            }
            "auth0" => {
                let tenant = text("auth0", "tenant").ok_or_else(|| without("auth0", "tenant"))?;
                match text("auth0", "tenant_region") {
                    Some(region) => format!("https://{tenant}.{region}.auth0.com"),
                    None => format!("https://{tenant}.auth0.com"),
                }
            }
            "aws_cognito" => {
                let pool = text("aws_cognito", "user_pool_id").ok_or_else(|| without("cognito", "user_pool_id"))?;
                let region =
                    text("aws_cognito", "user_pool_region").ok_or_else(|| without("cognito", "user_pool_region"))?;
                format!("https://cognito-idp.{region}.amazonaws.com/{pool}")
            }
            "clerk" => {
                let domain = text("clerk", "domain").ok_or_else(|| without("clerk", "domain"))?;
                if !is_clerk_domain(&domain) {
                    return Err("Invalid config: auth.third_party.clerk has invalid domain, it usually is like clerk.example.com or example.clerk.accounts.dev. Check https://clerk.com/setup/supabase on how to find the correct value.".to_owned());
                }
                format!("https://{domain}")
            }
            _ => text("workos", "issuer_url").ok_or_else(|| without("workos", "issuer_url"))?,
        };
        issuers.push(ThirdParty { setting: format!("auth.third_party.{service}"), issuer });
    }
    if let Some(Value::Table(custom)) = found.get("custom") {
        for (name, settings) in custom {
            let setting = format!("auth.third_party.custom.{name}");
            let mut letters = name.chars();
            let named = letters.next().is_some_and(|first| first.is_ascii_lowercase())
                && letters.all(|letter| letter.is_ascii_lowercase() || letter.is_ascii_digit() || letter == '_');
            if !named {
                return Err(format!(
                    "Invalid config: {setting} must be named with lowercase letters, digits and underscores, starting with a letter."
                ));
            }
            let Value::Table(settings) = settings else { continue };
            if !settings.get("enabled").and_then(yes_or_no).unwrap_or(false) {
                continue;
            }
            let issuer = settings.get("issuer_url").and_then(Value::as_str).unwrap_or_default();
            if !is_issuer_address(issuer) {
                return Err(format!(
                    "Invalid config: {setting}.issuer_url must be an absolute http or https URL without credentials, a query or a fragment."
                ));
            }
            issuers.push(ThirdParty { setting, issuer: issuer.to_owned() });
        }
    }
    Ok(issuers)
}

/// The settings of `config.jsonc` as `config.toml` gives them : one which is `null` is not set.
fn table_of(settings: serde_json::Map<String, Json>) -> Table {
    settings.into_iter().filter_map(|(key, value)| Some((key, value_of(value)?))).collect()
}

/// A value of JSON as one of TOML.
fn value_of(value: Json) -> Option<Value> {
    Some(match value {
        Json::Null => return None,
        Json::Bool(flag) => Value::Boolean(flag),
        Json::Number(number) => number.as_i64().map(Value::Integer).or_else(|| number.as_f64().map(Value::Float))?,
        Json::String(text) => Value::String(text),
        Json::Array(items) => Value::Array(items.into_iter().filter_map(value_of).collect()),
        Json::Object(settings) => Value::Table(table_of(settings)),
    })
}

/// `over` merged into `under` : tables key by key, any other value replaced.
fn merge(under: &mut Table, over: Table) {
    for (key, value) in over {
        match (under.get_mut(&key), value) {
            (Some(Value::Table(below)), Value::Table(above)) => merge(below, above),
            (_, value) => {
                under.insert(key, value);
            }
        }
    }
}

/// `env(NAME)` texts replaced by the value of the environment ; one which is not set is taken away.
fn resolve_env(table: &mut Table, env: &dyn Fn(&str) -> Option<String>) {
    let keys: Vec<String> = table.keys().cloned().collect();
    for key in keys {
        let replace = match table.get_mut(&key) {
            Some(Value::Table(inner)) => {
                resolve_env(inner, env);
                None
            }
            Some(Value::Array(items)) => {
                for item in items.iter_mut() {
                    if let Value::String(text) = item
                        && let Some(name) = env_name(text)
                    {
                        *text = env(name).unwrap_or_default();
                    }
                }
                None
            }
            Some(Value::String(text)) => env_name(text).map(env),
            _ => None,
        };
        match replace {
            Some(Some(value)) => {
                table.insert(key, Value::String(value));
            }
            Some(None) => {
                table.remove(&key);
            }
            None => {}
        }
    }
}

/// The name of `env(NAME)`.
#[must_use]
pub fn env_name(text: &str) -> Option<&str> {
    let name = text.trim().strip_prefix("env(")?.strip_suffix(')')?.trim();
    (!name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')).then_some(name)
}

/// Every scalar value of `table` which a variable `<PREFIX>_<PATH>` names (the path in capitals, `_` between its keys)
/// takes that variable's value.
fn override_from_env(table: &mut Table, prefix: &str, env: &dyn Fn(&str) -> Option<String>) {
    let keys: Vec<String> = table.keys().cloned().collect();
    for key in keys {
        let name = format!("{prefix}_{}", key.to_ascii_uppercase().replace(['.', '-'], "_"));
        let Some(value) = table.get_mut(&key) else { continue };
        match value {
            Value::Table(inner) => override_from_env(inner, &name, env),
            value => {
                if let Some(found) = env(&name) {
                    *value = said_by_env(found, value);
                }
            }
        }
    }
}

/// The settings of Supabase which a file does not name, and the environment does.
fn add_from_env(table: &mut Table, env: &dyn Fn(&str) -> Option<String>) {
    for entry in crate::surface::settings() {
        if get(table, entry.name).is_some() {
            continue;
        }
        let Some(found) = env(&format!("SUPABASE_{}", entry.name.to_ascii_uppercase().replace(['.', '-'], "_"))) else {
            continue;
        };
        let like = entry.default.clone().and_then(|default| Value::try_from(default).ok());
        let value = said_by_env(found, &like.unwrap_or_else(|| Value::String(String::new())));
        let nested = entry.name.rsplit('.').fold(value, |value, key| {
            let mut table = Table::new();
            table.insert(key.to_owned(), value);
            Value::Table(table)
        });
        if let Value::Table(nested) = nested {
            merge(table, nested);
        }
    }
}

/// A value of the environment, of the kind of another one : a list is written with commas.
fn said_by_env(found: String, like: &Value) -> Value {
    match like {
        Value::Integer(_) => found.parse::<i64>().map_or(Value::String(found), Value::Integer),
        Value::Boolean(_) => match found.as_str() {
            "true" | "1" => Value::Boolean(true),
            "false" | "0" => Value::Boolean(false),
            _ => Value::String(found),
        },
        Value::Array(_) => {
            found.split(',').map(|part| Value::String(part.trim().to_owned())).collect::<Vec<_>>().into()
        }
        _ => Value::String(found),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The settings of the sample, and the same ones as older versions of the Supabase CLI wrote them.
    const SAMPLE: &str = include_str!("../../../tools/supabase_to_api_maker_project/supabase/config.jsonc");
    const SAMPLE_IN_TOML: &str = include_str!("../tests/data/teamboard_config.toml");

    fn no_env(_: &str) -> Option<String> {
        None
    }

    fn file(name: &'static str, text: &str) -> SupabaseFile {
        SupabaseFile { name, text: text.to_owned() }
    }

    /// The project of a Supabase file alone.
    fn of(name: &'static str, text: &str, env: &dyn Fn(&str) -> Option<String>) -> Result<Project, String> {
        Project::read(None, Some(&file(name, text)), env)
    }

    #[test]
    fn a_supabase_project_gives_the_defaults() {
        let project = of("config.jsonc", SAMPLE, &no_env).expect("read");
        assert!(project.from_supabase);
        assert_eq!(project.name, "teamboard");
        assert_eq!(project.admin_path, "admin");
        assert_eq!((project.port, project.panel_port, project.mail_port), (54321, 54323, 54324));
        assert_eq!(project.schemas, ["public", "graphql_public", "reporting", "pgmq_public"]);
        assert_eq!(project.extra_search_path, ["public", "extensions"]);
        assert_eq!(project.max_rows, Some(1000));
        assert_eq!(project.external_url, "http://127.0.0.1:54321");
        assert_eq!(project.text("auth.site_url"), Some("http://localhost:3000"));
        assert_eq!(project.flag("auth.enable_anonymous_sign_ins"), Some(true));
        assert_eq!(project.functions.get("hello").map(|settings| settings.verify_jwt), Some(false));
        assert_eq!(project.functions.get("task-digest").map(|settings| settings.verify_jwt), Some(true));
        assert_eq!(project.policies, PolicyMode::Native);
        assert_eq!(project.merged.get("$schema"), None, "for editors, no setting");
    }

    #[test]
    fn config_jsonc_and_config_toml_give_the_same_project() {
        let today = of("config.jsonc", SAMPLE, &no_env).expect("read");
        assert_eq!(of("config.toml", SAMPLE_IN_TOML, &no_env).expect("read"), today, "every setting, of every section");
        assert_eq!(of("config.json", SAMPLE, &no_env).expect("read"), today, "the name some projects give it");
        // With a file of the project's own over them, and the environment.
        let own = "[project]\nname = \"board\"\n\n[api]\nport = 50000\n\n[auth]\njwt_expiry = 60\n";
        let env = |name: &str| (name == "SUPABASE_AUTH_SITE_URL").then(|| "https://app.example.com".to_owned());
        let read = |name, text| Project::read(Some(own), Some(&file(name, text)), &env).expect("read");
        let today = read("config.jsonc", SAMPLE);
        assert_eq!((today.name.as_str(), today.port, today.number("auth.jwt_expiry")), ("board", 50000, Some(60)));
        assert_eq!(today.text("auth.site_url"), Some("https://app.example.com"));
        assert_eq!(read("config.toml", SAMPLE_IN_TOML), today);
    }

    #[test]
    fn the_environment_names_any_setting() {
        let env = |name: &str| {
            let said = match name {
                "SUPABASE_API_SCHEMAS" => "public, storage",
                "SUPABASE_AUTH_ENABLE_SIGNUP" => "false",
                "SUPABASE_AUTH_EMAIL_OTP_LENGTH" => "8",
                "SUPABASE_AUTH_SESSIONS_TIMEBOX" => "24h",
                "SUPABASE_AUTH_ADDITIONAL_REDIRECT_URLS" => "https://a.test/**,https://b.test",
                _ => return None,
            };
            Some(said.to_owned())
        };
        let file_of = "[api]\nschemas = [\"public\"]\n\n[auth.email]\nenable_signup = true\n";
        let project = of("config.toml", file_of, &env).expect("read");
        assert_eq!(project.schemas, ["public", "storage"], "a list of the file");
        assert_eq!(project.flag("auth.enable_signup"), Some(false), "what the file does not name");
        assert_eq!(project.flag("auth.email.enable_signup"), Some(true), "the rest of the file stays");
        assert_eq!(
            (project.number("auth.email.otp_length"), project.text("auth.sessions.timebox")),
            (Some(8), Some("24h"))
        );
        let urls = project.merged["auth"]["additional_redirect_urls"].as_array().expect("a list");
        assert_eq!(urls.len(), 2);
    }

    #[test]
    fn comments_and_a_comma_after_the_last_value_are_read() {
        // The byte order mark some editors write, both kinds of comments, texts which look like comments, a comma after
        // the last value of a list and of an object, a setting which is null.
        let text = "\u{feff}// made by `supabase init`\n/* and changed\n   by a person, */\n{\n\
            \"$schema\": \"https://supabase.com/schemas/config/v1.json\",\n\
            \"project_id\": \"demo\", // its name\n\
            \"api\": {\n  \"port\": 54399, /* not 54321 */\n  \"schemas\": [\"public\", \"reporting\",],\n  \"max_rows\": 1e3,\n},\n\
            \"auth\": {\n  \"site_url\": \"https://app.example.com/*/a // b\",\n  \"external_url\": null,\n\
              \"email\": { \"enabled\": false, \"max_frequency\": \"1s\" },\n\
              \"sms\": { \"template\": \"Le code \\\"TeamBoard\\\" \\u00e9tait \\/ {{ .Code }}\", \"test_otp\": { \"15550001111\": \"123456\" }, },\n},\n\
            \"functions\": { \"on-comment\": { \"verify_jwt\": false, \"static_files\": [\"./a.html\"] } },\n\
            }\n// the end";
        let project = of("config.jsonc", text, &no_env).expect("read");
        assert_eq!((project.name.as_str(), project.port, project.max_rows), ("demo", 54399, Some(1000)));
        assert_eq!(project.schemas, ["public", "reporting"]);
        assert_eq!(project.text("auth.site_url"), Some("https://app.example.com/*/a // b"));
        assert_eq!(get(&project.merged, "auth.external_url"), None, "null is not set");
        assert_eq!(project.flag("auth.email.enabled"), Some(false));
        assert_eq!(project.text("auth.sms.template"), Some("Le code \"TeamBoard\" était / {{ .Code }}"));
        assert_eq!(project.text("auth.sms.test_otp.15550001111"), Some("123456"));
        let function = project.functions.get("on-comment").expect("the function");
        assert!(!function.verify_jwt && function.enabled);
        assert_eq!(function.static_files, ["./a.html"]);
        // What it does not name is as in a new project : the ports of the Supabase CLI, which its experimental stack
        // leaves out of the file.
        assert!(project.from_supabase);
        assert_eq!((project.panel_port, project.mail_port), (SUPABASE_PANEL_PORT, MAIL_PORT));
        let bare = of("config.jsonc", "{ \"project_id\": \"bare\" }", &no_env).expect("read");
        assert_eq!((bare.port, bare.panel_port, bare.mail_port), (54321, 54323, 54324));
    }

    #[test]
    fn a_number_and_a_yes_or_no_may_come_from_the_environment() {
        let env = |name: &str| match name {
            "API_PORT" => Some("54399".to_owned()),
            "YES" => Some("true".to_owned()),
            "NO" => Some("0".to_owned()),
            "WORD" => Some("soon".to_owned()),
            _ => None,
        };
        let in_toml = "[api]\nport = \"env(API_PORT)\"\nmax_rows = \"200\"\n\n[db]\nport = 1e3\n\n\
            [auth]\nenable_signup = \"env(NO)\"\nenable_anonymous_sign_ins = \"env(YES)\"\n\
            enable_manual_linking = \"env(WORD)\"\njwt_expiry = \"env(WORD)\"\n\n\
            [functions.hello]\nverify_jwt = \"env(NO)\"\n\n[functions.off]\nenabled = \"env(NO)\"\n";
        let in_json = r#"{
            "api": { "port": "env(API_PORT)", "max_rows": "200" },
            "db": { "port": 1e3 },
            "auth": {
                "enable_signup": "env(NO)", "enable_anonymous_sign_ins": "env(YES)",
                "enable_manual_linking": "env(WORD)", "jwt_expiry": "env(WORD)",
            },
            "functions": { "hello": { "verify_jwt": "env(NO)" }, "off": { "enabled": "env(NO)" } },
        }"#;
        let project = of("config.jsonc", in_json, &env).expect("read");
        assert_eq!(of("config.toml", in_toml, &env).expect("read"), project);
        assert_eq!((project.port, project.max_rows, project.number("db.port")), (54399, Some(200), Some(1000)));
        assert_eq!(project.external_url, "http://127.0.0.1:54399");
        assert_eq!(project.flag("auth.enable_signup"), Some(false));
        assert_eq!(project.flag("auth.enable_anonymous_sign_ins"), Some(true));
        assert!(!project.functions["hello"].verify_jwt && !project.functions["off"].enabled);
        // A text which is neither is not guessed.
        assert_eq!((project.flag("auth.enable_manual_linking"), project.number("auth.jwt_expiry")), (None, None));
        // API Maker's own file too, with a port of Docker.
        let own = "[db]\ndocker = { port = \"env(API_PORT)\" }\n\n[redis]\ndocker = { port = \"env(API_PORT)\" }\n";
        let project = Project::read(Some(own), None, &env).expect("read");
        assert_eq!(project.db_docker.map(|docker| docker.port), Some(54399));
        assert_eq!(project.redis_docker.map(|docker| docker.port), Some(54399));
        // A port which is none is still refused.
        let refused = of("config.jsonc", r#"{ "api": { "port": "99999" } }"#, &env).expect_err("no port");
        assert_eq!(refused, "api.port is no port : 99999");
    }

    #[test]
    fn a_settings_file_which_can_not_be_read_is_named_with_the_place() {
        let refused = |name, text| of(name, text, &no_env).expect_err("refused");
        let said = refused("config.jsonc", "{\n  \"project_id\": \"x\"\n  \"api\": {}\n}\n");
        assert_eq!(said, "supabase/config.jsonc : expected comma at line 3 column 3");
        assert!(refused("config.json", "").starts_with("supabase/config.json : EOF"), "an empty file");
        assert!(refused("config.jsonc", "// nothing yet\n").starts_with("supabase/config.jsonc : EOF"));
        assert_eq!(refused("config.jsonc", "[1]"), "supabase/config.jsonc : its settings are one object, { … }");
        // Each file is read as what its name says.
        assert!(refused("config.toml", "{ \"project_id\": \"x\" }").starts_with("supabase/config.toml : "));
        assert!(refused("config.jsonc", "project_id = \"x\"").starts_with("supabase/config.jsonc : "));
    }

    #[test]
    fn the_project_s_own_file_wins_and_env_values_are_read() {
        let own = r#"
[project]
name = "board"
admin_path = "team"

[api]
port = 50000

[db]
url = "env(MY_DB_URL)"

[redis]
docker = true

[auth]
site_url = "env(SITE)"
jwt_secret = "env(NOT_SET)"

[policies]
mode = "hooks"

[secrets]
env = ["STRIPE_*", "OPENAI_API_KEY"]
"#;
        let env = |name: &str| match name {
            "MY_DB_URL" => Some("postgres://u:p@h:5/db".to_owned()),
            "SITE" => Some("https://app.example.com".to_owned()),
            "SUPABASE_AUTH_JWT_EXPIRY" => Some("7200".to_owned()),
            _ => None,
        };
        let project = Project::read(Some(own), Some(&file("config.jsonc", SAMPLE)), &env).expect("read");
        assert_eq!(project.name, "board");
        assert_eq!(project.admin_path, "team");
        assert_eq!(project.port, 50000);
        assert_eq!(project.panel_port, 54323);
        assert_eq!(project.db_url.as_deref(), Some("postgres://u:p@h:5/db"));
        assert_eq!(project.redis_docker, Some(DockerRedis { image: REDIS_IMAGE.to_owned(), port: 6379 }));
        assert_eq!(project.text("auth.site_url"), Some("https://app.example.com"));
        assert_eq!(project.text("auth.jwt_secret"), None);
        assert_eq!(project.number("auth.jwt_expiry"), Some(7200));
        assert_eq!(project.policies, PolicyMode::Hooks);
        assert!(project.env_allowed("STRIPE_KEY"));
        assert!(project.env_allowed("OPENAI_API_KEY"));
        assert!(project.env_allowed("SUPABASE_URL"));
        assert!(!project.env_allowed("HOME"));
    }

    #[test]
    fn a_project_alone_has_api_maker_s_ports() {
        let project = Project::read(Some("[project]\nname = \"alone\"\n"), None, &no_env).expect("read");
        assert!(!project.from_supabase);
        assert_eq!((project.port, project.panel_port), (API_PORT, PANEL_PORT));
        // As Supabase : `/graphql/v1` answers with no setting.
        assert_eq!(project.schemas, ["public", "graphql_public"]);
        assert_eq!(project.max_rows, None, "the limit of Supabase is for its projects");
        // Schemas a project names are its own : `graphql_public` is not added to them.
        let project =
            Project::read(Some("[api]\nschemas = [\"public\", \"reporting\"]\n"), None, &no_env).expect("read");
        assert_eq!(project.schemas, ["public", "reporting"]);
    }

    #[test]
    fn a_project_of_this_machine_is_told_from_one_of_the_internet() {
        let project = |url: &str| {
            let own = format!("[api]\nexternal_url = \"{url}\"\n");
            Project::read(Some(&own), None, &|_| None).expect("read")
        };
        for url in [
            "http://127.0.0.1:54321",
            "http://localhost:54321/",
            "http://[::1]:54321",
            "http://192.168.1.20:54321",
            "http://10.0.2.2:54321",
            "http://172.20.0.4",
            "http://[fd00::12]:8000",
            "https://app.localhost",
            "http://my-mac.local:54321",
            "http://engine:54321",
            "http://host.docker.internal:54321",
            "https://team.test",
        ] {
            assert!(project(url).is_local(), "{url}");
        }
        for url in [
            "https://api.example.com",
            "https://example.com:8443/base",
            "http://203.0.113.9:54321",
            "http://172.32.0.1",
            "http://[2001:db8::1]:54321",
            "https://local.example.com",
            "https://localhost.example.com",
        ] {
            assert!(!project(url).is_local(), "{url}");
        }
        // Without an address of its own : this machine.
        assert!(Project::read(None, None, &|_| None).expect("read").is_local());
        // The catcher holds codes : only `[mail] bind` opens it.
        assert_eq!(project("https://api.example.com").mail_bind, "127.0.0.1");
        let said = Project::read(Some("[mail]\nbind = \"10.0.0.4\"\n"), None, &|_| None).expect("read");
        assert_eq!(said.mail_bind, "10.0.0.4");
    }

    #[test]
    fn a_new_project_has_the_defaults_of_the_supabase_cli() {
        let project = of("config.jsonc", "{ \"project_id\": \"bare\" }", &no_env).expect("read");
        assert!(project.api_enabled && project.auto_expose_new_tables && project.seed_enabled);
        assert_eq!(project.seed_paths, ["./seed.sql"]);
        assert_eq!(project.max_rows, Some(1000));
        let unlimited = of("config.toml", "[api]\nmax_rows = 0\n", &no_env).expect("read");
        assert_eq!(unlimited.max_rows, None);
        assert!(project.vault.is_empty() && project.buckets.is_empty() && project.third_party.is_empty());
        // The sample says the same in both of its forms.
        let sample = of("config.jsonc", SAMPLE, &no_env).expect("read");
        assert!(sample.api_enabled && sample.auto_expose_new_tables && sample.seed_enabled);
        assert_eq!(of("config.toml", SAMPLE_IN_TOML, &no_env).expect("read").seed_paths, sample.seed_paths);
    }

    #[test]
    fn the_switches_of_the_data_api_are_read_from_both_files_and_the_environment() {
        let env = |name: &str| (name == "EXPOSE").then(|| "false".to_owned());
        let in_json = r#"{ "api": { "enabled": false, "auto_expose_new_tables": "env(EXPOSE)" } }"#;
        let in_toml = "[api]\nenabled = false\nauto_expose_new_tables = \"env(EXPOSE)\"\n";
        let project = of("config.jsonc", in_json, &env).expect("read");
        assert!(!project.api_enabled && !project.auto_expose_new_tables);
        assert_eq!(of("config.toml", in_toml, &env).expect("read"), project);
        // API Maker's own file may turn them back on.
        let own = "[api]\nenabled = true\n";
        let project = Project::read(Some(own), Some(&file("config.jsonc", in_json)), &env).expect("read");
        assert!(project.api_enabled && !project.auto_expose_new_tables);
        // A text which is no yes or no keeps the default.
        let project = of("config.jsonc", r#"{ "api": { "enabled": "env(NOT_SET)" } }"#, &no_env).expect("read");
        assert!(project.api_enabled);
    }

    #[test]
    fn the_seed_is_turned_off_or_made_of_several_files() {
        let off = of("config.jsonc", r#"{ "db": { "seed": { "enabled": false } } }"#, &no_env).expect("read");
        assert!(!off.seed_enabled);
        assert_eq!(off.seed_paths, ["./seed.sql"], "the files are still named");
        let many = r#"{ "db": { "seed": { "sql_paths": ["./seeds/*.sql", "./more.sql", "./data"] } } }"#;
        let many = of("config.jsonc", many, &no_env).expect("read");
        assert!(many.seed_enabled);
        assert_eq!(many.seed_paths, ["./seeds/*.sql", "./more.sql", "./data"]);
        let none = of("config.toml", "[db.seed]\nsql_paths = []\n", &no_env).expect("read");
        assert!(none.seed_paths.is_empty(), "an empty list names no file");
    }

    #[test]
    fn the_secrets_of_vault_take_their_values_from_the_environment() {
        let env = |name: &str| match name {
            "SECRET_VALUE" => Some("s3cr3t".to_owned()),
            "EMPTY" => Some(String::new()),
            _ => None,
        };
        let in_json = r#"{ "db": { "vault": {
            "secret_key": "env(SECRET_VALUE)", "plain": "as written", "number": 42,
            "unset": "env(NOT_SET)", "empty": "env(EMPTY)"
        } } }"#;
        let project = of("config.jsonc", in_json, &env).expect("read");
        let expected: BTreeMap<String, String> = [("number", "42"), ("plain", "as written"), ("secret_key", "s3cr3t")]
            .into_iter()
            .map(|(name, value)| (name.to_owned(), value.to_owned()))
            .collect();
        assert_eq!(project.vault, expected, "a variable which is not set, or empty, gives no secret");
        let in_toml = "[db.vault]\nsecret_key = \"env(SECRET_VALUE)\"\nplain = \"as written\"\nnumber = 42\nunset = \"env(NOT_SET)\"\nempty = \"env(EMPTY)\"\n";
        assert_eq!(of("config.toml", in_toml, &env).expect("read").vault, expected);
    }

    #[test]
    fn buckets_are_read_as_written() {
        let in_json = r#"{ "storage": { "buckets": {
            "images": { "public": true, "file_size_limit": "5MB", "allowed_mime_types": ["image/png", "image/*"],
                        "objects_path": "./images", "objects_metadata_path": "./images.json" },
            "plain": {},
            "bytes": { "file_size_limit": 1024 }
        } } }"#;
        let project = of("config.jsonc", in_json, &no_env).expect("read");
        assert_eq!(
            project.buckets,
            [
                Bucket {
                    name: "bytes".to_owned(),
                    public: None,
                    file_size_limit: Some("1024".to_owned()),
                    allowed_mime_types: Vec::new(),
                    objects_path: None,
                    objects_metadata_path: None,
                },
                Bucket {
                    name: "images".to_owned(),
                    public: Some(true),
                    file_size_limit: Some("5MB".to_owned()),
                    allowed_mime_types: vec!["image/png".to_owned(), "image/*".to_owned()],
                    objects_path: Some("./images".to_owned()),
                    objects_metadata_path: Some("./images.json".to_owned()),
                },
                Bucket {
                    name: "plain".to_owned(),
                    public: None,
                    file_size_limit: None,
                    allowed_mime_types: Vec::new(),
                    objects_path: None,
                    objects_metadata_path: None,
                },
            ]
        );
        let in_toml = "[storage.buckets.images]\npublic = true\nfile_size_limit = \"5MB\"\nallowed_mime_types = [\"image/png\", \"image/*\"]\nobjects_path = \"./images\"\nobjects_metadata_path = \"./images.json\"\n\n[storage.buckets.plain]\n\n[storage.buckets.bytes]\nfile_size_limit = 1024\n";
        assert_eq!(of("config.toml", in_toml, &no_env).expect("read").buckets, project.buckets);
    }

    #[test]
    fn the_issuers_of_other_services_are_made_as_the_supabase_cli_makes_them() {
        let issuers = |text: &str| {
            let project = of("config.jsonc", text, &no_env).expect("read");
            project.third_party.into_iter().map(|issuer| (issuer.setting, issuer.issuer)).collect::<Vec<_>>()
        };
        let one = |setting: &str, issuer: &str| vec![(setting.to_owned(), issuer.to_owned())];
        assert_eq!(
            issuers(r#"{ "auth": { "third_party": { "firebase": { "enabled": true, "project_id": "my-app" } } } }"#),
            one("auth.third_party.firebase", "https://securetoken.google.com/my-app")
        );
        assert_eq!(
            issuers(r#"{ "auth": { "third_party": { "auth0": { "enabled": true, "tenant": "acme" } } } }"#),
            one("auth.third_party.auth0", "https://acme.auth0.com")
        );
        assert_eq!(
            issuers(
                r#"{ "auth": { "third_party": { "auth0": { "enabled": true, "tenant": "acme", "tenant_region": "eu" } } } }"#
            ),
            one("auth.third_party.auth0", "https://acme.eu.auth0.com")
        );
        assert_eq!(
            issuers(
                r#"{ "auth": { "third_party": { "aws_cognito": { "enabled": true, "user_pool_id": "eu-west-1_Ab", "user_pool_region": "eu-west-1" } } } }"#
            ),
            one("auth.third_party.aws_cognito", "https://cognito-idp.eu-west-1.amazonaws.com/eu-west-1_Ab")
        );
        for domain in ["clerk.example.com", "clerk.app.example.co.uk", "happy-cat-12.clerk.accounts.dev"] {
            let text = format!(
                r#"{{ "auth": {{ "third_party": {{ "clerk": {{ "enabled": true, "domain": "{domain}" }} }} }} }}"#
            );
            assert_eq!(issuers(&text), one("auth.third_party.clerk", &format!("https://{domain}")), "{domain}");
        }
        assert_eq!(
            issuers(
                r#"{ "auth": { "third_party": { "workos": { "enabled": true, "issuer_url": "https://api.workos.com/user_management/client_1" } } } }"#
            ),
            one("auth.third_party.workos", "https://api.workos.com/user_management/client_1")
        );
        // Several issuers of one's own, beside one service ; one which is off is no issuer.
        let custom = r#"{ "auth": { "third_party": {
            "firebase": { "enabled": true, "project_id": "my-app" },
            "custom": {
                "keycloak": { "enabled": true, "issuer_url": "https://login.example.com/realms/team" },
                "old_one": { "enabled": false, "issuer_url": "nothing to check" },
                "zitadel2": { "enabled": true, "issuer_url": "http://127.0.0.1:8080" }
            }
        } } }"#;
        assert_eq!(
            issuers(custom),
            [
                ("auth.third_party.firebase", "https://securetoken.google.com/my-app"),
                ("auth.third_party.custom.keycloak", "https://login.example.com/realms/team"),
                ("auth.third_party.custom.zitadel2", "http://127.0.0.1:8080"),
            ]
            .map(|(setting, issuer)| (setting.to_owned(), issuer.to_owned()))
        );
        // Off, or not named : none. The same from config.toml.
        assert!(issuers(r#"{ "auth": { "third_party": { "firebase": { "enabled": false } } } }"#).is_empty());
        let in_toml = "[auth.third_party.firebase]\nenabled = true\nproject_id = \"my-app\"\n";
        assert_eq!(of("config.toml", in_toml, &no_env).expect("read").third_party.len(), 1);
    }

    #[test]
    fn a_wrong_issuer_is_refused_in_the_words_of_the_supabase_cli() {
        let refused = |text: &str| of("config.jsonc", text, &no_env).expect_err("refused");
        assert_eq!(
            refused(
                r#"{ "auth": { "third_party": { "firebase": { "enabled": true, "project_id": "a" }, "clerk": { "enabled": true, "domain": "clerk.example.com" } } } }"#
            ),
            "Invalid config: Only one third_party provider allowed to be enabled at a time."
        );
        for (service, missing, text) in [
            ("firebase", "project_id", r#"{ "firebase": { "enabled": true } }"#),
            ("auth0", "tenant", r#"{ "auth0": { "enabled": true, "tenant_region": "eu" } }"#),
            ("cognito", "user_pool_id", r#"{ "aws_cognito": { "enabled": true, "user_pool_region": "eu-west-1" } }"#),
            ("cognito", "user_pool_region", r#"{ "aws_cognito": { "enabled": true, "user_pool_id": "x" } }"#),
            ("clerk", "domain", r#"{ "clerk": { "enabled": true } }"#),
            ("workos", "issuer_url", r#"{ "workos": { "enabled": true, "issuer_url": "" } }"#),
        ] {
            let said = refused(&format!(r#"{{ "auth": {{ "third_party": {text} }} }}"#));
            assert_eq!(said, format!("Invalid config: auth.third_party.{service} is enabled but without a {missing}."));
        }
        for domain in ["example.com", "clerk.example", "Clerk.example.com", "accounts.dev", ".clerk.accounts.dev"] {
            let said = refused(&format!(
                r#"{{ "auth": {{ "third_party": {{ "clerk": {{ "enabled": true, "domain": "{domain}" }} }} }} }}"#
            ));
            assert!(said.starts_with("Invalid config: auth.third_party.clerk has invalid domain"), "{domain} : {said}");
        }
        assert_eq!(
            refused(
                r#"{ "auth": { "third_party": { "custom": { "My-Login": { "enabled": true, "issuer_url": "https://a.example.com" } } } } }"#
            ),
            "Invalid config: auth.third_party.custom.My-Login must be named with lowercase letters, digits and underscores, starting with a letter."
        );
        for url in [
            "",
            "ftp://a.example.com",
            "https://user:pass@a.example.com",
            "https://a.example.com/?x=1",
            "https://a.example.com/#me",
            "https://a example.com",
            "a.example.com",
        ] {
            let said = refused(&format!(
                r#"{{ "auth": {{ "third_party": {{ "custom": {{ "mine": {{ "enabled": true, "issuer_url": "{url}" }} }} }} }} }}"#
            ));
            assert_eq!(
                said,
                "Invalid config: auth.third_party.custom.mine.issuer_url must be an absolute http or https URL without credentials, a query or a fragment.",
                "{url}"
            );
        }
    }

    #[test]
    fn wrong_values_are_refused() {
        assert!(Project::read(Some("[policies]\nmode = \"sometimes\"\n"), None, &no_env).is_err());
        assert!(Project::read(Some("[api]\nport = 99999\n"), None, &no_env).is_err());
        assert!(Project::read(Some("not toml ["), None, &no_env).is_err());
        assert_eq!(env_name("env(SUPABASE_DB_URL)"), Some("SUPABASE_DB_URL"));
        assert_eq!(env_name("env( A_B )"), Some("A_B"));
        assert_eq!(env_name("plain"), None);
    }
}
