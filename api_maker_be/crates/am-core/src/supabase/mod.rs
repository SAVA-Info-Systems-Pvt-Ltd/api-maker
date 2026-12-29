//! The Supabase-compatible endpoints of a project : `/rest/v1` (PostgREST), `/graphql/v1` (pg_graphql), `/auth/v1`
//! (GoTrue), `/storage/v1`, `/realtime/v1` and `/functions/v1`. Every Supabase SDK works against them unchanged.
//!
//! They are on when the server runs a project folder (`am__project`, `api_maker_be project start`) : its
//! `config.toml` (with the defaults of the settings of a `supabase/` beside it) says the database, the ports and the keys
//! ([`Context`]). The protocols themselves are in the crate `am-supabase` ; this module does their I/O : the database
//! (one pool, the role of each caller set in its transaction), the store of mails, the files.

pub mod auth;
pub mod cli;
pub mod config_file;
mod form;
pub mod functions;
pub mod g_sys;
pub mod graphql;
pub mod importer;
pub(crate) mod kept_answers;
pub mod keys;
pub mod machine;
pub mod migrations;
pub mod notices;
mod owner;
pub mod pages;
pub mod queues;
pub mod realtime;
pub mod rest;
pub mod resumable;
pub mod s3;
mod s3_document;
mod s3_parts;
mod s3_signature;
mod service_schemas;
pub mod shadow;
pub mod storage;
pub mod storage_backend;
mod storage_checks;
mod storage_form;
mod storage_pages;
pub mod storage_pull;
mod storage_render;
mod storage_serve;
mod storage_svg;
mod storage_told;
pub mod third_party;
pub mod tokens;
pub mod unmet;
pub mod webhooks;

#[cfg(test)]
mod fresh_tests;
#[cfg(test)]
mod left_tests;
#[cfg(test)]
mod plain_query_tests;
#[cfg(test)]
mod settings_tests;
#[cfg(test)]
mod stop_tests;
#[cfg(test)]
pub(crate) mod test_services;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;

use bytes::Bytes;
use parking_lot::RwLock;

use am_supabase::config::{Project, SupabaseFile};
use am_supabase::rest::error::ApiError;
pub use am_supabase::rest::error::REASON;
use am_supabase::rest::schema::SchemaCache;

use crate::app::App;
use crate::engine::postgres::{Pool, Pools};

/// The most connections the endpoints open to the project's database : `[db] max_connections` of the settings, else 4 for
/// each processor of this machine, 10 at least (what PostgREST opens) and 40 at most. Each one is a process of PostgreSQL :
/// more of them than its processors can run hold memory and slow each other down, and what waits here waits in order.
fn most_connections(set: Option<i64>, processors: usize) -> usize {
    match set.and_then(|most| usize::try_from(most).ok()).filter(|most| *most > 0) {
        Some(most) => most,
        None => processors.saturating_mul(4).clamp(10, 40),
    }
}

/// A request for one of the endpoints.
#[derive(Debug, Clone)]
pub struct Asked {
    /// `GET`, `POST`…
    pub method: String,
    /// The path, from its first `/` (`/rest/v1/tasks`).
    pub path: String,
    /// The query string, without `?`.
    pub query: String,
    /// The headers, their names in small letters.
    pub headers: Vec<(String, String)>,
    /// The body.
    pub body: Bytes,
    /// Who sent it : behind a proxy, the address it saw ([`handle`]).
    pub remote: std::net::IpAddr,
}

impl Asked {
    /// A header by its name (small letters) : the first one.
    #[must_use]
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(found, _)| found == name).map(|(_, value)| value.as_str())
    }

    /// Every value of a header.
    pub fn headers_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a str> {
        self.headers.iter().filter(move |(found, _)| found == name).map(|(_, value)| value.as_str())
    }

    /// Where the caller found the gateway, in the headers Supabase's gateway gives a service (`x-forwarded-…`, `x-real-ip`) :
    /// policies and triggers read the address of the visitor there, and the packages which name the address of a function
    /// (`@supabase/server`, for the sign-in of an MCP server) its host. What a proxy in front of the engine said stays.
    /// `prefix` : the part of the path which is the service's.
    #[must_use]
    pub fn forwarded(&self, prefix: &str) -> Vec<(&'static str, String)> {
        let scheme = self.header("x-forwarded-proto").unwrap_or("http");
        let host = self.header("x-forwarded-host").or_else(|| self.header("host")).unwrap_or("127.0.0.1");
        // The port after the last colon, but for the colons of an IPv6 address.
        let (name, port) = match host.rsplit_once(':') {
            Some((name, port)) if !port.is_empty() && port.bytes().all(|byte| byte.is_ascii_digit()) => (name, port),
            _ => (host, if scheme == "https" { "443" } else { "80" }),
        };
        let caller = self.remote.to_string();
        [
            ("x-forwarded-for", caller.clone()),
            ("x-real-ip", caller),
            ("x-forwarded-host", name.to_owned()),
            ("x-forwarded-port", port.to_owned()),
            ("x-forwarded-proto", scheme.to_owned()),
            ("x-forwarded-path", self.path.clone()),
            ("x-forwarded-prefix", prefix.to_owned()),
        ]
        .into_iter()
        .filter(|(header, _)| self.header(header).is_none())
        .collect()
    }

    /// The cookies as a JSON object of their names (`request.cookies`). Of several of one name, the last one counts.
    #[must_use]
    pub fn cookies_json(&self) -> String {
        let cookies = self.header("cookie").unwrap_or_default().split(';').filter(|cookie| !cookie.is_empty());
        json_object(
            cookies
                .map(|cookie| cookie.split_once('=').unwrap_or((cookie, "")))
                .map(|(name, value)| (name.trim_start_matches(' '), value))
                .collect(),
        )
    }
}

/// Named texts as a JSON object, the last one of each name.
fn json_object(pairs: Vec<(&str, &str)>) -> String {
    struct Last<'a>(Vec<(&'a str, &'a str)>);
    impl serde::Serialize for Last<'_> {
        fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            let is_last = |at: usize, name: &str| self.0[at + 1..].iter().all(|(after, _)| *after != name);
            let all = self.0.iter().enumerate().filter(|(at, (name, _))| is_last(*at, name));
            serializer.collect_map(all.map(|(_, (name, value))| (name, value)))
        }
    }
    serde_json::to_string(&Last(pairs)).unwrap_or_default()
}

/// The answer of one of the endpoints.
#[derive(Debug, Clone, PartialEq)]
pub struct Reply {
    /// The status.
    pub status: u16,
    /// The headers.
    pub headers: Vec<(String, String)>,
    /// The body.
    pub body: Bytes,
}

impl Reply {
    /// A JSON answer.
    #[must_use]
    pub fn json(status: u16, body: &serde_json::Value) -> Self {
        Self {
            status,
            headers: vec![("content-type".to_owned(), "application/json; charset=utf-8".to_owned())],
            body: Bytes::from(body.to_string()),
        }
    }

    /// The answer of an error of `/rest/v1`, with PostgREST's headers : `Proxy-Status` names the code of the error, then
    /// come the error's own (the challenge of a token or a right it refused, what a function's `RAISE SQLSTATE 'PGRST'`
    /// gave). An error of the gateway (no code), which Realtime answers in this shape, has no `Proxy-Status`, and
    /// `WWW-Authenticate: Bearer` when it is a 401.
    #[must_use]
    pub fn of_error(error: &ApiError) -> Self {
        let mut reply = Self::json(error.status, &error.body());
        if !error.code.is_empty() {
            reply.headers.push(("proxy-status".to_owned(), format!("PostgREST; error={}", error.code)));
        } else if error.status == 401 {
            reply.headers.push(("www-authenticate".to_owned(), "Bearer".to_owned()));
        }
        reply.headers.extend(error.headers.iter().cloned());
        reply
    }

