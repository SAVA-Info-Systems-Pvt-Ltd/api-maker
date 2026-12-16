//! The `am` settings block, typed.
//!
//! Field names are the ones of the block (`mongo_db_connection`, `BE_HOST_PORT`, `redisInternal`), which existing
//! `.env` files and deployments address. A key this block does not have is read and left alone : the settings an older
//! version had and this one does not use any more (`processTitle`, `wsPort`, `cpuCount`, `docker`...) do not keep a
//! server from starting.

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

/// The whole `am` block.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AmSettings {
    /// Version of API Maker, shown on the dashboard.
    pub version: String,
    /// Name of this server, shown on the dashboard.
    pub server_name: String,
    /// Port of the HTTP API, and of the web sockets.
    pub port: u16,
    /// The project folder this server runs (`api_maker/` of an app, `api_maker_be project start`) : its `config.toml`
    /// turns on the Supabase-compatible endpoints (`/rest/v1`, `/auth/v1`…). Empty : none.
    pub project: String,
    /// The variables of the environment of this server which the code of its accounts reads as secrets
    /// (`g.sys.system.getSecret('NAME')`, after the default secret of the account) : names, or prefixes ending with
    /// `*`, separated by commas (`STRIPE_*,OPENAI_API_KEY`). Empty : none. Only who runs the server sets it : the
    /// code of an account never reads a variable which is not listed here.
    pub secrets_from_environment: String,
    /// Where the admin panel reaches this backend : `http://__ip_address__:48246` or `https://example.com`.
    #[serde(rename = "BE_HOST_PORT")]
    pub be_host_port: String,
    // The web sockets are on the port of the APIs : the admin panel reaches them at the address of
    // `BE_HOST_PORT`, with `ws` or `wss`.
    /// Path of the process log file.
    pub log_file_path: String,
    /// Connection string of the MongoDB database which holds API Maker's own data : the store when `dataStore` is
    /// empty.
    #[serde(rename = "mongo_db_connection")]
    pub mongo_db_connection: String,
    /// The store of API Maker's own data : `sqlite:data/api_maker.db` (embedded, a file next to `.env`, relative to
    /// `--appRoot`) or `mongodb://…`. Empty : `mongo_db_connection` is the store, else [`DEFAULT_STORE`].
    pub data_store: String,
    /// How an embedded store works : its page cache, how long a write waits for another process, its reading
    /// connections.
    pub store_options: StoreOptions,
    /// API logs.
    pub logs: Logs,
    /// Redis holding API Maker's internal data : schedules, counters, locks.
    pub redis_internal: Redis,
    /// Redis holding cached responses and the keys of the users. The one of the deployment settings of the root user
    /// wins over it (`externalRedisSettingsJsonString`).
    pub redis_external: Option<Redis>,
    /// The admin panel this server serves itself, on a port of its own.
    pub admin_panel: AdminPanel,
    /// Secret of the data exchanged with the admin panel.
    pub pass_communication: String,
    /// Secret the tokens are signed with.
    #[serde(rename = "passJWT")]
    pub pass_jwt: String,
    /// Secret of the encrypted fields stored in the database.
    #[serde(rename = "passDBEncryptDecrypt")]
    pub pass_db_encrypt_decrypt: String,
    /// What is encrypted for API Maker's own database is written sealed (`am_crypto::v2`), which a Node.js backend
    /// does not read. Off, it is written as that backend writes it. Both are read.
    #[serde(deserialize_with = "lenient_bool")]
    pub sealed_secrets: bool,
    /// Options of the tokens API Maker signs.
    pub jwt_options: JwtOptions,
    /// How long encrypted payloads from a frontend stay valid, in seconds.
    pub fe_transfer_data_validity_in_seconds_default: u64,
    /// How long a refresh token stays valid, in seconds.
    #[serde(rename = "refreshTokenValidForS")]
    pub refresh_token_valid_for_s: u64,
    /// File of the users imported into an empty database.
    pub import_default_users: String,
    /// Responses longer than this many bytes are compressed.
    pub compress_threshold: u64,
    /// Largest request body which is kept in memory while its request is answered, in bytes.
    pub body_limit: u64,
    /// Largest form of several parts, in bytes : its files are written to the folder of the uploads as they arrive.
    pub upload_limit: u64,
    /// Most files of one form.
    pub upload_max_files: u64,
    /// The memory the bodies which are read at the same time may take together, in bytes. 0 : no limit.
    pub body_memory_limit: u64,
    /// Most connections which are open at the same time. 0 : as many as the open files of the process allow.
    pub max_connections: u64,
    /// The most of the memory of the machine the kernel may give its TCP connections together once this server
    /// raised it for its own connections (`net.ipv4.tcp_mem` of Linux), in percent. 0 : it is left as it is.
    pub tcp_memory_percent: u64,
    /// Sandboxes user code runs in.
    pub sandbox: Sandbox,
    /// The SSR websites : the threads which render their pages, what a render may take, the cache of their pages.
    pub ssr: Ssr,
    /// Values given to what API Maker creates for a new admin.
    pub default_creation: DefaultCreation,
    /// Time zone of the built-in cron jobs. Empty means the one of the server.
    #[serde(rename = "cron_job_time_zone")]
    pub cron_job_time_zone: String,
    /// Most test user names read from a table when a schema gives no count.
    #[serde(rename = "maximum_test_user_count")]
    pub maximum_test_user_count: u64,
    /// In-memory cache of the users behind database tokens.
    pub db_token_cache: DbTokenCache,
    /// Database defaults.
    pub db: Db,
    /// Cron of the job which removes old uploaded files.
    pub uploaded_file_cleaning_scheduler_cron: String,
    /// Uploaded files older than this many seconds are removed.
    pub uploaded_file_remove_older_than_this_time_in_seconds: u64,
}

