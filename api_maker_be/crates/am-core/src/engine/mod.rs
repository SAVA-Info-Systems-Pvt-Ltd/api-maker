//! The kinds of database an instance can be.
//!
//! The APIs read and write the tables of an instance through an [`Engine`] : the one whose name the instance
//! carries as its `type`. Each engine is one module of this folder, and [`Engines::built_in`] is the only place
//! which lists them. Nothing else in the backend names a database : what differs between them is asked of the
//! engine.
//!
//! # When a driver is loaded
//!
//! A process loads the driver of a kind of database the first time it works with an instance of that kind
//! ([`Engines::get`], [`Engines::of_instance`]), and never before : a server, or the agent of a sandbox, which never
//! works with a database of PostgreSQL makes nothing of the driver of PostgreSQL and runs none of its code, so none of
//! it is brought into the memory of the process. What is known of a kind without its driver, its [`Kind`] (the family of
//! its queries, how its tables and its indexes are named, whether it tells when its tables changed), is known from the
//! start, and asking for it loads nothing. A driver which is loaded connects later still : a pool is made with the
//! first statement for a server.
//!
//! # A new kind of database
//!
//! - **Asked in SQL** : a module with a type which implements [`Engine`] and [`sql::SqlDriver`]. The driver says
//!   how a statement is run and how a table is named; everything else it does the way most SQL databases do,
//!   unless it overrides one of the provided methods. Its SQL is described by an [`am_sql::Dialect`], which is
//!   data. What it knows about its tables, and how it makes an index, is its [`catalog::Catalog`] (with the
//!   helpers of [`catalog`] and [`indexes`]). What is known of it without its driver is its [`Kind`], which the
//!   module says (`KIND`) and the driver answers the same. Then one line in [`Engines::built_in`].
//! - **Taking the commands of MongoDB** : the same with [`DocumentDriver`].
//! - **Of another family** : a new variant of [`Store`], and what the APIs do with it (`instance/read.rs`,
//!   `write.rs`, `stream.rs` branch on the family once per API).

pub mod catalog;
pub mod columns;
mod held;
pub mod index_condition;
pub mod indexes;
pub mod mongo;
pub mod mysql;
mod mysql_places;
mod pg_functions;
mod pg_settings;
mod pg_statements;
mod pg_things;
mod pg_tls;
mod places;
#[cfg(test)]
mod pool_live_tests;
#[cfg(test)]
mod pool_tests;
pub mod postgres;
#[cfg(test)]
mod quotes;
pub mod script;
pub mod sql;
#[cfg(test)]
mod table_edits;
#[cfg(test)]
pub(crate) mod test_servers;
mod things;
#[cfg(test)]
mod types_live;

use std::collections::HashMap;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use am_settings::Settings;
use bson::Bson;
use futures_util::future::BoxFuture;

use crate::app::App;
use crate::error::{Exception, Outcome, ResponseError, Thrown};
use crate::request::{AmData, Common};

pub(crate) use held::anybody as anybody_in_a_transaction;
pub(crate) use places::{is_anybody_away, is_away};

/// A kind of database.
pub trait Engine: std::fmt::Debug + Send + Sync + 'static {
    /// The name an instance of this kind carries as its `type` (`EInstanceType`) : `MYSQL_DB`.
    fn name(&self) -> &'static str;

    /// How its tables are read and written.
    fn store(&self) -> Store<'_>;

    /// The schema a table is in when its name gives none (`dbo`, `public`). `None` for a database whose tables
    /// are named without a schema.
    fn default_schema(&self) -> Option<&'static str> {
        None
    }

    /// What the database knows about its tables, and how their indexes are made.
    fn catalog(&self) -> &dyn catalog::Catalog;

    /// Runs what a caller wrote as it is : a statement, or a command for a database which takes commands
    /// (`executePlainUserQuery`). The answer is what the driver of the Node.js backend gives for it, which is
    /// another thing for every kind of database : the rows, or what the driver says about the statement.
    /// `database` is the one the caller named, for a database whose connections are to one database.
    ///
    /// What this backend can not answer as that driver does is [`Thrown::NotDone`], said before anything is
    /// sent : a statement is never run twice.
    ///
    /// (Whoever wants a statement run asks for [`plain`](trait.Engine.html#method.plain) of the engine : what the
    /// statement changed is told there.)
    fn run_plain<'a>(
        &'a self,
        app: &'a App,
        am: &'a AmData,
        database: &'a str,
        query: &'a Bson,
    ) -> BoxFuture<'a, Outcome<Bson>>;

    /// Whether a connection stays in the database a statement went to (`USE two`), also for whoever gets it next. A
    /// statement is then told who sends it ([`Sender`](crate::request::Sender)).
    fn connections_stay(&self) -> bool {
        false
    }

    /// Whether the rows an API reads can be other ones for code which left settings on its connection (`SET app.tenant` of
    /// PostgreSQL : a view, or a policy of a table, can ask for it). What API Maker asks the other databases names its tables
    /// in full, and reads the same wherever its connection is.
    fn settings_tell_the_rows(&self) -> bool {
        false
    }

    /// Whether the sender of the statements of a request is in a transaction they opened themselves (`BEGIN` of `executeQuery`),
    /// in this database : what they wrote is there for nobody else yet. (Asked only when somebody is in one.)
    fn is_in_a_transaction<'a>(&'a self, _app: &'a App, _am: &'a AmData, _database: &'a str) -> BoxFuture<'a, bool> {
        Box::pin(std::future::ready(false))
    }

    /// The request with this number ([`Sender::request`](crate::request::Sender::request)) was answered, and nothing of it runs
    /// any more : a transaction its code left open is rolled back.
    fn request_is_over(&self, _request: u64) {}

    /// Code of the request with this number ended, in a process which may not hear when the request is over : a transaction it
    /// left open waits a while for more of it. Gives whether there is one.
    fn request_can_be_over(&self, _request: u64) -> bool {
        false
    }

    /// Whether what a caller wrote can change the database. Asked before it is run : once it ran, the request
    /// is never given back untouched.
    fn writes(&self, query: &Bson) -> bool {
        !reads_only(query)
    }

    /// Connects to the server of an instance which is being tried out (`connectToClientOriginalForTest`), outside
    /// the pools, and closes the connection again.
    ///
    /// # Errors
    ///
    /// What the driver of the Node.js backend throws when it can not connect.
    fn try_connection<'a>(&'a self, app: &'a App, am: &'a AmData) -> BoxFuture<'a, Outcome<()>>;

    /// Forgets the connections to the servers of the instances : idle ones are closed now, the others when
    /// their statements are done, and the next request connects again.
    fn retire(&self);

    /// Closes the connections nothing used for `unused`. Called every minute.
    fn sweep(&self, _unused: Duration) {}

    /// The error an exception of the database is answered with, when this kind of database has its own form
    /// for it. `None` : the form every API uses.
    fn error_of(&self, _am: &AmData, _exception: &Exception) -> Option<ResponseError> {
        None
    }
}