    /// The answer of an error of the gateway (no key, a wrong key) : `{ "message", "hint" }`.
    #[must_use]
    pub fn of_gateway(error: &ApiError) -> Self {
        if error.code.is_empty() {
            let mut body = serde_json::json!({ "message": error.message });
            if !error.hint.is_null() {
                body["hint"] = (*error.hint).clone();
            }
            Self::json(error.status, &body)
        } else {
            Self::of_error(error)
        }
    }
}

/// The pieces of an answer which is made while it is sent.
pub type Pieces = http_body_util::combinators::UnsyncBoxBody<Bytes, Box<dyn std::error::Error + Send + Sync>>;

/// The answer of a request of the endpoints : whole, or one whose body comes in pieces (what an Edge Function streams,
/// server-sent events).
#[derive(Debug)]
pub enum Answer {
    /// The whole answer.
    Whole(Reply),
    /// The head of an answer, and its body as it comes.
    Streamed {
        /// The status.
        status: u16,
        /// The headers.
        headers: Vec<(String, String)>,
        /// The body.
        body: Pieces,
    },
}

impl Answer {
    /// The answer whole : waits for the last piece of one which comes in pieces. One which breaks off is an error of
    /// the gateway.
    pub async fn whole(self) -> Reply {
        use http_body_util::BodyExt as _;
        match self {
            Self::Whole(reply) => reply,
            Self::Streamed { status, headers, body } => match body.collect().await {
                Ok(collected) => Reply { status, headers, body: collected.to_bytes() },
                Err(error) => {
                    tracing::warn!(%error, "an answer broke off before its end");
                    Reply::json(502, &serde_json::json!({ "message": "The answer broke off before its end." }))
                }
            },
        }
    }
}

impl From<Reply> for Answer {
    fn from(reply: Reply) -> Self {
        Self::Whole(reply)
    }
}

/// What the endpoints of the project of this server work with.
#[derive(Debug)]
pub struct Context {
    /// The project folder (`api_maker/`).
    pub folder: PathBuf,
    /// Its settings.
    pub project: Project,
    /// Its keys.
    pub keys: keys::ProjectKeys,
    /// The connection string of its database.
    pub db_url: String,
    /// The pool of its connections, once it was asked for.
    pool: std::sync::OnceLock<Arc<Pool>>,
    /// The most connections the endpoints open to it ([`most_connections`]). (Each request needs the pool, and how many
    /// processors there are is a question to the operating system : Linux opens files for it.)
    most_connections: usize,
    /// The schemas `/rest/v1` exposes : `[api] schemas`, and the ones the panel exposed since (the queues'
    /// `pgmq_public`), written into `config.toml` too.
    exposed: RwLock<Arc<Vec<String>>>,
    /// The ones the database says itself (`alter role authenticator set pgrst.db_schemas = …`), which stand over them.
    exposed_by_the_database: RwLock<Option<Arc<Vec<String>>>>,
    /// What the database holds, as PostgREST keeps it : read again on `NOTIFY pgrst` ([`notices`]), and when a request
    /// names what it does not know (at most once a second).
    cache: RwLock<Arc<SchemaCache>>,
    /// When the cache was last read.
    cache_read: parking_lot::Mutex<Option<std::time::Instant>>,
    /// Where the APIs of the project's account find its database, whose answers a write makes old ([`kept_answers`]).
    pub(crate) kept_answers: crate::app::Derived<kept_answers::Watched>,
    /// Whether that account keeps nothing.
    keeps_nothing: kept_answers::Quiet,
    /// What the statements of the endpoints make old of what it keeps.
    remembered: kept_answers::Remembered,
    /// What Auth reads of the settings, once it was asked for ([`auth::Settings::of`]).
    auth: std::sync::OnceLock<Arc<auth::OfProject>>,
    /// The mails Auth would have sent (the mail catcher, development).
    pub mailbox: auth::mail::Mailbox,
    /// The channels of Realtime.
    pub realtime: realtime::Hub,
    /// The Edge Functions which run.
    pub functions: Arc<functions::worker::Functions>,
    /// The local channel : the socket of `.run/` and the token a request there carries.
    pub local: Local,
    /// The id of the project's account (`[project] admin_path`), once it was found or made.
    account: tokio::sync::watch::Sender<Option<bson::oid::ObjectId>>,
    /// The items of `src/` were read into the project's account (or the account could not be had) : what its code
    /// reaches (its instances, its secrets) is there.
    read: tokio::sync::watch::Sender<bool>,
    /// The items of `src/`, read into the project's account and written back ([`crate::project_files`]).
    pub files: Arc<crate::project_files::Files>,
    /// The database webhooks the engine delivers (`webhooks/*.json`).
    pub webhooks: webhooks::Webhooks,
    /// Where the bytes of Storage are kept : a folder, or a bucket of S3 (`[storage] backend`).
    pub storage: storage_backend::Backend,
    /// The secrets of the project's functions as last read, and when : read again after a few seconds, so that a
    /// changed `.env` file is seen without reading the files at every call.
    secrets: parking_lot::Mutex<Option<(std::time::Instant, Arc<Vec<crate::env_secrets::EnvSecret>>)>>,
    /// What the app asked the endpoints for and this server does not know.
    pub unmet: unmet::Unmet,
    /// How many answers of 503 PostgREST's endpoints gave in a row : the `Retry-After` of the next one
    /// ([`rest::handle`]).
    unavailable: std::sync::atomic::AtomicU64,
}

/// How long the secrets of a project are kept before they are read again.
const SECRETS_KEPT: std::time::Duration = std::time::Duration::from_secs(5);

/// The local channel of the engine of a project (`.run/engine.sock`) : what a client on this machine dials, with the
/// token of `engine.json` on every request. It gives no more rights than the TCP port : the API key and the user's JWT
/// still decide the role.
#[derive(Debug, Clone)]
pub struct Local {
    /// The path of the socket.
    pub socket: PathBuf,
    /// The token a request carries (`x-am-local-token`).
    pub token: String,
}

