//! The connections to the database servers of the instances, counted where they go : every kind of database, on a
//! real server, reached through a proxy of the test which counts the connections through it. The code of a custom API
//! calls `g.sys.db.gen.getAllGen` ([`crate::sys`]) and `g.sys.system.executeQuery`, as it does in a sandbox, and the
//! secret of the account names the connection string, as the panel saves it.
//!
//! What is checked, for each kind :
//!
//! - a connection string which changes (the secret of the account saved anew) : the next call connects to the new
//!   address, the connections to the old one are closed (also the one a statement ran on while the secret was saved,
//!   once that statement is done), and none is made to the old address again ;
//! - a pool holds no more connections than its instance allows (`maxPoolConnections`), many calls at once wait for a
//!   connection of the pool and never make more, and the connections are used again from one call to the next : calls
//!   which fail and calls which are given up on the way leave no connection behind and no place of the pool taken ;
//! - what nothing used for a while is closed by the sweep of every minute, and a later call connects again ;
//! - an instance saved anew with another path of the secret : the next call connects to the address of that path,
//!   and the connections to the one before are closed ;
//! - two servers of one installation : a secret saved on one is what both read at once (`g.sys.system.getSecret`),
//!   and both close their connections to the old address ; an instance saved on one is followed by the other.
//!
//! API Maker's own database is an embedded store of each test, with `AM_TEST_REDIS`. Each kind runs when its variable
//! is set (the scratch servers of `scripts/test-all/services.sh`) :
//!
//! ```sh
//! AM_TEST_MONGODB='mongodb://127.0.0.1:27197/am_test_all?replicaSet=rs0&directConnection=true' AM_TEST_REDIS=127.0.0.1:6497 \
//! AM_TEST_MYSQL='mysql://root:scratch@127.0.0.1:33417' AM_TEST_MARIADB='mysql://root:scratch@127.0.0.1:33418' \
//! AM_TEST_POSTGRESQL='postgres://postgres:scratch@127.0.0.1:54417/postgres' \
//! CARGO_PROFILE_DEV_CODEGEN_BACKEND=llvm cargo test -p am-core --lib engine::pool_live_tests
//! ```
//!
//! `AM_TEST_BENCH=1` also times the reads of a secret and of rows by code ([`a_secret_is_read_by_code_in_microseconds`]).

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use am_sandbox::{Called, Calls as _, There, Wrong};
use bson::oid::ObjectId;
use bson::{Bson, Document, doc};
use futures_util::future::BoxFuture;
use tokio::net::{TcpListener, TcpStream};

use crate::app::{App, collection};
use crate::sys::Sys;

/// The rows of the table of the test.
const ROWS: i64 = 5;
/// The most connections the pool of the instance of the test may hold.
const MOST: usize = 3;
/// How long the connections of a pool which was let go may take to be closed : a client of MongoDB ends its sessions
/// first.
const CLOSING: Duration = Duration::from_secs(15);

// ───────────────────────────────────────── a proxy which counts ─────────────────────────────────────────

/// A proxy of TCP in front of a database server, which counts the connections through it.
#[derive(Debug)]
struct Proxy {
    port: u16,
    counts: Arc<Counts>,
}

#[derive(Debug, Default)]
struct Counts {
    /// The connections open now.
    open: AtomicUsize,
    /// The most which were open at once.
    most: AtomicUsize,
    /// Every connection made through it.
    made: AtomicUsize,
}

impl Proxy {
    /// A proxy on a free port to `target` (`host:port`). A connection counts as open for as long as its client keeps
    /// it : the moment the client closes it (or drops it), it is closed, whatever the server still sends.
    async fn to(target: &str) -> Self {
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

        let listener = TcpListener::bind("127.0.0.1:0").await.expect("a free port");
        let port = listener.local_addr().expect("an address").port();
        let counts = Arc::new(Counts::default());
        let (target, kept) = (target.to_owned(), Arc::clone(&counts));
        tokio::spawn(async move {
            while let Ok((inbound, _)) = listener.accept().await {
                let (target, counts) = (target.clone(), Arc::clone(&kept));
                counts.made.fetch_add(1, Ordering::SeqCst);
                let now = counts.open.fetch_add(1, Ordering::SeqCst) + 1;
                counts.most.fetch_max(now, Ordering::SeqCst);
                tokio::spawn(async move {
                    let Ok(outbound) = TcpStream::connect(&target).await else {
                        counts.open.fetch_sub(1, Ordering::SeqCst);
                        return;
                    };
                    let _ = inbound.set_nodelay(true);
                    let _ = outbound.set_nodelay(true);
                    let (mut client_reads, mut client_writes) = inbound.into_split();
                    let (mut server_reads, mut server_writes) = outbound.into_split();
                    // What the server says goes to the client for as long as both are there.
                    let answers = tokio::spawn(async move {
                        let _ = tokio::io::copy(&mut server_reads, &mut client_writes).await;
                        let _ = client_writes.shutdown().await;
                    });
                    // What the client says goes to the server ; its end is the end of the connection.
                    let mut buffer = vec![0_u8; 16 * 1024];
                    loop {
                        match client_reads.read(&mut buffer).await {
                            Ok(0) | Err(_) => break,
                            Ok(read) => {
                                if server_writes.write_all(&buffer[..read]).await.is_err() {
                                    break;
                                }
                            }
                        }
                    }
                    counts.open.fetch_sub(1, Ordering::SeqCst);
                    let _ = server_writes.shutdown().await;
                    answers.abort();
                });
            }
        });
        Self { port, counts }
    }