impl dyn Engine {
    /// [`Engine::run_plain`]. What was kept of the rows it changed is no answer any more once this gives its answer.
    ///
    /// # Errors
    ///
    /// What the driver of the Node.js backend throws for the statement.
    pub async fn plain(&self, app: &App, am: &AmData, database: &str, query: &Bson) -> Outcome<Bson> {
        let known = crate::instance::statements::runs_next(app, am, query);
        let said = self.run_plain(app, am, database, query).await;
        crate::instance::statements::ran(app, am, database, query, known, said.as_ref().err()).await;
        said
    }

    /// The family of the database.
    #[must_use]
    pub fn family(&self) -> Family {
        match self.store() {
            Store::Documents(_) => Family::Documents,
            Store::Sql(_) => Family::Sql,
        }
    }

    /// Whether the database is asked in SQL.
    #[must_use]
    pub fn is_sql(&self) -> bool {
        self.family() == Family::Sql
    }

    /// The driver of a database which is asked in SQL.
    #[must_use]
    pub fn sql(&self) -> Option<&dyn sql::SqlDriver> {
        match self.store() {
            Store::Sql(driver) => Some(driver),
            Store::Documents(_) => None,
        }
    }

    /// The driver of a database of documents.
    #[must_use]
    pub fn documents(&self) -> Option<&dyn DocumentDriver> {
        match self.store() {
            Store::Documents(driver) => Some(driver),
            Store::Sql(_) => None,
        }
    }
}

/// How the tables of a kind of database are read and written : the families of databases the APIs know.
#[derive(Debug, Clone, Copy)]
pub enum Store<'a> {
    /// Collections of documents, which take the commands of MongoDB.
    Documents(&'a dyn DocumentDriver),
    /// Tables which are asked in SQL.
    Sql(&'a dyn sql::SqlDriver),
}

/// The family of a database, for what depends on nothing else of it : how a query is read, what a key is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Family {
    /// See [`Store::Documents`].
    Documents,
    /// See [`Store::Sql`].
    Sql,
}

/// A server which takes the commands of MongoDB.
pub trait DocumentDriver: std::fmt::Debug + Send + Sync {
    /// The client for the server of the instance of a request.
    fn client<'a>(&'a self, app: &'a App, am: &'a AmData) -> BoxFuture<'a, Outcome<mongodb::Client>>;
}

/// A kind of database as it is known without its driver ([`Engines::kind`]) : the name its instances carry, the
/// family of its queries, how its tables and its indexes are named, and whether it tells when its tables changed. The
/// module of each engine says its own (`KIND`), and its driver answers the same.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Kind {
    /// The name an instance of this kind carries as its `type` (`EInstanceType`) : `MYSQL_DB`.
    pub name: &'static str,
    /// The family of the database.
    pub family: Family,
    /// The schema a table is in when its name gives none ([`Engine::default_schema`]).
    pub default_schema: Option<&'static str>,
    /// The longest name an index can have ([`catalog::Catalog::longest_index_name`]).
    pub longest_index_name: usize,
    /// Whether the database says when its tables were made and last changed
    /// ([`catalog::Catalog::tells_table_changes`]) : it is asked only then.
    pub tells_table_changes: bool,
}

impl Kind {
    /// The kind a driver which is made says it is.
    fn of(engine: &dyn Engine) -> Self {
        Self {
            name: engine.name(),
            family: engine.family(),
            default_schema: engine.default_schema(),
            longest_index_name: engine.catalog().longest_index_name(),
            tells_table_changes: engine.catalog().tells_table_changes(),
        }
    }
}

/// The engines of a process, by the names instances carry : the [`Kind`] of each from the start, its driver from the
/// first time an instance of that kind is worked with (see the module : when a driver is loaded).
#[derive(Debug)]
pub struct Engines {
    by_name: HashMap<&'static str, Slot>,
}

impl Engines {
    /// The engines API Maker is delivered with, none of their drivers loaded yet. TiDB and Percona speak like MySQL :
    /// their instances are of that kind.
    #[must_use]
    pub fn built_in(settings: &Settings) -> Self {
        // A connection to a database of an instance which nothing uses is closed after these minutes.
        Self::delivered(Duration::from_secs(settings.am.db.common.clean_pool_in_minutes.max(1) * 60))
    }

    /// [`Self::built_in`], with drivers which close a connection nothing used for `unused`.
    fn delivered(unused: Duration) -> Self {
        Self::of_slots([
            Slot::lazy(mongo::KIND, || Arc::new(mongo::MongoDb::default())),
            Slot::lazy(mysql::MYSQL, move || Arc::new(mysql::MySql::for_mysql(unused))),
            Slot::lazy(mysql::MARIADB, move || Arc::new(mysql::MySql::for_mariadb(unused))),
            Slot::lazy(postgres::KIND, move || Arc::new(postgres::PostgreSql::new(unused))),
        ])
    }

    /// These engines, made already : their drivers count as loaded. Of two with one name the later one counts.
    #[must_use]
    pub fn of(engines: impl IntoIterator<Item = Arc<dyn Engine>>) -> Self {
        Self::of_slots(engines.into_iter().map(Slot::made))
    }

    /// These kinds. Of two with one name the later one counts.
    fn of_slots(slots: impl IntoIterator<Item = Slot>) -> Self {
        Self { by_name: slots.into_iter().map(|slot| (slot.kind.name, slot)).collect() }
    }

    /// The engine of the instances whose `type` is `name`, with its driver : loaded now when no instance of its kind
    /// was worked with before. What is known without the driver is its [`Self::kind`].
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&Arc<dyn Engine>> {
        self.by_name.get(name).map(Slot::driver)
    }

    /// The engine of an instance : see [`Self::get`].
    #[must_use]
    pub fn of_instance(&self, instance: &bson::Document) -> Option<&Arc<dyn Engine>> {
        instance.get_str("type").ok().and_then(|name| self.get(name))
    }

    /// What is known of the kind of the instances whose `type` is `name`, without its driver : nothing is loaded.
    #[must_use]
    pub fn kind(&self, name: &str) -> Option<Kind> {
        self.by_name.get(name).map(|slot| slot.kind)
    }