impl Context {
    /// The context of a project folder : its settings, its keys, its database. `env` is the environment of the process
    /// with the `.env` files of the project under it.
    ///
    /// # Errors
    ///
    /// When the settings can not be read, the keys can not be made, or no database is named.
    pub fn of_folder(folder: &Path, env: &dyn Fn(&str) -> Option<String>) -> Result<Self, String> {
        let (own, supabase) = read_settings(folder)?;
        let project = Project::read(own.as_deref(), supabase.as_ref(), env)?;
        let keys = keys::ProjectKeys::load(&project, &folder.join("data"), env)?;
        let db_url = env("AM_PROJECT_DB_URL")
            .filter(|url| !url.is_empty())
            .or_else(|| project.db_url.clone())
            .or_else(|| {
                project
                    .db_docker
                    .as_ref()
                    .map(|docker| format!("postgresql://postgres:postgres@127.0.0.1:{}/postgres", docker.port))
            })
            // A project of the Supabase CLI : its local database, where `supabase start` runs it (`[db] port`).
            .or_else(|| {
                project.from_supabase.then(|| {
                    let port = project.number("db.port").unwrap_or(54322);
                    format!("postgresql://postgres:postgres@127.0.0.1:{port}/postgres")
                })
            })
            .ok_or_else(|| {
                "config.toml names no database : [db] url = \"env(SUPABASE_DB_URL)\", or [db] docker = true".to_owned()
            })?;
        let storage = storage_backend::Backend::of(&project, &storage::root_of_settings(&project, folder))?;
        let exposed = RwLock::new(Arc::new(project.schemas.clone()));
        let processors = std::thread::available_parallelism().map_or(2, std::num::NonZero::get);
        let most_connections = most_connections(project.number("db.max_connections"), processors);
        Ok(Self {
            folder: folder.to_path_buf(),
            project,
            keys,
            db_url,
            pool: std::sync::OnceLock::new(),
            most_connections,
            exposed,
            exposed_by_the_database: RwLock::new(None),
            cache: RwLock::new(Arc::new(SchemaCache::default())),
            cache_read: parking_lot::Mutex::new(None),
            kept_answers: crate::app::Derived::default(),
            keeps_nothing: kept_answers::Quiet::default(),
            remembered: kept_answers::Remembered::default(),
            auth: std::sync::OnceLock::new(),
            mailbox: auth::mail::Mailbox::default(),
            realtime: realtime::Hub::default(),
            functions: Arc::default(),
            local: Local { socket: cli::socket_path(folder), token: uuid::Uuid::new_v4().simple().to_string() },
            account: tokio::sync::watch::channel(None).0,
            read: tokio::sync::watch::channel(false).0,
            files: Arc::new(crate::project_files::Files::new(folder)),
            webhooks: webhooks::Webhooks::read(folder),
            storage,
            secrets: parking_lot::Mutex::new(None),
            unmet: unmet::Unmet::of(folder),
            unavailable: std::sync::atomic::AtomicU64::new(0),
        })
    }

    /// The schemas `/rest/v1` exposes, the default first : the ones its database says (`pgrst.db_schemas`), else the ones of its
    /// settings.
    #[must_use]
    pub fn schemas(&self) -> Arc<Vec<String>> {
        let said = self.exposed_by_the_database.read().clone();
        said.unwrap_or_else(|| Arc::clone(&self.exposed.read()))
    }

    /// Exposes one more schema, at the end : whether it was not exposed yet.
    pub fn expose(&self, schema: &str) -> bool {
        let mut exposed = self.exposed.write();
        if exposed.iter().any(|known| known == schema) {
            return false;
        }
        let mut more = exposed.as_ref().clone();
        more.push(schema.to_owned());
        *exposed = Arc::new(more);
        true
    }

    /// The id of the project's account, once it was found or made.
    #[must_use]
    pub fn account(&self) -> Option<bson::oid::ObjectId> {
        *self.account.borrow()
    }

    /// Notes the id of the project's account.
    pub fn set_account(&self, id: bson::oid::ObjectId) {
        self.account.send_replace(Some(id));
    }

    /// The id of the project's account, waited for at most `patience` while the engine finds or makes it. `None` : it
    /// could not be had, or not in time.
    pub async fn wait_for_account(&self, patience: std::time::Duration) -> Option<bson::oid::ObjectId> {
        if let Some(known) = self.account() {
            return Some(known);
        }
        let (mut account, mut read) = (self.account.subscribe(), self.read.subscribe());
        let known = async {
            tokio::select! {
                _ = account.wait_for(Option::is_some) => {}
                // (Its items were read, or it could not be had.)
                _ = read.wait_for(|read| *read) => {}
            }
        };
        let _ = tokio::time::timeout(patience, known).await;
        self.account()
    }

    /// Whether the items of `src/` were read into the project's account : the code's calls reach its instances.
    #[must_use]
    pub fn has_read_its_items(&self) -> bool {
        *self.read.borrow()
    }

    /// Notes that the items of `src/` were read into the project's account, or that the account could not be had :
    /// who waits for them goes on.
    pub fn read_its_items(&self) {
        self.read.send_replace(true);
    }

    /// Waits, at most `patience`, until the items of `src/` were read into the project's account : whether they were.
    pub async fn wait_for_its_items(&self, patience: std::time::Duration) -> bool {
        let mut read = self.read.subscribe();
        tokio::time::timeout(patience, read.wait_for(|read| *read)).await.is_ok_and(|waited| waited.is_ok())
    }

    /// The secrets the project's functions read, and its account with `getSecret` ([`functions::secrets`]) : read
    /// again when they are older than a few seconds.
    #[must_use]
    pub fn secrets(&self) -> Arc<Vec<crate::env_secrets::EnvSecret>> {
        let mut kept = self.secrets.lock();
        if let Some((read, secrets)) = kept.as_ref()
            && read.elapsed() < SECRETS_KEPT
        {
            return Arc::clone(secrets);
        }
        let secrets = Arc::new(functions::secrets(self));
        *kept = Some((std::time::Instant::now(), Arc::clone(&secrets)));
        secrets
    }

    /// The pool of the project's database.
    ///
    /// # Errors
    ///
    /// When the connection string is not one.
    pub fn pool(&self) -> Result<Arc<Pool>, ApiError> {
        if let Some(pool) = self.pool.get() {
            return Ok(Arc::clone(pool));
        }
        // (The database its URL names.)
        let named = crate::engine::postgres::database_named_by(&self.db_url);
        let database = if named.is_some() { "" } else { "postgres" };
        let made = Pools::default().get(&self.db_url, database, self.most_connections).map_err(|thrown| {
            ApiError::new(503, "PGRST000", format!("The database can not be reached : {}", said(&thrown)))
        })?;
        Ok(Arc::clone(self.pool.get_or_init(|| made)))
    }

    /// What the database holds, as last read.
    #[must_use]
    pub fn schema_cache(&self) -> Arc<SchemaCache> {
        Arc::clone(&self.cache.read())
    }

    /// Reads what the database holds again.
    ///
    /// # Errors
    ///
    /// When the database does not answer.
    pub async fn reload_schema_cache(&self) -> Result<Arc<SchemaCache>, ApiError> {
        // The statements `/rest/v1` keeps prepared were parsed for what the database held : the types of their values
        // and of their columns. They are prepared again from now on, as PostgREST empties its pool when it reads its
        // schema cache again.
        if let Ok(pool) = self.pool() {
            pool.forget_prepared();
        }
        let mut cache = self.read_schema_cache(&self.schemas()).await?;
        // What the database says of the schemas is known once it was read : others than the ones which were read are read then.
        *self.exposed_by_the_database.write() = cache.said_schemas().map(Arc::new);
        if *self.schemas() != cache.schemas {
            cache = self.read_schema_cache(&self.schemas()).await?;
        }
        let cache = Arc::new(cache);
        *self.cache.write() = Arc::clone(&cache);
        *self.cache_read.lock() = Some(std::time::Instant::now());
        Ok(cache)
    }