/// The admin panel (built) this server serves on a port of its own : nothing is served when no
/// folder is named. The address of this backend and the version are put into the panel as it is sent.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AdminPanel {
    /// The folder of the built panel : its `index.html` and its bundles.
    pub folder: String,
    /// The port it is served on.
    pub port: u16,
}

/// API logs.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Logs {
    /// Whether API calls are logged.
    #[serde(deserialize_with = "lenient_bool")]
    pub enable_logs: bool,
    /// Connection string of the MongoDB database the logs go to : the store of the logs when `dataStore` is empty.
    #[serde(rename = "mongo_db_connection_logs")]
    pub mongo_db_connection_logs: String,
    /// The store of the logs : `sqlite:data/api_maker_logs.db` or `mongodb://…`. Empty : `mongo_db_connection_logs`,
    /// else next to the main data (a file of its own beside an embedded store, the same database on MongoDB).
    pub data_store: String,
    /// Cron of the job which removes old logs.
    pub log_remove_scheduler_interval: String,
    /// Most logs kept.
    pub max_logs_count: u64,
}

/// A Redis server or cluster.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Redis {
    /// One node is a single server, several are the nodes of a cluster.
    pub nodes: Vec<RedisNode>,
    /// Lifetime of every cached value, in seconds.
    pub redis_value_expire_in_seconds: Option<u64>,
    /// Longest response kept in the cache, in characters.
    pub max_chars_res_to_cache: Option<u64>,
    /// Console output of user code kept per user, in characters.
    pub max_chars_to_store_in_console_logs: Option<u64>,
}

/// One Redis node.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct RedisNode {
    /// Port of the node.
    pub port: u16,
    /// Host of the node.
    pub host: String,
    /// Password, empty for none.
    #[serde(deserialize_with = "null_as_default")]
    pub pass: String,
}

/// Options of the tokens API Maker signs. Only what API Maker itself reads is typed.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct JwtOptions {
    /// Lifetime of a token, in seconds.
    pub expires_in: u64,
    /// Issuer written into every token.
    pub issuer: String,
    /// Signing algorithm. Unset means HS256.
    pub algorithm: Option<String>,
    /// Audience written into every token.
    pub audience: Option<Value>,
    /// Subject written into every token.
    pub subject: Option<String>,
    /// Key id written into the header of every token.
    pub keyid: Option<String>,
}

/// Sandboxes user code runs in.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Sandbox {
    /// Names of the sandbox images.
    pub image_name: ImageName,
    /// A request which does not come back from its sandbox within this many milliseconds times out.
    pub sandbox_req_timeout: u64,
    // The sandboxes an account has on a server are set in its Sandbox settings (`settings.sandbox.sandboxCount` and
    // `servers` of the admin user), not here.
    /// Memory limit of the JavaScript heap of a sandbox, in MB.
    #[serde(rename = "sandboxMaxOldSpaceMB")]
    pub sandbox_max_old_space_mb: Option<u64>,
    /// A sandbox unused for this many minutes is removed : 0 never, half a minute at the least. Fractions are allowed.
    /// The default of the accounts : each can set its own in its Sandbox settings, for every server or for one.
    pub remove_sandbox_inactive_since_minutes: f64,
    /// Whether code of an account which needs nothing of a sandbox (a hook which only reads and changes its request)
    /// runs in the server itself : `false` runs every piece of code in its sandbox. Unset : on.
    #[serde(default, deserialize_with = "lenient_flag")]
    pub code_in_server: Option<bool>,
}

/// The SSR websites (`/ssr/<apiPath>/<website>`) : the threads which render their pages, what a render may take, the
/// cache of their pages. A website can ask for less or more of what a render may take in its `site.config.ts`
/// (`limits`).
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Ssr {
    /// Threads which render pages. 0 : one per core of the machine.
    pub threads: u32,
    /// The memory of the engine of one website on one thread, in MB.
    pub memory_mb: u32,
    /// The time the code of one render may run, in milliseconds : the waits for the databases do not count.
    pub cpu_ms: u32,
    /// The time one render may take in all, the waits for the databases counted, in milliseconds.
    pub timeout_ms: u32,
    /// The memory of the answers of pages each process keeps, in MB.
    pub cache_mb: u32,
    /// The engines one thread keeps : the one used longest ago goes for a new one.
    pub engines_per_thread: u32,
}