    /// The kind of an instance : see [`Self::kind`].
    #[must_use]
    pub fn kind_of(&self, instance: &bson::Document) -> Option<Kind> {
        instance.get_str("type").ok().and_then(|name| self.kind(name))
    }

    /// The names of the kinds of database, sorted. Nothing is loaded.
    #[must_use]
    pub fn names(&self) -> Vec<&'static str> {
        let mut names: Vec<&'static str> = self.by_name.keys().copied().collect();
        names.sort_unstable();
        names
    }

    /// The names of the kinds whose driver is loaded, sorted.
    #[must_use]
    pub fn loaded(&self) -> Vec<&'static str> {
        let mut names: Vec<&'static str> =
            self.by_name.values().filter(|slot| slot.loaded().is_some()).map(|slot| slot.kind.name).collect();
        names.sort_unstable();
        names
    }

    /// See [`Engine::retire`], for every driver which is loaded : one which is not has no connections, and is not
    /// loaded for this.
    pub fn retire(&self) {
        self.by_name.values().filter_map(Slot::loaded).for_each(|engine| engine.retire());
    }

    /// See [`Engine::request_is_over`].
    pub(crate) fn request_is_over(&self, request: u64) {
        if held::anybody() {
            self.by_name.values().filter_map(Slot::loaded).for_each(|engine| engine.request_is_over(request));
        }
    }

    /// See [`Engine::request_can_be_over`].
    pub(crate) fn request_can_be_over(&self, request: u64) -> bool {
        // (Every one of them is told.)
        let engines = self.by_name.values().filter_map(Slot::loaded);
        held::anybody() && engines.filter(|engine| engine.request_can_be_over(request)).count() != 0
    }

    /// See [`Engine::sweep`], for every driver which is loaded.
    pub fn sweep(&self, unused: Duration) {
        self.by_name.values().filter_map(Slot::loaded).for_each(|engine| engine.sweep(unused));
    }
}

/// A kind of database of [`Engines`] : what is known of it, and its driver, made once, the first time it is asked
/// for.
struct Slot {
    kind: Kind,
    /// Makes the driver.
    make: Box<dyn Fn() -> Arc<dyn Engine> + Send + Sync>,
    driver: OnceLock<Arc<dyn Engine>>,
}

impl std::fmt::Debug for Slot {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Slot")
            .field("kind", &self.kind)
            .field("loaded", &self.driver.get().is_some())
            .finish_non_exhaustive()
    }
}

impl Slot {
    /// A kind whose driver `make` makes, the first time it is asked for.
    fn lazy(kind: Kind, make: impl Fn() -> Arc<dyn Engine> + Send + Sync + 'static) -> Self {
        Self { kind, make: Box::new(make), driver: OnceLock::new() }
    }

    /// A driver which is made already, of the kind it says.
    fn made(engine: Arc<dyn Engine>) -> Self {
        let kind = Kind::of(engine.as_ref());
        let again = Arc::clone(&engine);
        Self { kind, make: Box::new(move || Arc::clone(&again)), driver: OnceLock::from(engine) }
    }

    /// The driver, loaded now when it was not before. Threads which ask for it at once wait for the one which loads
    /// it : it is made once.
    fn driver(&self) -> &Arc<dyn Engine> {
        self.driver.get_or_init(|| {
            let driver = (self.make)();
            note_loaded(self.kind.name);
            driver
        })
    }

    /// The driver, when it is loaded.
    fn loaded(&self) -> Option<&Arc<dyn Engine>> {
        self.driver.get()
    }
}

/// When a pool of connections (a client of MongoDB) was last asked for, in seconds of the process : what the sweep of
/// every minute looks at ([`Engine::sweep`]).
///
/// It is written only when the second changed : the requests which ask for the pool at the same moment read it, and
/// one of them writes it once a second at most, so the line of memory it is in is not taken from every thread at
/// every request.
#[derive(Debug)]
pub(crate) struct Used(std::sync::atomic::AtomicU64);

impl Used {
    /// Asked for now.
    pub(crate) fn now_used() -> Self {
        Self(std::sync::atomic::AtomicU64::new(seconds_of_the_process()))
    }

    /// Notes that the pool is asked for now.
    pub(crate) fn now(&self) {
        let now = seconds_of_the_process();
        if self.0.load(std::sync::atomic::Ordering::Relaxed) != now {
            self.0.store(now, std::sync::atomic::Ordering::Relaxed);
        }
    }

    /// Whether nothing asked for the pool for `unused` : always for no time at all.
    pub(crate) fn unused_for(&self, unused: Duration) -> bool {
        let last = self.0.load(std::sync::atomic::Ordering::Relaxed);
        seconds_of_the_process().saturating_sub(last) >= unused.as_secs()
    }
}

/// The seconds since the process first asked.
fn seconds_of_the_process() -> u64 {
    static START: OnceLock<std::time::Instant> = OnceLock::new();
    let seconds = START.get_or_init(std::time::Instant::now).elapsed().as_secs();
    #[cfg(test)]
    let seconds = seconds + AHEAD.get();
    seconds
}

#[cfg(test)]
thread_local! {
    /// How many seconds the clock of a test is ahead, on its thread.
    static AHEAD: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// So many seconds pass at once, for a test which runs on one thread.
#[cfg(test)]
fn tests_let_pass(seconds: u64) {
    AHEAD.set(AHEAD.get() + seconds);
}

/// The kinds of database whose driver this process loaded, sorted.
static LOADED: parking_lot::Mutex<Vec<&'static str>> = parking_lot::Mutex::new(Vec::new());

/// The names of the kinds of database whose driver this process loaded, sorted. A process has one state, whose
/// engines load them ([`Engines::loaded`]) : this is what they loaded, for what sees the process from outside its
/// state (a test of a whole server).
#[must_use]
pub fn loaded_by_this_process() -> Vec<&'static str> {
    LOADED.lock().clone()
}

/// Notes that the driver of a kind is loaded, and says so in the log.
fn note_loaded(name: &'static str) {
    {
        let mut loaded = LOADED.lock();
        if !loaded.contains(&name) {
            loaded.push(name);
            loaded.sort_unstable();
        }
    }
    tracing::info!("🔌 [DB DRIVER] {name} : loaded, an instance of this kind is worked with for the first time");
}