    /// What the database holds in some schemas, read now and not kept (`gen types` reads the schemas it is asked).
    ///
    /// # Errors
    ///
    /// When the database does not answer.
    pub async fn read_schema_cache(&self, schemas: &[String]) -> Result<SchemaCache, ApiError> {
        let pool = self.pool()?;
        let listed = [Some(am_supabase::ident::array_literal(schemas.iter().map(|schema| Some(schema.as_str()))))];
        // As PostgREST 16.7 says it : no details. What the connection said goes to the log.
        let unread = |error: String| {
            tracing::debug!(%error, "the schema cache could not be read");
            ApiError::new(503, "PGRST002", "Could not query the database for the schema cache. Retrying.")
        };
        // (Every type is written with its schema : a request looks into other schemas than this reads in.)
        let statements: [(&str, &[Option<String>]); 2] = [
            ("SELECT pg_catalog.set_config('search_path', '', true)", &[]),
            (am_supabase::rest::schema::CATALOG, &listed),
        ];
        let mut transaction =
            crate::engine::postgres::Transaction::open(pool, "BEGIN ISOLATION LEVEL READ COMMITTED READ ONLY")
                .await
                .map_err(|thrown| unread(said(&thrown)))?;
        let found = transaction.run(&statements, true).await.map_err(|failed| match failed {
            crate::engine::postgres::Failed::Statement(_, error) => {
                unread(format!("{} ({})", error.message, error.code))
            }
            crate::engine::postgres::Failed::Other(thrown) => unread(said(&thrown)),
        })?;
        let row = found.last().and_then(|found| found.rows.first());
        let text = row.and_then(|row| row.first().cloned().flatten()).unwrap_or_default();
        SchemaCache::from_catalog(&text, schemas)
            .map_err(|error| ApiError::new(503, "PGRST002", "The schema cache could not be read").details(error))
    }

    /// The cache read again when it was read more than a second ago : a request named what it does not know.
    pub async fn refresh_if_stale(&self) -> Option<Arc<SchemaCache>> {
        let stale = self.cache_read.lock().is_none_or(|read| read.elapsed() > std::time::Duration::from_secs(1));
        if !stale {
            return None;
        }
        self.reload_schema_cache().await.ok()
    }
}

/// An error of a statement the endpoints ran on the project's database.
#[derive(Debug, Clone)]
pub enum SqlError {
    /// The server refused it.
    Server(crate::engine::postgres::ServerError),
    /// The database was not reached, or the connection failed.
    Unreachable(String),
}

impl SqlError {
    /// The SQLSTATE, when the server refused the statement.
    #[must_use]
    pub fn code(&self) -> Option<&str> {
        match self {
            Self::Server(error) => Some(&error.code),
            Self::Unreachable(_) => None,
        }
    }
}

impl std::fmt::Display for SqlError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Server(error) => write!(formatter, "{} ({})", error.message, error.code),
            Self::Unreachable(said) => formatter.write_str(said),
        }
    }
}

/// What went wrong with a connection, in its own words.
fn said(thrown: &crate::error::Thrown) -> String {
    match thrown {
        crate::error::Thrown::Exception(exception) => exception.message.clone(),
        other => format!("{other:?}"),
    }
}

impl Context {
    /// Runs one statement as the connection's own role (the owner : no policy applies), in a transaction of its own,
    /// and gives its rows.
    ///
    /// # Errors
    ///
    /// What the server refused, or that it was not reached.
    pub async fn sql(&self, sql: &str, values: &[Option<String>]) -> Result<crate::engine::postgres::Rows, SqlError> {
        self.sql_steps(&[(sql, values)]).await
    }

    /// [`Context::sql`] for a statement an app needs again and again, whose text is always the same (a new session, the row of a
    /// file) : PostgreSQL parses and plans it once on each connection, as the statements of `/rest/v1`.
    ///
    /// # Errors
    ///
    /// As [`Context::sql`].
    pub async fn sql_kept(
        &self,
        sql: &str,
        values: &[Option<String>],
    ) -> Result<crate::engine::postgres::Rows, SqlError> {
        self.committed(&[(sql, values)], self.keeps_prepared(), None)
            .await
            .map(|mut rows| rows.pop().unwrap_or_default())
    }

    /// [`Context::sql_kept`] for a statement which only reads (who is signed in, where the bytes of a file are) : alone, with no
    /// transaction to begin and to end around it.
    ///
    /// # Errors
    ///
    /// As [`Context::sql`].
    pub async fn read(&self, sql: &str, values: &[Option<String>]) -> Result<crate::engine::postgres::Rows, SqlError> {
        use crate::engine::postgres::{Failed, Transaction};
        let pool = self.pool().map_err(|error| SqlError::Unreachable(error.message))?;
        Transaction::read(pool, sql, values, self.keeps_prepared()).await.map_err(|failed| match failed {
            Failed::Statement(_, error) => SqlError::Server(error),
            Failed::Other(thrown) => SqlError::Unreachable(said(&thrown)),
        })
    }

    /// [`Context::sql_json`] by [`Context::read`].
    ///
    /// # Errors
    ///
    /// As [`Context::sql_json`].
    pub async fn read_json(&self, sql: &str, values: &[Option<String>]) -> Result<Option<serde_json::Value>, SqlError> {
        json_of(&self.read(sql, values).await?)
    }

    /// Whether statements are kept prepared on the connections of the project (`db_prepared_statements` of its database,
    /// `[api] prepared_statements`) : off behind a pooler of transactions, which hands each transaction to another session.
    #[must_use]
    pub fn keeps_prepared(&self) -> bool {
        self.keeps_prepared_by(&self.schema_cache())
    }

    /// [`Context::keeps_prepared`], the settings of the database as `cache` has them.
    fn keeps_prepared_by(&self, cache: &SchemaCache) -> bool {
        let in_database = cache.postgrest_setting("db_prepared_statements").map(str::trim);
        in_database.filter(|value| !value.is_empty()).map_or_else(
            || self.project.flag("api.prepared_statements").unwrap_or(true),
            |value| matches!(value.to_ascii_lowercase().as_str(), "true" | "on" | "yes" | "1"),
        )
    }

    /// Runs several statements as [`Context::sql`] runs one, each with its values, in one transaction : the rows of the
    /// last one.
    ///
    /// # Errors
    ///
    /// What the server refused (nothing is kept), or that it was not reached.
    pub async fn sql_steps(
        &self,
        steps: &[(&str, &[Option<String>])],
    ) -> Result<crate::engine::postgres::Rows, SqlError> {
        self.committed(steps, false, None).await.map(|mut rows| rows.pop().unwrap_or_default())
    }

    /// [`Context::sql_steps`] which stays when `keep` says so of the rows of its last statement, and is taken back else. (One
    /// more round trip.)
    ///
    /// # Errors
    ///
    /// As [`Context::sql_steps`].
    pub(crate) async fn sql_steps_if(
        &self,
        steps: &[(&str, &[Option<String>])],
        keep: fn(&crate::engine::postgres::Rows) -> bool,
    ) -> Result<crate::engine::postgres::Rows, SqlError> {
        self.committed(steps, false, Some(keep)).await.map(|mut rows| rows.pop().unwrap_or_default())
    }

    /// Runs statements in one transaction and commits it, and drops what was kept and is old by that : the rows of each.
    /// `prepared` : their texts stay prepared on the connection. `keep` : whether it is committed, by the rows of the last one.
    #[am_boxed::boxed]
    async fn committed(
        &self,
        steps: &[(&str, &[Option<String>])],
        prepared: bool,
        keep: Option<fn(&crate::engine::postgres::Rows) -> bool>,
    ) -> Result<Vec<crate::engine::postgres::Rows>, SqlError> {
        use crate::engine::postgres::{Failed, Transaction};
        let mut watch = kept_answers::watch(self, steps.iter().map(|(sql, _)| *sql).collect()).await;
        let mut steps = steps.to_vec();
        if let Some(watch) = &mut watch {
            watch.around(&mut steps);
        }
        let pool = self.pool().map_err(|error| SqlError::Unreachable(error.message))?;
        let mut transaction =
            Transaction::open(pool, "BEGIN").await.map_err(|thrown| SqlError::Unreachable(said(&thrown)))?;
        transaction.prepare_statements(prepared);
        let mut done = transaction.run(&steps, keep.is_none()).await;
        if let (Some(watch), Ok(rows)) = (&mut watch, &mut done) {
            watch.count(rows);
        }
        if let (Some(keep), Ok(rows)) = (keep, &done) {
            if !rows.last().is_none_or(keep) {
                transaction.rollback().await;
                return Ok(done.unwrap_or_default());
            }
            if let Err(refused) = transaction.commit().await {
                done = Err(refused);
            }
        }
        // (One whose connection failed can be done.)
        if let Some(watch) = watch
            && !matches!(done, Err(Failed::Statement(..)))
        {
            watch.tell(true).await;
        }
        done.map_err(|failed| match failed {
            Failed::Statement(_, error) => SqlError::Server(error),
            Failed::Other(thrown) => SqlError::Unreachable(said(&thrown)),
        })
    }