impl Default for Ssr {
    fn default() -> Self {
        Self { threads: 0, memory_mb: 64, cpu_ms: 2_000, timeout_ms: 30_000, cache_mb: 64, engines_per_thread: 64 }
    }
}

/// Names of the sandbox images.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ImageName {
    /// Image of the Node.js sandbox.
    pub sandbox_node: String,
}

/// Values given to what API Maker creates for a new admin.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DefaultCreation {
    /// Password of the default API user.
    pub api_user_pass: String,
}

/// In-memory cache of the users behind database tokens.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DbTokenCache {
    /// Seconds a user row is trusted. `0` reads the table on every call.
    pub ttl_seconds: u64,
    /// Most rows kept.
    pub max_entries: u64,
}

impl Default for DbTokenCache {
    fn default() -> Self {
        Self { ttl_seconds: 60, max_entries: 100_000 }
    }
}

/// How an embedded store works (`storeOptions`) : hidden settings with their defaults.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct StoreOptions {
    /// The page cache of the writing connection, in kilobytes.
    pub cache_kb: u32,
    /// How long a write waits for another process which holds the file, in milliseconds.
    pub busy_timeout_ms: u32,
    /// How many reading connections the store keeps.
    pub readers: u32,
}

impl Default for StoreOptions {
    fn default() -> Self {
        Self { cache_kb: 4_096, busy_timeout_ms: 5_000, readers: 3 }
    }
}

/// The store of API Maker's own data when the settings name none : an embedded file next to `.env`.
pub const DEFAULT_STORE: &str = "sqlite:data/api_maker.db";

impl AmSettings {
    /// The URL of the store of API Maker's own data : `dataStore`, else `mongo_db_connection`, else [`DEFAULT_STORE`].
    #[must_use]
    pub fn store_url(&self) -> &str {
        [&self.data_store, &self.mongo_db_connection]
            .into_iter()
            .map(|url| url.trim())
            .find(|url| !url.is_empty())
            .unwrap_or(DEFAULT_STORE)
    }
}

impl Logs {
    /// The URL of the store of the logs, when one is set : `logs.dataStore`, else `logs.mongo_db_connection_logs`.
    #[must_use]
    pub fn store_url(&self) -> Option<&str> {
        [&self.data_store, &self.mongo_db_connection_logs].into_iter().map(|url| url.trim()).find(|url| !url.is_empty())
    }
}

/// Database defaults.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct Db {
    /// Defaults of every database type.
    pub common: DbCommon,
    /// Defaults of MongoDB.
    pub mongo: DbMongo,
}

/// Defaults of every database type.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct DbCommon {
    /// Minutes between clean-ups of unused connection pools.
    #[serde(rename = "cleanPoolInMinutes")]
    pub clean_pool_in_minutes: u64,
}

/// Defaults of MongoDB.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct DbMongo {
    /// Port used when a connection names none.
    pub default_port: u16,
    /// Database users are authenticated against.
    pub admin_db_name: String,
    /// Collection created with a new database.
    pub default_first_collection_name: String,
}

/// A flag set through the environment arrives as text : `true` and `false` in any case are read as the flag, and
/// empty text (what a `false` argument falls back to) as `false`.
fn lenient_bool<'de, D>(deserializer: D) -> Result<bool, D::Error>
where
    D: Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum FlagOrText {
        Flag(bool),
        Text(String),
    }

    match Option::<FlagOrText>::deserialize(deserializer)? {
        None => Ok(false),
        Some(FlagOrText::Flag(flag)) => Ok(flag),
        Some(FlagOrText::Text(text)) => match text.trim().to_ascii_lowercase().as_str() {
            "true" => Ok(true),
            "false" | "" => Ok(false),
            _ => Err(serde::de::Error::custom(format!("'{text}' is not true or false"))),
        },
    }
}

/// [`lenient_bool`] for a flag which may be left unsaid : nothing, `null` and empty text say nothing.
fn lenient_flag<'de, D>(deserializer: D) -> Result<Option<bool>, D::Error>
where
    D: Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum FlagOrText {
        Flag(bool),
        Text(String),
    }

    match Option::<FlagOrText>::deserialize(deserializer)? {
        None => Ok(None),
        Some(FlagOrText::Flag(flag)) => Ok(Some(flag)),
        Some(FlagOrText::Text(text)) => match text.trim().to_ascii_lowercase().as_str() {
            "true" => Ok(Some(true)),
            "false" => Ok(Some(false)),
            "" => Ok(None),
            _ => Err(serde::de::Error::custom(format!("'{text}' is not true or false"))),
        },
    }
}

/// `null` reads as the default of the type, like a missing field does.
fn null_as_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}