/// Whether a statement only reads, as far as its first word tells : `SELECT`, `SHOW`, `DESCRIBE`, `EXPLAIN`.
/// What is no text is not known to.
#[must_use]
pub fn reads_only(query: &Bson) -> bool {
    let Bson::String(sql) = query else { return false };
    let word: String = sql.trim_start().chars().take_while(char::is_ascii_alphabetic).collect();
    matches!(word.to_ascii_uppercase().as_str(), "SELECT" | "SHOW" | "DESCRIBE" | "DESC" | "EXPLAIN")
}

/// What a driver of the Node.js backend throws for a statement it does not take : an error of JavaScript with
/// this message, of this kind (`Error`, `TypeError`).
#[must_use]
pub fn refused(kind: &str, message: impl Into<String>) -> Thrown {
    let message = message.into();
    let mut exception = Exception::new(message.clone());
    exception.stack = Some(format!("{kind}: {message}"));
    Thrown::from(exception)
}

/// A connection the server refused, as Node.js tells it (`connect ECONNREFUSED 127.0.0.1:3306`) : what the
/// drivers of the Node.js backend throw then, with `errno`, `code`, `syscall`, `address` and `port`.
#[must_use]
pub fn connection_refused(address: &str, os_error: Option<i32>) -> Thrown {
    let message = format!("connect ECONNREFUSED {address}");
    let mut exception = Exception::new(message.clone());
    exception.stack = Some(format!("Error: {message}"));
    let (host, port) = address.rsplit_once(':').unwrap_or((address, ""));
    // The number of the system, negative as libuv gives it (61 on macOS, 111 on Linux).
    exception.fields.insert("errno", -os_error.unwrap_or(111));
    exception.fields.insert("code", "ECONNREFUSED");
    exception.fields.insert("syscall", "connect");
    exception.fields.insert("address", host);
    if let Ok(port) = port.parse::<i32>() {
        exception.fields.insert("port", port);
    }
    Thrown::from(exception)
}

/// A name of a server nobody knows, as Node.js tells it (`getaddrinfo ENOTFOUND db.example`).
#[must_use]
pub fn name_not_found(host: &str) -> Exception {
    let message = format!("getaddrinfo ENOTFOUND {host}");
    let mut exception = Exception::new(message.clone());
    exception.stack = Some(format!("Error: {message}"));
    exception.fields = bson::doc! { "errno": -3008, "code": "ENOTFOUND", "syscall": "getaddrinfo", "hostname": host };
    exception
}

/// Whether an error of the system is a name the resolver did not know.
#[must_use]
pub fn is_unknown_name(error: &std::io::Error) -> bool {
    let text = error.to_string();
    text.contains("failed to lookup address")
        || text.contains("nodename nor servname")
        || text.contains("Name or service not known")
}

/// The owner of a pool of connections of this process (`dbPoolOwner`) : the instance and, for PostgreSQL whose
/// connections are to one database, that database.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PoolOwner {
    /// The account of the instance.
    pub user: String,
    /// `MONGO_DB`, `MYSQL_DB` ...
    pub kind: String,
    /// The instance.
    pub instance_name: String,
    /// The database of a PostgreSQL pool, else nothing.
    pub database: String,
    /// The most connections it holds (`max`).
    pub max: i64,
}

/// The pools of connections this process made, by their owners : what the dashboard of the installation lists
/// for each process (`getDBConnectionsInfoForDashboard`). Forgotten with the pools.
#[derive(Debug, Default)]
pub struct PoolOwners {
    /// Looked at by every request, written once per pool : the requests never wait for each other. With each owner,
    /// when a request last worked with its pool (milliseconds since 1970).
    owners: parking_lot::RwLock<HashMap<String, (PoolOwner, AtomicI64)>>,
}

/// The most connections a pool of MongoDB holds in the Node.js backend (`defaultMaxPoolConnectionsMongo`).
const MAX_MONGO_CONNECTIONS: i64 = 20;

impl PoolOwners {
    /// Notes the pool a request works with.
    pub fn note(&self, am: &AmData) {
        let id = am.instance.get("_id").map(am_value::js::value::to_text).unwrap_or_default();
        let kind = am.instance.get_str("type").unwrap_or_default();
        let database = if kind == "POSTGRE_SQL_DB" { am.common.base_param("dbUser").to_owned() } else { String::new() };
        let key = format!("{id}\u{1}{database}");
        let now = crate::instance::now_millis();
        if let Some((_, used)) = self.owners.read().get(&key) {
            used.store(now, Ordering::Relaxed);
            return;
        }
        let max = if kind == "MONGO_DB" {
            MAX_MONGO_CONNECTIONS
        } else {
            i64::try_from(max_connections(am)).unwrap_or(i64::MAX)
        };
        let owner = PoolOwner {
            user: am.instance.get("user").map(am_value::js::value::to_text).unwrap_or_default(),
            kind: kind.to_owned(),
            instance_name: am.instance.get_str("name").unwrap_or_default().to_owned(),
            database,
            max,
        };
        self.owners.write().insert(key, (owner, AtomicI64::new(now)));
    }

    /// The pools of the instances of an account, by the names of their instances (`orderBy instanceName`).
    #[must_use]
    pub fn of_account(&self, user: &str) -> Vec<PoolOwner> {
        let mut owners: Vec<PoolOwner> =
            self.owners.read().values().map(|(owner, _)| owner).filter(|owner| owner.user == user).cloned().collect();
        owners.sort_by(|a, b| a.instance_name.encode_utf16().cmp(b.instance_name.encode_utf16()));
        owners
    }

    /// Forgets the pools no request worked with for `unused` : the engines close them then ([`Engines::sweep`]).
    pub fn sweep(&self, unused: Duration) {
        let since = crate::instance::now_millis().saturating_sub(i64::try_from(unused.as_millis()).unwrap_or(i64::MAX));
        self.owners.write().retain(|_, (_, used)| used.load(Ordering::Relaxed) > since);
    }

    /// Forgets every pool.
    pub fn clear(&self) {
        self.owners.write().clear();
    }
}

/// The connection string of the database server a request works on : the value the `connectionString` of the
/// instance names in the default secret of its account (`getConnectionStringFromInstance`).
///
/// # Errors
///
/// When the secret can not be read, or has no value at that path.
pub async fn connection_string(app: &App, am: &AmData) -> Outcome<String> {
    let named = secret_value(app, am, "connectionString")?;
    // Noted once the server is known. An instance which is being tried out is connected to outside the pools.
    if !am.instance.contains_key("connectionStringForTesting") {
        app.pool_owners.note(am);
    }
    Ok(reached(app, am, named).await)
}