    /// Runs a script of several statements as the connection's own role, in one transaction, as a migration runs : the
    /// statements one after the other (split as Supabase's migrations are), all or none.
    ///
    /// # Errors
    ///
    /// What the server refused (nothing of the script is kept), or that it was not reached.
    pub async fn sql_script(&self, script: &str) -> Result<(), SqlError> {
        let statements: Vec<String> =
            am_supabase::import::sql::split(script).into_iter().map(|statement| statement.text).collect();
        let steps: Vec<(&str, &[Option<String>])> =
            statements.iter().map(|statement| (statement.as_str(), &[] as &[Option<String>])).collect();
        let pool = self.pool().map_err(|error| SqlError::Unreachable(error.message))?;
        let mut transaction = crate::engine::postgres::Transaction::open(pool, "BEGIN")
            .await
            .map_err(|thrown| SqlError::Unreachable(said(&thrown)))?;
        transaction.runs_texts_of_others();
        let done = transaction.run(&steps, true).await;
        if !matches!(done, Err(crate::engine::postgres::Failed::Statement(..))) {
            // (A script changes tables.)
            kept_answers::changed(self).await;
        }
        match done {
            Ok(_) => Ok(()),
            Err(crate::engine::postgres::Failed::Statement(_, error)) => Err(SqlError::Server(error)),
            Err(crate::engine::postgres::Failed::Other(thrown)) => Err(SqlError::Unreachable(said(&thrown))),
        }
    }

    /// Turns an extension on (`CREATE EXTENSION`) : nothing when it is on already (Supabase's supautils runs the script
    /// it keeps for an extension at every `CREATE EXTENSION`, even one which finds it there : pgmq's takes every table
    /// of the queues whole), and one another connection turned on at the same moment is on too.
    ///
    /// # Errors
    ///
    /// The database has no such extension, or refused it.
    pub async fn turn_on_extension(&self, name: &str) -> Result<(), SqlError> {
        let installed = self
            .sql_json(
                "SELECT to_json(EXISTS (SELECT 1 FROM pg_extension WHERE extname = $1::text))::text",
                &[Some(name.to_owned())],
            )
            .await?;
        if installed.and_then(|found| found.as_bool()) == Some(true) {
            return Ok(());
        }
        let quoted = am_supabase::ident::quote(name);
        match self.sql(&format!("CREATE EXTENSION IF NOT EXISTS {quoted}"), &[]).await {
            // Two connections made it at once : the other one's is there.
            Err(error) if error.code() == Some("23505") => Ok(()),
            done => done.map(|_| ()),
        }
    }

    /// [`Context::sql`] for a statement whose first column of its first row is a JSON text : that value, `None` when
    /// it gave no row or null.
    ///
    /// # Errors
    ///
    /// As [`Context::sql`], and when the text is no JSON.
    pub async fn sql_json(&self, sql: &str, values: &[Option<String>]) -> Result<Option<serde_json::Value>, SqlError> {
        json_of(&self.sql(sql, values).await?)
    }
}

/// The JSON of the first column of the first row, when there is one.
fn json_of(rows: &crate::engine::postgres::Rows) -> Result<Option<serde_json::Value>, SqlError> {
    let Some(text) = rows.rows.first().and_then(|row| row.first()).and_then(Option::as_deref) else { return Ok(None) };
    serde_json::from_str(text)
        .map(Some)
        .map_err(|error| SqlError::Unreachable(format!("the answer is no JSON : {error}")))
}