    fn open(&self) -> usize {
        self.counts.open.load(Ordering::SeqCst)
    }

    fn most(&self) -> usize {
        self.counts.most.load(Ordering::SeqCst)
    }

    fn made(&self) -> usize {
        self.counts.made.load(Ordering::SeqCst)
    }

    /// The most open at once counts from now on.
    fn count_from_now(&self) {
        self.counts.most.store(self.open(), Ordering::SeqCst);
    }

    /// Waits until the number of open connections is `wanted`, at most `patience` : the number there is then.
    async fn until_open(&self, wanted: impl Fn(usize) -> bool, patience: Duration) -> usize {
        let started = Instant::now();
        loop {
            let open = self.open();
            if wanted(open) || started.elapsed() >= patience {
                return open;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
}

// ───────────────────────────────────────── the kinds of database ─────────────────────────────────────────

/// A kind of database the test runs on : where its server is, and how its connection string names an address.
#[derive(Debug, Clone)]
struct Kind {
    /// The type of the instance (`EInstanceType`).
    name: &'static str,
    /// `host:port` of the server.
    server: String,
    /// The connection string through a port of this machine.
    connection: fn(&Kind, u16) -> String,
    /// What the variable of the server says (its user, its password, its database).
    said: String,
    /// The database the calls of the code name, made by [`Kind::setup`].
    database: String,
    /// The table of the rows, as the calls of the code name it.
    table: String,
    /// A statement which takes `seconds` on the server (`None` : the kind has no such statement here).
    sleep: Option<fn(u32) -> String>,
}

/// `host:port` after the `@` of a URL, up to the next `/` or `?`.
fn address_of_url(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let authority = rest.split(['/', '?']).next().unwrap_or_default();
    authority.rsplit_once('@').map_or(authority, |(_, host)| host).to_owned()
}

/// A URL with its `host:port` replaced.
fn url_through(url: &str, port: u16) -> String {
    let address = address_of_url(url);
    url.replacen(&address, &format!("127.0.0.1:{port}"), 1)
}

impl Kind {
    /// The kinds whose servers the machine has, by their names (`MONGO_DB`, `MYSQL_DB` …).
    fn of(name: &str, test: &str) -> Option<Self> {
        let env = |variable: &str| std::env::var(variable).ok().filter(|value| !value.is_empty());
        // Every kind needs API Maker's own database and the Redis of the installation.
        env("AM_TEST_MONGODB")?;
        env("AM_TEST_REDIS")?;
        // The names of what the test makes on a server : its own, as the tests run at once.
        let tag = format!("{test}_{}", std::process::id());
        Some(match name {
            "MONGO_DB" => {
                let said = env("AM_TEST_MONGODB")?;
                Self {
                    name: "MONGO_DB",
                    server: address_of_url(&said),
                    connection: |_, port| format!("mongodb://127.0.0.1:{port}/?directConnection=true"),
                    said,
                    database: format!("am_{tag}"),
                    table: "items".to_owned(),
                    sleep: None,
                }
            }
            "MYSQL_DB" | "MARIA_DB" => {
                let variable = if name == "MYSQL_DB" { "AM_TEST_MYSQL" } else { "AM_TEST_MARIADB" };
                let said = env(variable)?;
                let database = format!("am_{tag}");
                Self {
                    name: if name == "MYSQL_DB" { "MYSQL_DB" } else { "MARIA_DB" },
                    server: address_of_url(&said),
                    connection: |kind, port| format!("{}/{}", url_through(&kind.said, port), kind.database),
                    said,
                    database,
                    table: "items".to_owned(),
                    sleep: Some(|seconds| format!("SELECT SLEEP({seconds}) AS slept")),
                }
            }
            "POSTGRE_SQL_DB" => {
                let said = env("AM_TEST_POSTGRESQL")?;
                let database = said.rsplit_once('/').map_or("postgres", |(_, database)| database).to_owned();
                Self {
                    name: "POSTGRE_SQL_DB",
                    server: address_of_url(&said),
                    connection: |kind, port| url_through(&kind.said, port),
                    said,
                    database,
                    table: format!("am_{tag}"),
                    sleep: Some(|seconds| format!("SELECT pg_sleep({seconds}) AS slept")),
                }
            }
            _ => return None,
        })
    }

    /// What the secret of the account holds for a connection through `port` (`db.url`), and through `other` when it
    /// is given (`db.url2`, which an instance can be changed to).
    fn keys(&self, port: u16, other: Option<u16>) -> Document {
        let mut db = doc! { "url": (self.connection)(self, port) };
        if let Some(other) = other {
            db.insert("url2", (self.connection)(self, other));
        }
        doc! { "db": db }
    }

    /// The statements which make the table of the test with its rows, each in the database it names.
    fn setup(&self) -> Vec<(String, String)> {
        let rows: Vec<String> = (1..=ROWS).map(|n| format!("({n}, 'item {n}')")).collect();
        let rows = rows.join(", ");
        match self.name {
            "MYSQL_DB" | "MARIA_DB" => {
                let database = &self.database;
                vec![
                    (String::new(), format!("DROP DATABASE IF EXISTS `{database}`")),
                    (String::new(), format!("CREATE DATABASE `{database}`")),
                    (String::new(), format!("CREATE TABLE `{database}`.items (id INT PRIMARY KEY, title VARCHAR(40))")),
                    (String::new(), format!("INSERT INTO `{database}`.items (id, title) VALUES {rows}")),
                ]
            }
            "POSTGRE_SQL_DB" => {
                let table = &self.table;
                vec![
                    (self.database.clone(), format!("DROP TABLE IF EXISTS {table}")),
                    (
                        self.database.clone(),
                        format!("CREATE TABLE {table} (id integer PRIMARY KEY, title varchar(40))"),
                    ),
                    (self.database.clone(), format!("INSERT INTO {table} (id, title) VALUES {rows}")),
                ]
            }
            _ => Vec::new(),
        }
    }

    /// The statements which remove what the test made.
    fn teardown(&self) -> Vec<(String, String)> {
        match self.name {
            "MYSQL_DB" | "MARIA_DB" => vec![(String::new(), format!("DROP DATABASE IF EXISTS `{}`", self.database))],
            "POSTGRE_SQL_DB" => vec![(self.database.clone(), format!("DROP TABLE IF EXISTS {}", self.table))],
            _ => Vec::new(),
        }
    }
}

// ───────────────────────────────────────── the runner of the code ─────────────────────────────────────────

/// The runner of the code : what is written for it comes as values.
#[derive(Debug)]
struct Runner;

impl There for Runner {
    fn runtime(&self) -> &str {
        "node"
    }

    fn ask<'a>(&'a self, what: &'a str, _of: Bson) -> BoxFuture<'a, Result<Bson, Wrong>> {
        Box::pin(async move { Err(Wrong::said(&format!("the runner of the test does not do '{what}'"))) })
    }
}

/// What a call gave the code : its value, the rows written for the runner read back. The errors of a call which failed.
fn value_of(called: Called) -> Result<Bson, Vec<Bson>> {
    match (called.outcome, called.written) {
        (Ok(_), Some(written)) => {
            let text = String::from_utf8_lossy(&written.json).into_owned();
            let read = am_value::json::parse(&text).unwrap_or(Bson::Null);
            Ok(if written.plain { read } else { am_sandbox::value::read(read) })
        }
        (Ok(value), None) => Ok(value),
        (Err(errors), _) => Err(errors),
    }
}

// ───────────────────────────────────────── an installation ─────────────────────────────────────────

/// A server of an installation with one account, its default secret and its instance `db`.
struct Live {
    app: Arc<App>,
    _root: tempfile::TempDir,
    kind: Kind,
    api_path: String,
    user_id: ObjectId,
    secret_id: ObjectId,
    instance_id: ObjectId,
    /// The port of the second connection string of the secret (`db.url2`), when it has one.
    other_port: Option<u16>,
}

impl Live {
    /// The installation, its account, its secret (the connection through `port`), its instance and the table of the
    /// test. `None` without the servers the test needs. A server which `listens` hears what the other servers of the
    /// installation write, as a server does : every save of a secret anywhere then retires its pools, so only the
    /// tests of several servers listen (the tests run at once, on one Redis).
    async fn start(test: &str, kind: Kind, port: u16, listens: bool) -> Option<Self> {
        Self::start_with(test, kind, port, None, listens).await
    }

    /// [`Live::start`] with a second connection string in the secret (`db.url2`), through `other`.
    async fn start_with(test: &str, kind: Kind, port: u16, other: Option<u16>, listens: bool) -> Option<Self> {
        let (app, root) = crate::testing::installation_with(test, &[]).await?;
        // What the other servers of the installation write is heard, as a server hears it (`boot::connect_meta`).
        if listens {
            listen_to_the_others(&app);
        }
        let (user_id, secret_id, instance_id) = (ObjectId::new(), ObjectId::new(), ObjectId::new());
        let database = app.meta.database();
        let user = doc! {
            "_id": user_id, "name": test, "apiPath": test, "email": format!("{test}@pools.test"), "userType": "ADMIN",
            "active": true,
        };
        database.collection::<Document>(collection::USERS).insert_one(user).await.expect("the account");
        let instance = doc! {
            "_id": instance_id, "user": user_id, "active": true, "name": "db", "type": kind.name,
            "connectionString": "db.url", "maxPoolConnections": i64::try_from(MOST).unwrap_or(3),
        };
        database.collection::<Document>(collection::INSTANCES).insert_one(instance).await.expect("the instance");
        let secret = doc! {
            "_id": secret_id, "user": user_id, "name": "Default", "isDefault": true, "active": true,
            "keys": encrypted_keys(&kind.keys(port, other)),
        };
        database.collection::<Document>(collection::SECRETS).insert_one(secret).await.expect("the secret");
        app.meta.cache().invalidate_all();
        let api_path = test.to_owned();
        let live = Self { app, _root: root, kind, api_path, user_id, secret_id, instance_id, other_port: other };
        live.make_table().await;
        Some(live)
    }

    /// Another server of the same installation, which hears what the others write.
    async fn other_server(&self) -> (Arc<App>, tempfile::TempDir) {
        let id = format!("POOLS_{}", ObjectId::new().to_hex());
        let (other, root) = crate::testing::another_server(&self.app, &[("uniqueServerId", id.as_str())]).await;
        listen_to_the_others(&other);
        (other, root)
    }

    /// `g.sys` of the code of a custom API of the account, on a server.
    fn sys_of(&self, app: &Arc<App>) -> Sys {
        Sys::new(Arc::clone(app), "CUSTOM_APIS", &self.api_path, &doc! { "headers": {}, "params": {} })
    }

    /// `g.sys.db.gen.getAllGen` of the table of the test, on a server : its rows.
    async fn rows_on(&self, app: &Arc<App>) -> Result<Vec<Bson>, Vec<Bson>> {
        let asked = doc! {
            "instance": "db", "database": &self.kind.database, "collection": &self.kind.table,
            "queryParams": { "sort": if self.kind.name == "MONGO_DB" { "_id" } else { "id" } },
        };
        let called = self.sys_of(app).call("db.gen.getAllGen", vec![Bson::Document(asked)], Arc::new(Runner)).await;
        match value_of(called)? {
            Bson::Array(rows) => Ok(rows),
            other => Err(vec![Bson::String(format!("no rows : {other}"))]),
        }
    }

    async fn rows(&self) -> Result<Vec<Bson>, Vec<Bson>> {
        self.rows_on(&self.app).await
    }

    /// `g.sys.system.getSecret` of a path, on a server.
    async fn secret_on(&self, app: &Arc<App>, path: &str) -> Result<Bson, Vec<Bson>> {
        let sys = self.sys_of(app);
        value_of(sys.call("system.getSecret", vec![Bson::String(path.to_owned())], Arc::new(Runner)).await)
    }

    /// Saves the secret anew with the connection through `port`, as the panel saves it : written, then what the save of
    /// a secret drops dropped (`secrets::post`, `flush_all_caches`).
    async fn save_secret(&self, port: u16) {
        self.app
            .meta
            .database()
            .collection::<Document>(collection::SECRETS)
            .update_one(
                doc! { "_id": self.secret_id },
                doc! { "$set": { "keys": encrypted_keys(&self.kind.keys(port, self.other_port)) } },
            )
            .await
            .expect("the secret is saved");
        crate::sites::hooks::common::flush_all_caches(&self.app).await;
    }

    /// Saves the instance anew, on a server, with the connection string another path of the secret names, as the panel
    /// saves it : written, then every server told (`sites::written`, and the event of the instances of
    /// `instances::post`).
    async fn change_instance_on(&self, app: &Arc<App>, path: &str) {
        app.meta
            .database()
            .collection::<Document>(collection::INSTANCES)
            .update_one(doc! { "_id": self.instance_id }, doc! { "$set": { "connectionString": path } })
            .await
            .expect("the instance is saved");
        crate::sites::written(app, collection::INSTANCES).await;
        let id = self.instance_id.to_hex();
        app.events.pool_destroyed(&id).await;
        app.meta.cache().pools_destroyed(&id);
    }

    async fn make_table(&self) {
        if self.kind.name == "MONGO_DB" {
            let client = mongodb::Client::with_uri_str(&self.kind.said).await.expect("a client of MongoDB");
            let database = client.database(&self.kind.database);
            let _ = database.drop().await;
            let rows: Vec<Document> = (1..=ROWS).map(|n| doc! { "_id": n, "title": format!("item {n}") }).collect();
            database.collection::<Document>("items").insert_many(rows).await.expect("the rows");
            client.shutdown().immediate(true).await;
            return;
        }
        for (database, statement) in self.kind.setup() {
            self.direct(&database, &statement).await.unwrap_or_else(|error| panic!("{statement} : {error}"));
        }
    }

    /// Runs a statement on the server itself, not through a proxy : for what the test makes and removes.
    async fn direct(&self, database: &str, sql: &str) -> Result<Bson, String> {
        let said = crate::system::indexes::said;
        let user = crate::testing::fresh_user(&self.app, self.user_id)
            .await
            .map_err(|thrown| said(&thrown))?
            .ok_or("no account")?;
        let instance = doc! {
            "_id": ObjectId::new(), "user": self.user_id, "active": true, "name": "direct", "type": self.kind.name,
            "connectionStringForTesting": self.direct_connection(),
        };
        let (am, engine) = crate::sites::instances::reach(&self.app, &Arc::new(user), Arc::new(instance), database, "")
            .await
            .map_err(|thrown| said(&thrown))?;
        engine.plain(&self.app, &am, database, &Bson::String(sql.to_owned())).await.map_err(|thrown| said(&thrown))
    }

    /// The connection string of the server itself.
    fn direct_connection(&self) -> String {
        self.kind.said.clone()
    }

    /// Removes what the test made : the table, API Maker's database.
    async fn end(self) {
        if self.kind.name == "MONGO_DB"
            && let Ok(client) = mongodb::Client::with_uri_str(&self.kind.said).await
        {
            let _ = client.database(&self.kind.database).drop().await;
            client.shutdown().immediate(true).await;
        }
        // The pools of the test go first : a database which is removed has no client then.
        self.app.retire_pools();
        for (database, statement) in self.kind.teardown() {
            if let Err(error) = self.direct(&database, &statement).await {
                panic!("what the test made is not removed : {statement} : {error}");
            }
        }
        self.app.retire_pools();
        crate::testing::drop_database(&self.app).await;
    }
}

/// The keys of a secret as the database keeps them : the JSON of what its code exported, encrypted.
fn encrypted_keys(keys: &Document) -> String {
    let text = am_value::json::to_string(&Bson::Document(keys.clone()));
    am_crypto::fixed_iv::encrypt(&text, crate::testing::DB_KEY).expect("a key of the right length")
}

/// A server of the test hears the cache events of the others on the Redis of the installation, as a server does.
fn listen_to_the_others(app: &Arc<App>) {
    let Some(node) = app.settings.am.redis_internal.nodes.first() else { return };
    let Ok(client) = am_meta::events::client(&node.host, node.port, &node.pass) else { return };
    let cache = Arc::clone(app.meta.cache());
    tokio::spawn(am_meta::events::listen(client, cache, app.settings.identity.unique_process_id.clone()));
}

/// Waits until the cache of a server hears the others (it is off until then, `MetaCache::set_enabled`).
async fn until_it_hears(app: &App) {
    let started = Instant::now();
    while !app.meta.cache().is_enabled() {
        assert!(started.elapsed() < Duration::from_secs(10), "the server hears the others within 10 seconds");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// The ids of the rows, as the code gets them.
fn ids(rows: &[Bson]) -> Vec<i64> {
    #[expect(clippy::cast_possible_truncation, reason = "the small ids of the test")]
    rows.iter()
        .map(|row| {
            let row = row.as_document().expect("a row");
            let id = row.get("id").or_else(|| row.get("_id")).and_then(am_value::js::value::as_number);
            id.unwrap_or_else(|| panic!("an id : {row}")) as i64
        })
        .collect()
}

fn all_ids() -> Vec<i64> {
    (1..=ROWS).collect()
}

// ───────────────────────────────────────── the checks ─────────────────────────────────────────

/// A changed connection string : new connections to the new address, none left or made to the old one.
async fn check_a_changed_connection_string(test: &str, name: &str) {
    let Some(kind) = Kind::of(name, test) else { return };
    let (old, new, third) =
        (Proxy::to(&kind.server).await, Proxy::to(&kind.server).await, Proxy::to(&kind.server).await);
    let Some(live) = Live::start_with(test, kind, old.port, Some(third.port), false).await else { return };
    let kind = live.kind.name;
    assert_eq!(ids(&live.rows().await.unwrap_or_else(|errors| panic!("{kind} : {errors:?}"))), all_ids(), "{kind}");
    assert!(old.open() >= 1, "{kind} : the call connected through the old address");

    // A statement which runs while the secret is saved goes on on its connection, and is answered.
    let slow = live.kind.sleep.map(|sleep| {
        let (app, path, database) = (Arc::clone(&live.app), live.api_path.clone(), live.kind.database.clone());
        tokio::spawn(async move {
            let asked = doc! { "instance": "db", "database": database, "query": sleep(2) };
            let sys = Sys::new(app, "CUSTOM_APIS", &path, &doc! { "headers": {}, "params": {} });
            value_of(sys.call("system.executeQuery", vec![Bson::Document(asked)], Arc::new(Runner)).await)
        })
    });
    if slow.is_some() {
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    live.save_secret(new.port).await;

    // The next call connects to the new address.
    assert_eq!(ids(&live.rows().await.unwrap_or_else(|errors| panic!("{kind} : {errors:?}"))), all_ids(), "{kind}");
    assert!(new.made() >= 1, "{kind} : the call after the save connected through the new address");
    if let Some(slow) = slow {
        let answered = slow.await.expect("the slow statement");
        assert!(answered.is_ok(), "{kind} : the statement which ran while the secret was saved : {answered:?}");
    }
    // Every connection to the old address is closed, also the one of the statement which ran meanwhile, and none is
    // made to it any more.
    let left = old.until_open(|open| open == 0, CLOSING).await;
    assert_eq!(left, 0, "{kind} : connections left open to the old address");
    let made_before = old.made();
    for _ in 0..3 {
        assert!(live.rows().await.is_ok(), "{kind}");
    }
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(old.made(), made_before, "{kind} : no connection is made to the old address after the save");
    assert!(new.open() >= 1, "{kind} : the pool keeps its connections to the new address");

    // The instance is saved anew with another path of the secret : the next call connects to the address that path
    // names, and the connections to the one before are closed.
    live.change_instance_on(&live.app, "db.url2").await;
    assert_eq!(ids(&live.rows().await.unwrap_or_else(|errors| panic!("{kind} : {errors:?}"))), all_ids(), "{kind}");
    assert!(third.made() >= 1, "{kind} : the call after the instance was saved connected through the path it names");
    let left = new.until_open(|open| open == 0, CLOSING).await;
    assert_eq!(left, 0, "{kind} : connections left open to the address before the instance was saved");
    live.end().await;
}

/// A pool keeps to its size, and keeps its connections : under many calls at once, after calls which fail and after
/// calls which are given up on the way.
async fn check_the_size_of_a_pool(test: &str, name: &str) {
    let Some(kind) = Kind::of(name, test) else { return };
    let proxy = Proxy::to(&kind.server).await;
    let Some(live) = Live::start(test, kind, proxy.port, false).await else { return };
    let kind = live.kind.name;
    // A client of MongoDB keeps a pool of its own size, and connections of its own which watch the server.
    let most = if kind == "MONGO_DB" { 80 + 2 } else { MOST };
    assert!(live.rows().await.is_ok(), "{kind}");
    proxy.count_from_now();
    let live = Arc::new(live);

    // Many calls at once, three times : every one is answered, the pool never holds more than it may, and the
    // connections of the first round are the ones of the next rounds.
    let mut made_after_first = 0;
    for round in 0..3 {
        let calls: Vec<_> = (0..40)
            .map(|_| {
                let live = Arc::clone(&live);
                tokio::spawn(async move { live.rows().await.map(|rows| ids(&rows)) })
            })
            .collect();
        for call in calls {
            let answered = call.await.expect("a call");
            assert_eq!(answered.as_ref().ok(), Some(&all_ids()), "{kind} : round {round} : {answered:?}");
        }
        assert!(proxy.most() <= most, "{kind} : round {round} : {} connections at once, {most} at most", proxy.most());
        if round == 0 {
            made_after_first = proxy.made();
        }
    }
    if kind != "MONGO_DB" {
        assert_eq!(proxy.made(), made_after_first, "{kind} : the later rounds used the connections of the first");
        assert!(proxy.made() <= MOST, "{kind} : {} connections made for 120 calls", proxy.made());
    }

    // Calls which fail (a table which is not there) : answered with their error, the connection kept.
    let made = proxy.made();
    for _ in 0..10 {
        let asked = doc! { "instance": "db", "database": &live.kind.database, "collection": "no_such_table_of_pools" };
        let called =
            live.sys_of(&live.app).call("db.gen.getAllGen", vec![Bson::Document(asked)], Arc::new(Runner)).await;
        let failed = value_of(called);
        if kind != "MONGO_DB" {
            assert!(failed.is_err(), "{kind} : a table which is not there : {failed:?}");
        }
    }
    assert!(live.rows().await.is_ok(), "{kind}");
    if kind != "MONGO_DB" {
        assert_eq!(proxy.made(), made, "{kind} : the calls which failed left their connections in the pool");
    }

    // Calls given up on the way (their caller went) : the places of the pool they held are free again.
    if let Some(sleep) = live.kind.sleep {
        for _ in 0..(MOST * 2) {
            let asked = doc! { "instance": "db", "database": &live.kind.database, "query": sleep(3) };
            let sys = live.sys_of(&live.app);
            let call = sys.call("system.executeQuery", vec![Bson::Document(asked)], Arc::new(Runner));
            assert!(tokio::time::timeout(Duration::from_millis(300), call).await.is_err(), "{kind} : given up");
        }
        let started = Instant::now();
        for _ in 0..10 {
            let answered = tokio::time::timeout(Duration::from_secs(20), live.rows()).await;
            assert!(matches!(answered, Ok(Ok(_))), "{kind} : a call after calls which were given up : {answered:?}");
        }
        assert!(started.elapsed() < Duration::from_secs(20), "{kind} : the pool had its places back");
        assert!(proxy.most() <= most, "{kind} : {} connections at once, {most} at most", proxy.most());
    }
    let Ok(live) = Arc::try_unwrap(live) else { panic!("the calls are over") };
    live.end().await;
}

/// The sweep of every minute closes what nothing used, and the next call connects again.
async fn check_the_sweep(test: &str, name: &str) {
    let Some(kind) = Kind::of(name, test) else { return };
    let proxy = Proxy::to(&kind.server).await;
    let Some(live) = Live::start(test, kind, proxy.port, false).await else { return };
    let kind = live.kind.name;
    assert!(live.rows().await.is_ok(), "{kind}");
    assert!(proxy.open() >= 1, "{kind}");
    // Nothing is used meanwhile : every connection goes. (What API Maker asks the server beside the call ends first.)
    let since = Instant::now();
    while proxy.open() != 0 && since.elapsed() < CLOSING {
        live.app.engines.sweep(Duration::ZERO);
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(proxy.open(), 0, "{kind} : connections the sweep left open");
    let made = proxy.made();
    assert_eq!(ids(&live.rows().await.unwrap_or_else(|errors| panic!("{kind} : {errors:?}"))), all_ids(), "{kind}");
    assert!(proxy.made() > made, "{kind} : the call after the sweep connected again");
    // What is in use is not swept : a connection which a call holds is the call's.
    if let Some(sleep) = live.kind.sleep {
        let (app, path, database) = (Arc::clone(&live.app), live.api_path.clone(), live.kind.database.clone());
        let slow = tokio::spawn(async move {
            let asked = doc! { "instance": "db", "database": database, "query": sleep(2) };
            let sys = Sys::new(app, "CUSTOM_APIS", &path, &doc! { "headers": {}, "params": {} });
            value_of(sys.call("system.executeQuery", vec![Bson::Document(asked)], Arc::new(Runner)).await)
        });
        tokio::time::sleep(Duration::from_millis(500)).await;
        live.app.engines.sweep(Duration::ZERO);
        let answered = slow.await.expect("the slow statement");
        assert!(answered.is_ok(), "{kind} : a statement which ran while the pools were swept : {answered:?}");
        assert!(live.rows().await.is_ok(), "{kind}");
    }
    live.end().await;
}

/// Two servers of one installation : a secret saved on one is read on both, and both leave the old address.
async fn check_two_servers(test: &str, name: &str) {
    let Some(kind) = Kind::of(name, test) else { return };
    let (old, new, third) =
        (Proxy::to(&kind.server).await, Proxy::to(&kind.server).await, Proxy::to(&kind.server).await);
    let Some(live) = Live::start_with(test, kind, old.port, Some(third.port), true).await else { return };
    let kind = live.kind.name;
    let (other, _other_root) = live.other_server().await;
    until_it_hears(&live.app).await;
    until_it_hears(&other).await;
    // Every save of a secret of the installation retires the pools of every server : the saves of the other tests
    // which run at once wait until both servers connected through the old address.
    let others_wait = crate::testing::INTERNAL_KEYS.write().await;
    let old_url = (live.kind.connection)(&live.kind, old.port);
    let new_url = (live.kind.connection)(&live.kind, new.port);
    let started = Instant::now();
    loop {
        for app in [&live.app, &other] {
            assert_eq!(ids(&live.rows_on(app).await.unwrap_or_else(|errors| panic!("{kind} : {errors:?}"))), all_ids());
            assert_eq!(live.secret_on(app, "db.url").await, Ok(Bson::String(old_url.clone())), "{kind}");
        }
        // (The save of another test can be heard only now, though it is done.)
        if old.open() >= 2 {
            break;
        }
        assert!(started.elapsed() < Duration::from_secs(5), "{kind} : both servers connected through the old address");
    }
    drop(others_wait);

    live.save_secret(new.port).await;
    // The other server reads the new secret at once : it heard the save.
    let started = Instant::now();
    loop {
        if live.secret_on(&other, "db.url").await == Ok(Bson::String(new_url.clone())) {
            break;
        }
        assert!(started.elapsed() < Duration::from_secs(5), "{kind} : the other server reads the new secret");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(live.secret_on(&live.app, "db.url").await, Ok(Bson::String(new_url.clone())), "{kind}");
    for app in [&live.app, &other] {
        assert_eq!(ids(&live.rows_on(app).await.unwrap_or_else(|errors| panic!("{kind} : {errors:?}"))), all_ids());
    }
    assert!(new.made() >= 2, "{kind} : both servers connected through the new address");
    let left = old.until_open(|open| open == 0, CLOSING).await;
    assert_eq!(left, 0, "{kind} : connections of the servers left open to the old address");

    // The instance is saved anew on the other server : this one reads it again too, and both leave the address of the
    // path before.
    live.change_instance_on(&other, "db.url2").await;
    let started = Instant::now();
    loop {
        let made = third.made();
        assert_eq!(
            ids(&live.rows_on(&live.app).await.unwrap_or_else(|errors| panic!("{kind} : {errors:?}"))),
            all_ids()
        );
        if third.made() > made {
            break;
        }
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "{kind} : this server follows the instance saved on the other"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(ids(&live.rows_on(&other).await.unwrap_or_else(|errors| panic!("{kind} : {errors:?}"))), all_ids());
    let left = new.until_open(|open| open == 0, CLOSING).await;
    assert_eq!(left, 0, "{kind} : connections of the servers left open to the address before the instance was saved");
    other.retire_pools();
    live.end().await;
}

/// One test of a check for each kind : `short` names what it makes (its database of API Maker, its tables), which
/// a server keeps short (64 letters for a database of MongoDB).
macro_rules! for_every_kind {
    ($check:ident : $($test:ident => $kind:literal as $short:literal),* $(,)?) => {
        $(
            #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
            async fn $test() {
                $check($short, $kind).await;
            }
        )*
    };
}

for_every_kind!(check_a_changed_connection_string :
    on_mongodb_a_new_connection_string_leaves_the_old_address => "MONGO_DB" as "plcs_mongo",
    on_mysql_a_new_connection_string_leaves_the_old_address => "MYSQL_DB" as "plcs_mysql",
    on_mariadb_a_new_connection_string_leaves_the_old_address => "MARIA_DB" as "plcs_maria",
    on_postgresql_a_new_connection_string_leaves_the_old_address => "POSTGRE_SQL_DB" as "plcs_pg",
);

for_every_kind!(check_the_size_of_a_pool :
    on_mongodb_a_pool_keeps_its_size_and_its_connections => "MONGO_DB" as "plsz_mongo",
    on_mysql_a_pool_keeps_its_size_and_its_connections => "MYSQL_DB" as "plsz_mysql",
    on_mariadb_a_pool_keeps_its_size_and_its_connections => "MARIA_DB" as "plsz_maria",
    on_postgresql_a_pool_keeps_its_size_and_its_connections => "POSTGRE_SQL_DB" as "plsz_pg",
);

for_every_kind!(check_the_sweep :
    on_mongodb_the_sweep_closes_what_nothing_used => "MONGO_DB" as "plsw_mongo",
    on_mysql_the_sweep_closes_what_nothing_used => "MYSQL_DB" as "plsw_mysql",
    on_mariadb_the_sweep_closes_what_nothing_used => "MARIA_DB" as "plsw_maria",
    on_postgresql_the_sweep_closes_what_nothing_used => "POSTGRE_SQL_DB" as "plsw_pg",
);

for_every_kind!(check_two_servers :
    on_mongodb_two_servers_follow_a_saved_secret => "MONGO_DB" as "pltwo_mongo",
    on_mysql_two_servers_follow_a_saved_secret => "MYSQL_DB" as "pltwo_mysql",
    on_mariadb_two_servers_follow_a_saved_secret => "MARIA_DB" as "pltwo_maria",
    on_postgresql_two_servers_follow_a_saved_secret => "POSTGRE_SQL_DB" as "pltwo_pg",
);

/// Many first calls at once (after a start, after a secret was saved) : the connections they make stay within what one
/// client holds (its pool, and the two which watch the server), and a client which was retired closes all of them.
/// That one client is made for all of them is counted in [`super::pool_tests`].
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_mongodb_many_first_calls_at_once_make_one_client() {
    let Some(kind) = Kind::of("MONGO_DB", "plburst") else { return };
    let proxy = Proxy::to(&kind.server).await;
    let Some(live) = Live::start("plburst", kind, proxy.port, false).await else { return };
    let live = Arc::new(live);
    for round in 0..2 {
        let calls: Vec<_> = (0..40)
            .map(|_| {
                let live = Arc::clone(&live);
                tokio::spawn(async move { live.rows().await.map(|rows| ids(&rows)) })
            })
            .collect();
        for call in calls {
            assert_eq!(call.await.expect("a call").ok(), Some(all_ids()), "round {round}");
        }
        // One client : the connections of its pool, at most one for each call, and the two which watch the server.
        assert!(proxy.made() <= 40 + 2, "round {round} : {} connections for 40 first calls at once", proxy.made());
        // The second round is the first after a secret was saved : its client is made anew, once.
        let made = proxy.made();
        live.save_secret(proxy.port).await;
        let left = proxy.until_open(|open| open == 0, CLOSING).await;
        assert_eq!(left, 0, "round {round} : the retired client closed its connections");
        proxy.counts.made.fetch_sub(made, Ordering::SeqCst);
    }
    let Ok(live) = Arc::try_unwrap(live) else { panic!("the calls are over") };
    live.end().await;
}

// ───────────────────────────────────────── how fast ─────────────────────────────────────────

/// Microseconds per call of `calls` calls made one after the other, after a first round which warms what is kept.
async fn timed<F: std::future::Future<Output = ()>>(calls: u32, call: impl Fn() -> F) -> f64 {
    for _ in 0..(calls / 10).max(1) {
        call().await;
    }
    let started = Instant::now();
    for _ in 0..calls {
        call().await;
    }
    started.elapsed().as_secs_f64() * 1e6 / f64::from(calls)
}

/// How long code waits for a value of its secret, and for the rows of a small table, with `AM_TEST_BENCH=1` : what the
/// test prints is what was measured.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_secret_is_read_by_code_in_microseconds() {
    if std::env::var("AM_TEST_BENCH").is_err() {
        return;
    }
    let Some(kind) = Kind::of("MONGO_DB", "plbench") else { return };
    let proxy_free = kind.server.clone();
    // The rows straight from the server : no proxy between.
    let port = proxy_free.rsplit_once(':').and_then(|(_, port)| port.parse().ok()).unwrap_or(27017);
    let Some(live) = Live::start("plbench", kind, port, false).await else { return };
    let sys = live.sys_of(&live.app);
    let runner: Arc<dyn There> = Arc::new(Runner);
    let calls = 20_000;
    let secret = timed(calls, || async {
        let called = sys.call("system.getSecret", vec![Bson::String("db.url".to_owned())], Arc::clone(&runner)).await;
        assert!(called.outcome.is_ok(), "{:?}", called.outcome);
    })
    .await;
    let secrets = timed(calls, || async {
        let paths = Bson::Array(vec![Bson::String("db.url".to_owned()), Bson::String("db".to_owned())]);
        let called = sys.call("system.getSecret", vec![paths], Arc::clone(&runner)).await;
        assert!(called.outcome.is_ok(), "{:?}", called.outcome);
    })
    .await;
    let rows = timed(calls / 4, || async {
        let asked = doc! {
            "instance": "db", "database": &live.kind.database, "collection": &live.kind.table, "queryParams": { "limit": 5 },
        };
        let called = sys.call("db.gen.getAllGen", vec![Bson::Document(asked)], Arc::clone(&runner)).await;
        assert!(called.outcome.is_ok(), "{:?}", called.outcome);
    })
    .await;
    // A bulk write : what the call was given travels to the API without being copied on the way.
    let save: Vec<Bson> = (0..2000)
        .map(|n| Bson::Document(doc! { "n": n, "title": format!("bulk {n}"), "tags": ["a", "b"], "at": { "x": n } }))
        .collect();
    let bulk = timed(20, || async {
        let asked = doc! {
            "instance": "db", "database": &live.kind.database, "collection": "bulk", "saveData": save.clone(),
        };
        let called = sys.call("db.gen.saveSingleOrMultipleGen", vec![Bson::Document(asked)], Arc::clone(&runner)).await;
        assert!(called.outcome.is_ok(), "{:?}", called.outcome);
    })
    .await;
    eprintln!(
        "BENCH getSecret(path) {secret:.2} µs ; getSecret([paths]) {secrets:.2} µs ; getAllGen MongoDB 5 rows {rows:.2} µs ; saveSingleOrMultipleGen 2000 rows {bulk:.0} µs"
    );
    live.end().await;
}