/// A connection string as this process reaches what it names : the agent of a sandbox finds what is placed on the
/// machine of its server from inside its container ([`crate::agent::Reach`]). Anywhere else, the string as it is.
pub async fn reached(app: &App, am: &AmData, connection_string: String) -> String {
    match app.agent.as_ref().and_then(|agent| agent.reach()) {
        Some(reach) => reach.text(&connection_string, crate::agent::default_port(am.engine.name())).await,
        None => connection_string,
    }
}

/// What a property of the instance of the request (`connectionString`, `username`, `password`) stands for : the
/// instance names a place in the secret of the account, and the value is there
/// (`getConnectionStringFromInstance`).
///
/// # Errors
///
/// When the secret can not be read, or has no value at that path.
pub fn secret_value(app: &App, am: &AmData, property: &str) -> Outcome<String> {
    secret_of(app, &am.common, &am.instance, property)
}

/// [`secret_value`] of an instance of an account, with no request to it and without its driver.
pub(crate) fn secret_of(app: &App, common: &Common, instance: &bson::Document, property: &str) -> Outcome<String> {
    if let Some(direct) = instance.get("connectionStringForTesting").and_then(Bson::as_str)
        && !direct.is_empty()
    {
        // An instance which is being tried out carries the user and the password themselves.
        if property == "username" || property == "password" {
            return Ok(instance.get_str(property).unwrap_or_default().to_owned());
        }
        return Ok(direct.to_owned());
    }
    let name = instance.get_str("name").unwrap_or_default();
    let not_found = || Thrown::exception(format!("{property} not found in instance '{name}'."));
    let path = instance.get_str(property).unwrap_or_default();
    // A name the secret has no value for, or an account without a secret yet : a variable of the environment the
    // account reads as a secret (`SUPABASE_DB_URL`), as `getSecret` reads it.
    let from_environment = || {
        let user = common.user.get_object_id("_id").map_err(|_| not_found())?;
        match crate::env_secrets::value_of(&crate::env_secrets::of_account(app, &user), path) {
            Some(Bson::String(value)) if !value.is_empty() => Ok(value),
            _ => Err(not_found()),
        }
    };
    let Some(secret) = common.secret.as_ref() else {
        return if path.is_empty() { Err(not_found()) } else { from_environment() };
    };
    let keys = app.keys_of_secret(secret)?;
    let Ok(keys) = keys.as_ref() else { return Err(not_found()) };
    match crate::instance::schema::value_in(keys, path) {
        Some(Bson::String(value)) if !value.is_empty() => Ok(value.clone()),
        None if !path.is_empty() => from_environment(),
        _ => Err(not_found()),
    }
}

/// The most connections the pool of the instance of a request holds (`maxPoolConnections`).
#[must_use]
pub fn max_connections(am: &AmData) -> usize {
    let max = am.instance.get("maxPoolConnections").and_then(am_value::js::value::as_number).filter(|max| *max >= 1.0);
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a number of connections")]
    let max = max.map_or(1000, |max| max as usize);
    max
}