/// The text of `api_maker/config.toml`, and the settings file of the Supabase project beside it, when they are there.
///
/// # Errors
///
/// When a file is there and can not be read, or the Supabase project has two JSON files of settings : its CLI refuses
/// them too.
pub fn read_settings(folder: &Path) -> Result<(Option<String>, Option<SupabaseFile>), String> {
    let read = |path: PathBuf| -> Result<Option<String>, String> {
        match std::fs::read_to_string(&path) {
            Ok(text) => Ok(Some(text)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(format!("{} : {error}", path.display())),
        }
    };
    let own = read(folder.join("config.toml"))?;
    let Some(supabase) = folder.parent().map(|app| app.join("supabase")) else { return Ok((own, None)) };
    let there: Vec<&str> = SupabaseFile::NAMES.into_iter().filter(|name| supabase.join(name).exists()).collect();
    let name = match there[..] {
        ["config.json", "config.jsonc", ..] => {
            return Err(format!(
                "{} has a config.json and a config.jsonc : keep the one you use, delete the other",
                supabase.display()
            ));
        }
        // A `config.toml` beside a JSON file is not read, as for the Supabase CLI.
        [name, ..] => name,
        [] => return Ok((own, None)),
    };
    Ok((own, read(supabase.join(name))?.map(|text| SupabaseFile { name, text })))
}

/// The settings of a project which are not followed as on Supabase, or which nobody knows, each with the file it is in.
#[must_use]
pub fn missed_settings(folder: &Path) -> Vec<(String, am_supabase::surface::Missed)> {
    let Ok((own, supabase)) = read_settings(folder) else { return Vec::new() };
    let environment = environment_of(folder);
    let project = Project::read(own.as_deref(), supabase.as_ref(), &|name| environment.get(name).cloned());
    let of = |file: String, settings: &am_supabase::toml::Table| {
        let missed = am_supabase::surface::asked_by(settings).missed;
        missed.into_iter().map(move |missed| (file.clone(), missed)).collect::<Vec<_>>()
    };
    let of_supabase = supabase.and_then(|file| Some((format!("supabase/{}", file.name), file.table().ok()?)));
    let own = own.and_then(|text| text.parse::<am_supabase::toml::Table>().ok());
    let mut all = of_supabase.map(|(file, settings)| of(file, &settings)).unwrap_or_default();
    all.extend(own.map(|settings| of("api_maker/config.toml".to_owned(), &settings)).unwrap_or_default());
    if let Some(missed) = project.ok().as_ref().and_then(without_a_value) {
        all.push(("the environment".to_owned(), missed));
    }
    all
}

/// A setting which is on and does nothing : this machine has no value it needs.
pub(crate) fn without_a_value(project: &Project) -> Option<am_supabase::surface::Missed> {
    Some(am_supabase::surface::Missed {
        settings: vec!["auth.captcha.secret".to_owned()],
        state: am_supabase::surface::State::Different,
        said: auth::captcha::unchecked(project)?,
    })
}

/// The environment of a project : the process first, then the `.env` files the Supabase CLI reads (`.env.local`,
/// `.env` of `supabase/` and of the folder of the app), then `api_maker/.env.secrets`.
#[must_use]
pub fn environment_of(folder: &Path) -> std::collections::BTreeMap<String, String> {
    let mut values = std::collections::BTreeMap::new();
    let app = folder.parent().map(Path::to_path_buf).unwrap_or_default();
    let files = [
        folder.join(".env.secrets"),
        app.join(".env"),
        app.join(".env.local"),
        app.join("supabase").join(".env"),
        app.join("supabase").join(".env.local"),
    ];
    // Later files win over earlier ones, the process over all of them.
    for file in files {
        if let Ok(text) = std::fs::read_to_string(&file) {
            values.extend(am_supabase::env_file::parse(&text));
        }
    }
    values.extend(std::env::vars());
    values
}

/// The project of this server, once it was started ([`start`]).
#[derive(Debug, Default)]
pub struct Holder {
    context: RwLock<Option<Arc<Context>>>,
    /// Where the users the server comes with are ([`crate::startup::default_users`]) : none asked yet, being made,
    /// made. The project's account is read after them, so that nothing of them is saved while its folder is read.
    users: std::sync::atomic::AtomicU8,
    users_made: tokio::sync::Notify,
}

/// [`Holder::users`] : the server makes its users now.
const USERS_MAKING: u8 = 1;
/// [`Holder::users`] : the server made its users (or could not).
const USERS_MADE: u8 = 2;

impl Holder {
    /// The context, when the server runs a project.
    #[must_use]
    pub fn get(&self) -> Option<Arc<Context>> {
        self.context.read().clone()
    }

    /// Sets the context.
    pub fn set(&self, context: Arc<Context>) {
        *self.context.write() = Some(context);
    }

    /// The server starts making the users it comes with.
    pub fn users_making(&self) {
        let _ = self.users.compare_exchange(0, USERS_MAKING, Ordering::SeqCst, Ordering::SeqCst);
    }

    /// The server made the users it comes with, or could not : who waits for them goes on.
    pub fn users_made(&self) {
        self.users.store(USERS_MADE, Ordering::SeqCst);
        self.users_made.notify_waiters();
    }

    /// Waits, at most `most`, while the server makes the users it comes with ; at once when it makes none.
    pub async fn wait_for_users(&self, most: std::time::Duration) {
        let until = tokio::time::Instant::now() + most;
        loop {
            // Asked for before the state is read : a notice between the two is not lost.
            let notified = self.users_made.notified();
            if self.users.load(Ordering::SeqCst) != USERS_MAKING {
                return;
            }
            if tokio::time::timeout_at(until, notified).await.is_err() {
                return;
            }
        }
    }
}

/// Starts the endpoints of the project the settings name (`am__project`) : reads its settings and keys, and what its
/// database holds. A database which does not answer yet is read again at the first request.
///
/// `described` : the engine says what it is in `.run/engine.json` (its ports, its local socket), for `attach`,
/// `status`, `stop` and the clients. An engine an app loaded which serves no port of the project describes nothing :
/// the engine of the project another process runs keeps its description.
///
/// # Errors
///
/// When the folder's settings or keys can not be read.
#[am_boxed::boxed]
pub async fn start(app: &Arc<App>, described: bool) -> Result<(), String> {
    let folder = app.settings.am.project.trim();
    if folder.is_empty() {
        return Ok(());
    }
    let folder =
        crate::files::canonical(Path::new(folder)).map_err(|error| format!("the project folder {folder} : {error}"))?;
    let environment = environment_of(&folder);
    let context = Arc::new(Context::of_folder(&folder, &|name| environment.get(name).cloned())?);
    if let Some(missed) = without_a_value(&context.project) {
        tracing::error!("{}", missed.said);
    }
    // The keys of the issuers of `[auth.third_party]`, before the first request : the Supabase CLI reads them before it
    // starts its services. One which can not be read is said, and read again every hour and for a key id it lacks.
    let issuers = &context.keys.third_party;
    if !issuers.issuers().is_empty() {
        let failed = issuers.read().await;
        for why in &failed {
            tracing::error!(%why, "the keys of an issuer of [auth.third_party] could not be read : its tokens are refused until they are");
        }
        tracing::info!(
            issuers = issuers.issuers().len(),
            keys = issuers.count(),
            "[auth.third_party] : the tokens of these issuers are taken"
        );
        issuers.keep_reading();
    }
    // The schemas of Supabase's services, as new as the endpoints need them, then `[storage.buckets]` : made, or set as the
    // settings say, and their files uploaded, as `supabase start` does. Later, when the database does not answer yet.
    let mut is_up_to_date = service_schemas::bring_up_to_date(&context).await.is_ok();
    if !is_up_to_date || !context.project.buckets.is_empty() {
        let later = Arc::clone(&context);
        tokio::spawn(async move {
            for _ in 0..60 {
                is_up_to_date = is_up_to_date || service_schemas::bring_up_to_date(&later).await.is_ok();
                if is_up_to_date && later.project.buckets.is_empty() {
                    return;
                }
                if is_up_to_date {
                    match storage::seed_buckets(&later).await {
                        Ok(lines) => lines.iter().for_each(|line| tracing::info!("[storage.buckets] {line}")),
                        Err(why) => tracing::error!(%why, "[storage.buckets] could not be applied"),
                    }
                    return;
                }
                tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            }
            tracing::error!(
                "the database did not answer in 2 minutes : its schemas and [storage.buckets] are left as they are"
            );
        });
    }
    match context.reload_schema_cache().await {
        Ok(cache) => tracing::info!(
            tables = cache.tables.len(),
            functions = cache.functions.len(),
            "✅ Supabase-compatible endpoints of the project {} : /rest/v1, /auth/v1, /storage/v1, /realtime/v1, /functions/v1",
            context.project.name
        ),
        Err(error) => {
            tracing::warn!(error = %error.message, "the project's database does not answer yet : read again at the first request");
        }
    }
    // What a running engine says of itself, for `attach`, `status`, `stop` and the clients : the ports it really
    // listens on (the settings may say others than config.toml), its local socket and the token it takes there.
    if described {
        let token = context.local.token.clone();
        let socket = cfg!(unix).then(|| context.local.socket.clone());
        let mut described =
            cli::engine_json(&context, std::process::id(), am_version::version(), &token, socket.as_deref());
        described["api"] = serde_json::Value::String(format!("http://127.0.0.1:{}", app.settings.am.port));
        if let Err(error) = cli::write_engine_json(&folder, &described) {
            tracing::warn!(%error, "the project's .run/engine.json could not be written : `attach` and `status` will not find this engine");
        }
    }
    // The functions run in a sandbox of the account of the project, where the server has sandboxes.
    context.functions.homes.attach(app);
    app.supabase.set(Arc::clone(&context));
    // Realtime across the processes of the installation, and the WebSocket events of the changes.
    context.realtime.attach(app, &context);
    // What the database says of its changes : its tables and functions are read again.
    notices::listen(&context);
    // The triggers of the webhooks as the mode wants them (disabled when the engine delivers them).
    if !context.webhooks.list().is_empty() {
        webhooks::enforce(&context).await;
    }
    // Deno and the packages of the functions, so that the first call of each does not wait for them.
    let functions = Arc::clone(&context);
    tokio::spawn(async move { functions::fetch(&functions).await });
    // The project's account, and its items from `src/` : behind the start, the endpoints answer meanwhile.
    let app = Arc::clone(app);
    tokio::spawn(async move { attach_account(&app, &context).await });
    Ok(())
}

/// How long a server which stops waits for the folder of its project to be read into the account ([`stop`]).
const ITEMS_AT_STOP: std::time::Duration = std::time::Duration::from_secs(20);

/// The server stops : what the project holds for the other processes of the installation is let go. The feed of the
/// database first ([`realtime::Hub::leave`]) : another process, or the next engine of the project started at once, reads
/// the changes now rather than once the lock of this one runs out.
///
/// A server which stops while the folder of its project is read into the account ([`attach_account`]) stops once that
/// reading ended : cut in the middle, it would leave the store every process of the project shares with some of the
/// changes of `src/` and not the others (the items it had not saved yet where they are, the deletions of the items
/// which went), until one reads the folder again. An app which asks its engine once and exits stops it that way.
pub async fn stop(app: &App) {
    if let Some(context) = app.supabase.get() {
        if !context.has_read_its_items() && !context.wait_for_its_items(ITEMS_AT_STOP).await {
            tracing::warn!(
                "project : the folder was still being read into the account after {} s : the server stops all the same",
                ITEMS_AT_STOP.as_secs()
            );
        }
        tokio::join!(context.realtime.leave(), context.functions.stop());
    }
}

/// Finds or makes the project's account (`[project] admin_path`), reads `src/` into it and watches the folder
/// ([`crate::project_files`]).
async fn attach_account(app: &Arc<App>, context: &Arc<Context>) {
    /// Who waits for the items goes on, whichever way this ends.
    struct Read<'a>(&'a Context);
    impl Drop for Read<'_> {
        fn drop(&mut self) {
            self.0.read_its_items();
        }
    }
    let read = Read(context);
    let project = &context.project;
    let user = match crate::project_files::ensure_account(app, &project.admin_path, &project.name).await {
        Ok(user) => user,
        Err(error) => {
            tracing::error!(%error, "project : the account {} could not be found or made : its items are not loaded", project.admin_path);
            return;
        }
    };
    let Ok(id) = user.get_object_id("_id") else { return };
    context.set_account(id);
    let admin = match crate::sites::hooks::local_client::admin_of(app, &user).await {
        Ok(Some(admin)) => admin,
        _ => Arc::clone(&user),
    };
    let report = context.files.load(app, &user, &admin).await;
    drop(read);
    let saved: usize = report.saved.values().sum();
    if report.errors.is_empty() {
        tracing::info!(items = saved, account = %project.admin_path, "✅ project : api_maker/src read into the account");
    } else {
        for error in &report.errors {
            tracing::warn!(%error, "project : an item of api_maker/src was not saved");
        }
    }
    context.files.watch(app, user, admin);
    // Whoever writes first is to know what the write makes old.
    kept_answers::prepare(context).await;
    // The account is known : the feed of the database starts when something needs its changes now (the webhooks the
    // engine delivers, API Maker clients which wait for the WebSocket events of the tables). The events themselves
    // need nothing until a client registers for one ([`realtime::registered`]).
    context.realtime.wake(context).await;
}