/// A table named `schema.table` or `table`, as its two parts : `default` is the schema of a name without one.
///
/// # Errors
///
/// When the name has more than two parts.
pub fn schema_and_table(name: &str, default: &str) -> Outcome<(String, String)> {
    let parts: Vec<&str> = name.split('.').collect();
    match parts.as_slice() {
        [table] => Ok((default.to_owned(), (*table).to_owned())),
        [schema, table] => Ok(((*schema).to_owned(), (*table).to_owned())),
        _ => Err(Thrown::exception("Unable to find valid table schema.")),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use am_sql::Dialect;

    use super::*;

    /// The engines a process starts with : none of their drivers is loaded.
    fn engines() -> Engines {
        Engines::delivered(Duration::from_secs(600))
    }

    /// A request of the account `shop` to an instance, the default secret of the account holding `keys`.
    fn request_to(instance: bson::Document, keys: &bson::Document) -> AmData {
        let user = bson::doc! { "_id": bson::oid::ObjectId::new(), "apiPath": "shop" };
        let mut common = crate::request::Common::of_account(Arc::new(user));
        common.base_params = bson::doc! { "apiPath": "shop", "dbUser": "main" };
        let text = am_value::json::to_string(&Bson::Document(keys.clone()));
        let keys = am_crypto::fixed_iv::encrypt(&text, crate::testing::DB_KEY).expect("a key of the right length");
        common.secret = Some(Arc::new(bson::doc! { "_id": bson::oid::ObjectId::new(), "keys": keys }));
        AmData {
            common,
            kind: crate::consts::InstanceApi { kind: crate::consts::InstanceApiKind::Query, schema: false },
            schema: None,
            instance: Arc::new(instance),
            engine: Arc::new(crate::engine::mongo::MongoDb::default()),
            deep_errors: Vec::new(),
            to_caller: false,
            to_code: false,
            rendered: None,
            fills: crate::instance::fills::Fills::default(),
        }
    }

    #[tokio::test]
    async fn a_pool_is_noted_once_its_server_is_known() {
        let (app, _root) = crate::testing::app_with(&[("am__passDBEncryptDecrypt", crate::testing::DB_KEY)]).await;
        let keys = bson::doc! { "main": "mongodb://127.0.0.1:27017/shop" };
        let owners = |app: &App| app.pool_owners.owners.read().len();
        let shop = bson::doc! { "_id": bson::oid::ObjectId::new(), "name": "shop", "type": "MONGO_DB", "connectionString": "main" };
        let found = connection_string(&app, &request_to(shop.clone(), &keys)).await.expect("the server");
        assert_eq!(found, "mongodb://127.0.0.1:27017/shop");
        assert_eq!(owners(&app), 1);
        // A second request works with the same pool.
        connection_string(&app, &request_to(shop.clone(), &keys)).await.expect("the server");
        assert_eq!(owners(&app), 1);

        // A secret without the value : no server, no pool.
        let unknown = bson::doc! { "_id": bson::oid::ObjectId::new(), "name": "erp", "type": "MONGO_DB", "connectionString": "gone" };
        assert!(connection_string(&app, &request_to(unknown, &keys)).await.is_err());
        assert_eq!(owners(&app), 1);

        // The pools nothing worked with for a while are forgotten, as the engines close them.
        app.pool_owners.sweep(Duration::from_secs(60));
        assert_eq!(owners(&app), 1);
        app.pool_owners.sweep(Duration::ZERO);
        assert_eq!(owners(&app), 0);
    }

    /// An instance whose connection string names a variable of the environment the server lists : read from it when the
    /// secret has no such value, and even when the account has no secret yet ; never a variable the server does not list.
    #[tokio::test]
    async fn a_connection_string_is_read_from_the_environment_the_secret_lacks() {
        let (app, _root) = crate::testing::app_with(&[
            ("am__passDBEncryptDecrypt", crate::testing::DB_KEY),
            ("am__secretsFromEnvironment", "SHOP_DB_*"),
            ("SHOP_DB_URL", "mongodb://127.0.0.1:27017/from_the_environment"),
            ("OTHER_DB_URL", "mongodb://never"),
        ])
        .await;
        let keys = bson::doc! { "main": "mongodb://127.0.0.1:27017/from_the_secret" };
        let instance = |path: &str| {
            bson::doc! { "_id": bson::oid::ObjectId::new(), "name": "shop", "type": "MONGO_DB", "connectionString": path }
        };
        let found = connection_string(&app, &request_to(instance("main"), &keys)).await.expect("the secret's");
        assert_eq!(found, "mongodb://127.0.0.1:27017/from_the_secret");
        let found =
            connection_string(&app, &request_to(instance("SHOP_DB_URL"), &keys)).await.expect("the environment's");
        assert_eq!(found, "mongodb://127.0.0.1:27017/from_the_environment");
        assert!(connection_string(&app, &request_to(instance("OTHER_DB_URL"), &keys)).await.is_err());
        // An account without a secret yet.
        let mut without = request_to(instance("SHOP_DB_URL"), &keys);
        without.common.secret = None;
        assert_eq!(
            secret_value(&app, &without, "connectionString").expect("read"),
            "mongodb://127.0.0.1:27017/from_the_environment"
        );
        let mut nothing = request_to(instance(""), &keys);
        nothing.common.secret = None;
        assert!(secret_value(&app, &nothing, "connectionString").is_err());
    }

    #[test]
    fn an_instance_finds_its_engine_by_the_name_of_its_type() {
        let engines = engines();
        assert_eq!(engines.names(), ["MARIA_DB", "MONGO_DB", "MYSQL_DB", "POSTGRE_SQL_DB"]);
        for name in engines.names() {
            assert_eq!(engines.get(name).map(|engine| engine.name()), Some(name));
        }
        assert!(engines.get("SQLITE_DB").is_none());
        let instance = bson::doc! { "name": "shop", "type": "POSTGRE_SQL_DB" };
        assert_eq!(engines.of_instance(&instance).map(|engine| engine.name()), Some("POSTGRE_SQL_DB"));
        assert!(engines.of_instance(&bson::doc! { "name": "shop" }).is_none());
    }

    #[test]
    fn the_family_of_a_database_follows_from_its_store() {
        let engines = engines();
        let family = |name: &str| engines.get(name).map(|engine| engine.family());
        assert_eq!(family("MONGO_DB"), Some(Family::Documents));
        for name in ["MYSQL_DB", "MARIA_DB", "POSTGRE_SQL_DB"] {
            assert_eq!(family(name), Some(Family::Sql), "{name}");
        }
        let dialect = |name: &str| engines.get(name).and_then(|engine| engine.sql()).map(sql::SqlDriver::dialect);
        assert_eq!(dialect("MYSQL_DB"), Some(Dialect::MYSQL));
        assert_eq!(dialect("MARIA_DB"), Some(Dialect::MARIADB));
        assert_eq!(dialect("POSTGRE_SQL_DB"), Some(Dialect::POSTGRESQL));
        assert!(dialect("MONGO_DB").is_none());
        assert!(engines.get("MONGO_DB").is_some_and(|engine| engine.documents().is_some()));
    }

    #[test]
    fn only_some_databases_put_their_tables_in_schemas() {
        let engines = engines();
        let schema = |name: &str| engines.get(name).and_then(|engine| engine.default_schema());
        assert_eq!(schema("POSTGRE_SQL_DB"), Some("public"));
        assert_eq!(schema("MYSQL_DB"), None);
        assert_eq!(schema("MONGO_DB"), None);

        assert_eq!(schema_and_table("orders", "dbo").ok(), Some(("dbo".to_owned(), "orders".to_owned())));
        assert_eq!(schema_and_table("sales.orders", "dbo").ok(), Some(("sales".to_owned(), "orders".to_owned())));
        assert!(schema_and_table("a.b.c", "dbo").is_err());
    }

    #[test]
    fn the_first_word_of_a_statement_says_whether_it_only_reads() {
        for sql in ["select 1", "  SELECT * from t", "Show tables", "\n\tdescribe t", "desc t", "EXPLAIN select 1"] {
            assert!(reads_only(&Bson::String(sql.to_owned())), "{sql}");
        }
        for sql in [
            "insert into t values (1)",
            "update t set a = 1",
            "selected",
            "with x as (select 1) select * from x",
            "",
            "(select 1)",
        ] {
            assert!(!reads_only(&Bson::String(sql.to_owned())), "{sql}");
        }
        assert!(!reads_only(&Bson::Int32(5)));
        assert!(!reads_only(&Bson::Undefined));
        // A statement in the words of MongoDB : a command which only reads is named by its first key.
        let engines = engines();
        let mongo = engines.get("MONGO_DB").expect("the engine");
        assert!(!mongo.writes(&bson::bson!({ "find": "people", "limit": 1 })));
        assert!(!mongo.writes(&bson::bson!({ "listIndexes": "people" })));
        assert!(mongo.writes(&bson::bson!({ "insert": "people", "documents": [] })));
        assert!(mongo.writes(&bson::bson!({ "aggregate": "people", "pipeline": [] })));
        assert!(mongo.writes(&Bson::String("find".to_owned())));
        let mysql = engines.get("MYSQL_DB").expect("the engine");
        assert!(!mysql.writes(&Bson::String("select 1".to_owned())));
        assert!(mysql.writes(&Bson::String("drop table t".to_owned())));
    }

    #[test]
    fn what_a_driver_refuses_is_an_error_of_javascript() {
        let Thrown::Exception(exception) = refused("TypeError", "no text") else { panic!("an exception") };
        assert_eq!(exception.message, "no text");
        assert_eq!(exception.stack.as_deref(), Some("TypeError: no text"));
    }

    #[test]
    fn a_later_engine_replaces_an_earlier_one_of_its_name() {
        let unused = Duration::from_secs(1);
        let engines = Engines::of([
            Arc::new(mysql::MySql::for_mysql(unused)) as Arc<dyn Engine>,
            Arc::new(mysql::MySql::for_mysql(unused)),
        ]);
        assert_eq!(engines.names(), ["MYSQL_DB"]);
    }

    #[test]
    fn no_driver_is_loaded_before_an_instance_of_its_kind_is_worked_with() {
        let engines = engines();
        assert_eq!(engines.names().len(), 4);
        assert!(engines.loaded().is_empty());
        // What is known of every kind without its driver loads none of them.
        for name in engines.names() {
            assert_eq!(engines.kind(name).map(|kind| kind.name), Some(name));
        }
        let instance = bson::doc! { "name": "shop", "type": "POSTGRE_SQL_DB" };
        assert_eq!(engines.kind_of(&instance).and_then(|kind| kind.default_schema), Some("public"));
        assert_eq!(engines.kind_of(&instance).map(|kind| kind.family), Some(Family::Sql));
        // The pools are retired and swept, as an instance which changes and every minute ask : a driver which is not
        // loaded has none, and is not loaded for that.
        engines.retire();
        engines.sweep(Duration::ZERO);
        assert!(engines.loaded().is_empty());
    }

    #[test]
    fn the_driver_of_a_kind_is_loaded_once_the_first_time_it_is_asked_for_and_no_other_with_it() {
        let engines = engines();
        let first = Arc::clone(engines.get("POSTGRE_SQL_DB").expect("the engine"));
        assert_eq!(engines.loaded(), ["POSTGRE_SQL_DB"]);
        // Asked again, it is the same driver, with the same pools : it is made once.
        assert!(Arc::ptr_eq(&first, engines.get("POSTGRE_SQL_DB").expect("the engine")));
        let instance = bson::doc! { "name": "shop", "type": "MYSQL_DB" };
        assert_eq!(engines.of_instance(&instance).map(|engine| engine.name()), Some("MYSQL_DB"));
        // MariaDB is reached through the crate of MySQL, but it is a kind of its own : it is not loaded with MySQL.
        assert_eq!(engines.loaded(), ["MYSQL_DB", "POSTGRE_SQL_DB"]);
        // What is known of a kind whose driver is loaded is what was known before.
        assert_eq!(engines.kind("MYSQL_DB"), Some(mysql::MYSQL));
    }

    #[test]
    fn an_instance_of_no_kind_the_process_knows_loads_no_driver() {
        let engines = engines();
        for instance in [
            bson::doc! { "name": "shop" },
            bson::doc! { "name": "shop", "type": "SQLITE_DB" },
            bson::doc! { "name": "shop", "type": "mysql_db" },
            bson::doc! { "name": "shop", "type": 5 },
            bson::doc! { "name": "shop", "type": Bson::Null },
        ] {
            assert!(engines.of_instance(&instance).is_none(), "{instance}");
            assert!(engines.kind_of(&instance).is_none(), "{instance}");
        }
        assert!(engines.get("").is_none());
        assert!(engines.kind("").is_none());
        assert!(engines.loaded().is_empty());
    }

    #[test]
    fn what_is_known_of_a_kind_without_its_driver_is_what_its_driver_says() {
        let engines = engines();
        let expected = [
            ("MARIA_DB", Family::Sql, None, 64, true),
            ("MONGO_DB", Family::Documents, None, 100, false),
            ("MYSQL_DB", Family::Sql, None, 64, true),
            ("POSTGRE_SQL_DB", Family::Sql, Some("public"), 63, false),
        ];
        assert_eq!(engines.names(), expected.map(|(name, ..)| name));
        for (name, family, default_schema, longest_index_name, tells_table_changes) in expected {
            let kind = engines.kind(name).expect("a kind");
            assert_eq!(kind, Kind { name, family, default_schema, longest_index_name, tells_table_changes });
            assert!(!engines.loaded().contains(&name), "{name} is known without its driver");
            let driver = engines.get(name).expect("its driver");
            assert_eq!(Kind::of(driver.as_ref()), kind, "{name}");
        }
        assert_eq!(engines.loaded(), engines.names());
    }

    /// What a kind says of the changes of its tables is what its driver does : a kind which says that its database
    /// tells none answers none, without a server, so not asking it loses nothing ; the others ask their server, and
    /// fail at an address nobody listens on.
    #[tokio::test]
    async fn only_the_kinds_which_tell_the_changes_of_their_tables_ask_their_server_for_them() {
        let (app, _root) = crate::testing::app().await;
        let engines = engines();
        for name in engines.names() {
            let tells = engines.kind(name).expect("a kind").tells_table_changes;
            let engine = Arc::clone(engines.get(name).expect("its driver"));
            let nobody = match name {
                "MONGO_DB" => "mongodb://127.0.0.1:1/?serverSelectionTimeoutMS=300&directConnection=true",
                "MYSQL_DB" | "MARIA_DB" => "mysql://root:secret@127.0.0.1:1/store",
                _ => "postgresql://postgres:secret@127.0.0.1:1/store",
            };
            let instance = bson::doc! {
                "name": "tried", "type": name, "connectionStringForTesting": nobody, "username": "u", "password": "p",
            };
            let mut common = crate::request::Common::of_account(Arc::new(bson::Document::new()));
            common.base_params = bson::doc! { "apiPath": "shop", "dbUser": "store", "collection": "orders" };
            let am = AmData {
                common,
                kind: crate::consts::InstanceApi { kind: crate::consts::InstanceApiKind::GetAll, schema: false },
                schema: None,
                instance: Arc::new(instance),
                engine: Arc::clone(&engine),
                deep_errors: Vec::new(),
                to_caller: false,
                to_code: false,
                rendered: None,
                fills: crate::instance::fills::Fills::default(),
            };
            let changes = engine.catalog().table_changes(&app, &am, "store", Some("orders")).await;
            if tells {
                assert!(changes.is_err(), "{name} asks its server : {changes:?}");
            } else {
                assert_eq!(changes.ok(), Some(Vec::new()), "{name} answers nothing");
            }
        }
    }

    /// An engine which counts what is asked of its connections : MongoDB for everything else.
    #[derive(Debug)]
    struct Counting {
        name: &'static str,
        documents: mongo::MongoDb,
        retired: AtomicUsize,
        swept: AtomicUsize,
    }

    impl Counting {
        fn named(name: &'static str) -> Arc<Self> {
            let (retired, swept) = (AtomicUsize::new(0), AtomicUsize::new(0));
            Arc::new(Self { name, documents: mongo::MongoDb::default(), retired, swept })
        }

        /// How many times its connections were retired, and swept.
        fn asked(&self) -> (usize, usize) {
            (self.retired.load(Ordering::SeqCst), self.swept.load(Ordering::SeqCst))
        }
    }

    impl Engine for Counting {
        fn name(&self) -> &'static str {
            self.name
        }

        fn store(&self) -> Store<'_> {
            self.documents.store()
        }

        fn catalog(&self) -> &dyn catalog::Catalog {
            self.documents.catalog()
        }

        fn run_plain<'a>(
            &'a self,
            app: &'a App,
            am: &'a AmData,
            database: &'a str,
            query: &'a Bson,
        ) -> BoxFuture<'a, Outcome<Bson>> {
            self.documents.run_plain(app, am, database, query)
        }

        fn try_connection<'a>(&'a self, app: &'a App, am: &'a AmData) -> BoxFuture<'a, Outcome<()>> {
            self.documents.try_connection(app, am)
        }

        fn retire(&self) {
            self.retired.fetch_add(1, Ordering::SeqCst);
        }

        fn sweep(&self, _unused: Duration) {
            self.swept.fetch_add(1, Ordering::SeqCst);
        }
    }

    /// `engine` as a kind of [`Engines`] whose driver is made the first time it is asked for : `made` counts how many
    /// times it is, and each making takes `slow`.
    fn counted(engine: &Arc<Counting>, made: &Arc<AtomicUsize>, slow: Duration) -> Slot {
        let (engine, made) = (Arc::clone(engine), Arc::clone(made));
        let kind = Kind { name: engine.name, longest_index_name: 100, ..mongo::KIND };
        Slot::lazy(kind, move || {
            made.fetch_add(1, Ordering::SeqCst);
            std::thread::sleep(slow);
            Arc::clone(&engine) as Arc<dyn Engine>
        })
    }

    #[test]
    fn retiring_and_sweeping_the_pools_reach_the_loaded_drivers_only() {
        let (first, second) = (Counting::named("FIRST_DB"), Counting::named("SECOND_DB"));
        let (made_first, made_second) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let engines = Engines::of_slots([
            counted(&first, &made_first, Duration::ZERO),
            counted(&second, &made_second, Duration::ZERO),
        ]);
        let made = || (made_first.load(Ordering::SeqCst), made_second.load(Ordering::SeqCst));
        engines.retire();
        engines.sweep(Duration::ZERO);
        // Neither driver was made for it.
        assert_eq!(made(), (0, 0));
        assert!(engines.loaded().is_empty());

        assert!(engines.get("FIRST_DB").is_some());
        engines.retire();
        engines.sweep(Duration::from_secs(60));
        // The loaded one is asked, as every driver was before : its connections are closed in time.
        assert_eq!(first.asked(), (1, 1));
        assert_eq!(second.asked(), (0, 0));
        assert_eq!(made(), (1, 0));
        assert_eq!(engines.loaded(), ["FIRST_DB"]);
    }

    #[test]
    fn threads_which_ask_for_a_driver_at_once_load_it_once() {
        let counting = Counting::named("FIRST_DB");
        let made = Arc::new(AtomicUsize::new(0));
        // Making it takes a while : the other threads ask while it is made.
        let engines = Engines::of_slots([counted(&counting, &made, Duration::from_millis(50))]);
        let start = std::sync::Barrier::new(16);
        let drivers: Vec<Arc<dyn Engine>> = std::thread::scope(|scope| {
            let asking: Vec<_> = (0..16)
                .map(|_| {
                    scope.spawn(|| {
                        start.wait();
                        Arc::clone(engines.get("FIRST_DB").expect("the driver"))
                    })
                })
                .collect();
            asking.into_iter().map(|thread| thread.join().expect("the thread asks")).collect()
        });
        assert_eq!(made.load(Ordering::SeqCst), 1);
        assert_eq!(drivers.len(), 16);
        assert!(drivers.iter().all(|driver| Arc::ptr_eq(driver, &drivers[0])));
    }

    #[test]
    fn engines_which_are_made_already_count_as_loaded() {
        let engines = Engines::of([Arc::new(postgres::PostgreSql::default()) as Arc<dyn Engine>]);
        assert_eq!(engines.loaded(), ["POSTGRE_SQL_DB"]);
        assert_eq!(engines.kind("POSTGRE_SQL_DB"), Some(postgres::KIND));
    }

    /// What is logged on the thread of a test : the message of each entry.
    #[derive(Clone, Default)]
    struct Logged(Arc<parking_lot::Mutex<Vec<String>>>);

    /// The message of an entry of the log.
    struct Message(String);

    impl tracing::field::Visit for Message {
        fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
            if field.name() == "message" {
                self.0 = format!("{value:?}");
            }
        }
    }

    impl tracing::Subscriber for Logged {
        fn enabled(&self, metadata: &tracing::Metadata<'_>) -> bool {
            *metadata.level() <= tracing::Level::INFO
        }

        fn new_span(&self, _span: &tracing::span::Attributes<'_>) -> tracing::span::Id {
            tracing::span::Id::from_u64(1)
        }

        fn record(&self, _span: &tracing::span::Id, _values: &tracing::span::Record<'_>) {}

        fn record_follows_from(&self, _span: &tracing::span::Id, _follows: &tracing::span::Id) {}

        fn event(&self, event: &tracing::Event<'_>) {
            let mut message = Message(String::new());
            event.record(&mut message);
            self.0.lock().push(message.0);
        }

        fn enter(&self, _span: &tracing::span::Id) {}

        fn exit(&self, _span: &tracing::span::Id) {}
    }

    #[test]
    fn a_driver_which_is_loaded_is_said_in_the_log_once_and_noted_for_the_process() {
        // In a process of its own : the log finds out once which subscribers listen to a place of the code, and a
        // place which another test reaches at the moment this one comes misses the subscriber of this one.
        if crate::testing::ran_alone(
            "engine::tests::a_driver_which_is_loaded_is_said_in_the_log_once_and_noted_for_the_process",
        ) {
            return;
        }
        let logged = Logged::default();
        let engines = engines();
        {
            let _logging = tracing::subscriber::set_default(logged.clone());
            assert!(engines.kind("MARIA_DB").is_some());
            assert!(logged.0.lock().is_empty(), "what is known of a kind loads nothing");
            for _ in 0..3 {
                assert!(engines.get("MARIA_DB").is_some());
            }
        }
        let said = logged.0.lock().clone();
        assert_eq!(
            said,
            ["🔌 [DB DRIVER] MARIA_DB : loaded, an instance of this kind is worked with for the first time"]
        );
        assert!(loaded_by_this_process().contains(&"MARIA_DB"));
    }
}