/// Answers a request of the mail catcher's port (Mailpit's HTTP API), when the server runs a project.
pub async fn handle_mail(app: &Arc<App>, asked: Asked) -> Option<Reply> {
    let context = app.supabase.get()?;
    Some(auth::mail::mailpit(&context, &asked))
}

/// A path from the last of the slashes it begins with : an app whose address ends with a slash asks for `//rest/v1/tasks`.
#[must_use]
pub fn from_one_slash(path: &str) -> &str {
    let slashes = path.len() - path.trim_start_matches('/').len();
    &path[slashes.saturating_sub(1)..]
}

/// A path with one slash where it says several in a row, as Supabase's gateway passes every request on : an app which
/// joins a folder and a name asks for `/storage/v1/object/public/bucket/folder//picture.jpg`, and gets the picture. The
/// S3 protocol keeps its path : its client signed it as it is.
#[must_use]
pub fn single_slashes(path: &str) -> std::borrow::Cow<'_, str> {
    let path = from_one_slash(path);
    let is_plain = !path.contains("//") && !path.contains("/.");
    if is_plain || path.starts_with("/storage/v1/s3/") {
        return path.into();
    }
    // A way up (`/a/../b`) and a dot which says nothing are gone too, as that gateway writes a path.
    let mut pieces: Vec<&str> = Vec::new();
    let mut ends_open = false;
    for piece in path.split('/') {
        ends_open = matches!(piece, "" | "." | "..");
        match piece {
            "" | "." => {}
            ".." => {
                pieces.pop();
            }
            piece => pieces.push(piece),
        }
    }
    let end = if ends_open && !pieces.is_empty() { "/" } else { "" };
    format!("/{}{end}", pieces.join("/")).into()
}

/// The path is one of the endpoints.
#[must_use]
pub fn is_endpoint(path: &str) -> bool {
    let path = from_one_slash(path);
    let is_under =
        |prefix: &&str| path.strip_prefix(*prefix).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'));
    path == shadow::PATH
        || g_sys::is_path(path)
        || auth::oauth_server::is_at_the_root(path)
        || ["/rest/v1", "/auth/v1", "/storage/v1", "/functions/v1", "/realtime/v1", graphql::PATH].iter().any(is_under)
}

/// The methods a preflight allows, as Supabase's gateway says them.
const PREFLIGHT_METHODS: &str = "GET,HEAD,PUT,PATCH,POST,DELETE,OPTIONS,TRACE,CONNECT";

/// Whether a request is a CORS preflight : `OPTIONS`, with an origin and the method it asks for.
fn is_preflight(asked: &Asked) -> bool {
    asked.method == "OPTIONS"
        && asked.header("origin").is_some()
        && asked.header("access-control-request-method").is_some()
}

/// The answer of Supabase's gateway to a preflight, for every endpoint : any origin, the headers asked for, every
/// method, `200` and no body.
#[must_use]
pub fn gateway_preflight(asked: &Asked) -> Reply {
    let mut headers = vec![("access-control-allow-origin".to_owned(), "*".to_owned())];
    if let Some(asked_headers) = asked.header("access-control-request-headers") {
        headers.push(("access-control-allow-headers".to_owned(), asked_headers.to_owned()));
    }
    headers.push(("access-control-allow-methods".to_owned(), PREFLIGHT_METHODS.to_owned()));
    Reply { status: 200, headers, body: Bytes::new() }
}

/// Answers a request for one of the endpoints, when the server runs a project. `None` when it runs none, or the path is
/// none of them.
pub async fn handle(app: &Arc<App>, mut asked: Asked) -> Option<Answer> {
    if !is_endpoint(&asked.path) {
        return None;
    }
    let context = app.supabase.get()?;
    let now = chrono::Utc::now().timestamp();
    if let Some(forwarded) = asked.header("x-forwarded-for").map(str::to_owned) {
        let (other_end, visitor) = (asked.remote.to_string(), asked.remote);
        let visitor = crate::throttle::address_from(&other_end, Some(&forwarded)).parse().unwrap_or(visitor);
        if visitor == asked.remote && !forwarded.split(',').any(|address| address.trim() == other_end) {
            // Somebody who is no proxy said it : where they are stands after it, as Supabase's gateway writes it.
            asked.headers.retain(|(name, _)| name != "x-forwarded-for");
            asked.headers.push(("x-forwarded-for".to_owned(), format!("{forwarded}, {other_end}")));
        }
        asked.remote = visitor;
    }
    // (Where the visitor is, the server says itself : [`Asked::forwarded`].)
    asked.headers.retain(|(name, _)| name != "x-real-ip");
    asked.path = single_slashes(&asked.path).into_owned();
    let path = asked.path.clone();
    if is_preflight(&asked) {
        return Some(gateway_preflight(&asked).into());
    }
    if path == "/functions/v1" || path.starts_with("/functions/v1/") {
        let mut answer = crate::boxed(functions::handle(&context, &asked, now)).await;
        let (Answer::Whole(Reply { status, headers, .. }) | Answer::Streamed { status, headers, .. }) = &mut answer;
        say_the_charset(*status, headers);
        return Some(answer);
    }
    // `g.sys` for the app : the calls of the project's code, with the secret key.
    if g_sys::is_path(&path) {
        return Some(crate::boxed(g_sys::handle(app, &context, &asked, now)).await);
    }
    let asked = key_from_the_address(asked);
    let answered = context.unmet.answered(&asked.method, &path, handle_whole(&context, &asked, &path, now));
    let mut reply = crate::boxed(answered).await;
    say_the_charset(reply.status, &mut reply.headers);
    say_the_words(&path, &mut reply);
    Some(reply.into())
}

/// A key in the address (`/rest/v1/?apikey=…`), where a program which can say no header puts it : read as the header
/// `apikey`, and gone from the query, whose parameters are filters. A header wins : what the query says besides is a
/// filter on a column of that name.
fn key_from_the_address(mut asked: Asked) -> Asked {
    if !asked.query.contains("apikey=") {
        return asked;
    }
    let is_key = |pair: &str| pair.split_once('=').is_some_and(|(name, _)| name == "apikey");
    let Some((_, key)) = am_supabase::rest::parse::pairs(&asked.query).into_iter().find(|(name, _)| name == "apikey")
    else {
        return asked;
    };
    match asked.header("apikey") {
        Some(said) if said != key => return asked,
        Some(_) => {}
        None => asked.headers.push(("apikey".to_owned(), key)),
    }
    asked.query = asked.query.split('&').filter(|pair| !is_key(pair)).collect::<Vec<_>>().join("&");
    asked
}

/// What the project's keys are told on an API of API Maker of its tables when `[api] enabled = false`.
pub const DATA_API_OFF: &str = "The Data API of this project is turned off ([api] enabled = false), so its keys do not open the APIs of its tables.";

/// What Supabase's gateway answers on `/rest/v1` and `/graphql/v1` when `[api] enabled = false` : the CLI does not start
/// PostgREST then, and the gateway finds nobody to send the request to.
#[must_use]
pub fn data_api_off() -> Reply {
    let mut reply = Reply::json(503, &serde_json::json!({ "message": "name resolution failed" }));
    reply.headers = vec![("content-type".to_owned(), "application/json; charset=utf-8".to_owned())];
    reply
}

/// The letters of the value of a header : each byte is the letter of its number (Latin-1), as Node and Deno read one.
#[must_use]
pub fn letters_of(value: &[u8]) -> String {
    std::str::from_utf8(value)
        .ok()
        .filter(|text| text.is_ascii())
        .map_or_else(|| value.iter().map(|byte| char::from(*byte)).collect(), str::to_owned)
}

/// The value of a header with these letters ([`letters_of`]). None for a letter no header carries.
#[must_use]
pub fn header_of(letters: &str) -> Option<hyper::header::HeaderValue> {
    if letters.is_ascii() {
        return hyper::header::HeaderValue::from_str(letters).ok();
    }
    let bytes: Option<Vec<u8>> = letters.chars().map(|letter| u8::try_from(letter).ok()).collect();
    hyper::header::HeaderValue::from_bytes(&bytes?).ok()
}

/// A request for a service which takes its headers for UTF-8 : all but Storage and the functions, which read them letter by
/// letter ([`letters_of`]).
fn with_utf8_headers(asked: &Asked) -> std::borrow::Cow<'_, Asked> {
    if asked.headers.iter().all(|(_, value)| value.is_ascii()) {
        return std::borrow::Cow::Borrowed(asked);
    }
    let mut asked = asked.clone();
    for (_, value) in asked.headers.iter_mut().filter(|(_, value)| !value.is_ascii()) {
        let bytes: Option<Vec<u8>> = value.chars().map(|letter| u8::try_from(letter).ok()).collect();
        if let Some(read) = bytes.and_then(|bytes| String::from_utf8(bytes).ok()) {
            *value = read;
        }
    }
    std::borrow::Cow::Owned(asked)
}

/// Says how a text is written where its type does not, as the server of Supabase's gateway (nginx) does for the types it knows
/// to be texts : an HTML page of a function is read as UTF-8 then, whatever a browser thinks. A type with any other parameter
/// (`text/plain; a=b`) is none it knows, and an answer which sends elsewhere is not read. A type which says nothing is not said.
fn say_the_charset(status: u16, headers: &mut Vec<(String, String)>) {
    const TEXTS: [&str; 6] =
        ["text/html", "text/xml", "text/plain", "text/vnd.wap.wml", "application/javascript", "application/rss+xml"];
    headers.retain(|(name, value)| !name.eq_ignore_ascii_case("content-type") || !value.trim().is_empty());
    if matches!(status, 301 | 302) {
        return;
    }
    for (_, value) in headers.iter_mut().filter(|(name, _)| name.eq_ignore_ascii_case("content-type")) {
        if TEXTS.iter().any(|text| value.eq_ignore_ascii_case(text)) {
            value.push_str("; charset=UTF-8");
        }
    }
}

/// Says the words beside the status which one of Supabase's services writes in the place of the usual ones ([`REASON`]) :
/// `postgrest-js` hands them to the app as `statusText`. A status nobody has words for has none.
fn say_the_words(path: &str, reply: &mut Reply) {
    if reply.headers.iter().any(|(name, _)| name == REASON) {
        return;
    }
    let has_usual = hyper::StatusCode::from_u16(reply.status).is_ok_and(|status| status.canonical_reason().is_some());
    let words = match reply.status {
        416 if path.starts_with("/rest/v1") => "Requested Range Not Satisfiable",
        422 if path.starts_with("/realtime/v1") => "Unprocessable Content",
        _ if !has_usual => "",
        _ => return,
    };
    reply.headers.push((REASON.to_owned(), words.to_owned()));
}

/// [`handle`], for the endpoints whose answers are whole : all but the functions.
async fn handle_whole(context: &Arc<Context>, asked: &Asked, path: &str, now: i64) -> Reply {
    let read =
        if path.starts_with("/storage/v1/") { std::borrow::Cow::Borrowed(asked) } else { with_utf8_headers(asked) };
    let asked: &Asked = &read;
    let rest = path == "/rest/v1" || path.starts_with("/rest/v1/");
    if !context.project.api_enabled && (rest || graphql::is_path(path)) {
        return data_api_off();
    }
    if rest {
        return rest::handle(context, asked, now).await;
    }
    // (An address of a service has a slash at its end, or something after it. The one of the Data API is read without it too.)
    if matches!(path, "/auth/v1" | "/storage/v1" | "/realtime/v1") {
        return no_service();
    }
    if path.starts_with("/auth/v1/") || auth::oauth_server::is_at_the_root(path) {
        return auth::handle(context, asked, now).await;
    }
    if graphql::is_path(path) {
        return graphql::handle(context, asked, now).await;
    }
    if (path == "/storage/v1/s3" || path.starts_with("/storage/v1/s3/"))
        && context.project.flag("storage.s3_protocol.enabled") != Some(false)
    {
        return s3::handle(context, asked, now).await;
    }
    if path.starts_with("/storage/v1/") {
        return storage::handle(context, asked, now).await;
    }
    if path == shadow::PATH {
        return shadow::handle(context, asked);
    }
    if path.starts_with(realtime::over_http::PATH) {
        return realtime::over_http::handle(context, asked, now).await;
    }
    unmet::note(|| "the address".to_owned());
    realtime::over_http::not_found()
}

/// What Supabase's gateway answers for an address of no service.
fn no_service() -> Reply {
    Reply::json(404, &serde_json::json!({ "message": "no Route matched with those values" }))
}
