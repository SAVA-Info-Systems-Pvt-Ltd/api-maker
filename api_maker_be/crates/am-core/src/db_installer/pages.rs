//! The page Database Installer : `POST /api/sites/database-installer/:apiPath/<name>`, for the root user (its `apiPath`
//! is `root`) and for admins. A developer is refused : the databases of an account belong to its admin.
//!
//! - `catalog` : the engines and their versions, the servers of the installation and how each one is laid out.
//! - `suggest` : everything an install needs, worked out for an engine on a server (a free name, a free port…).
//! - `install` : an install started on its server (with its instance and the default data when asked) ; `job` : where it
//!   stands.
//! - `list` : the databases of every server, the installs, the instances made of them.
//! - `action` (start, stop, restart), `logs`, `details` (its password and every way to connect), `attach` (its instance
//!   made), `remove` (its container, its data if asked, its instance if asked).
//!
//! The root user sees and acts on every database ; an admin on the databases of its own account.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use bson::oid::ObjectId;
use bson::{Bson, Document, doc};
use serde_json::{Value, json};

use super::host::LinkedInstance;
use super::local::{json_of, operation, request_of};
use super::{ENGINES, Installed, ROOT_ACCOUNT, Spec, engine};
use crate::app::{App, collection};
use crate::error::Thrown;
use crate::local_run::{Block, LAUNCHPAD_BLOCK};
use crate::request::ApiRequest;
use crate::sites::generic::Operation;
use crate::sites::models::Model;

/// What a developer is answered.
pub const NOT_FOR_DEVELOPERS: &str =
    "The Database Installer belongs to the root user and to admins : ask the admin of your account.";
/// How long the servers may take to say how they are laid out, and what they hold.
const HOST_WAIT: Duration = Duration::from_secs(3);
const LIST_WAIT: Duration = Duration::from_secs(5);
/// The installs a list shows : the ones of the last day.
const JOBS_SHOWN_FOR_MS: i64 = 24 * 60 * 60 * 1000;
/// How often, and how long, a new instance tries its database before it is saved.
const ATTACH_TRIES: u32 = 10;
const ATTACH_EVERY: Duration = Duration::from_secs(3);

/// The block of the default secret the instances of the installer read their connection strings from (outside a
/// folder of Launchpad's Local mode, where they go into the block of Launchpad, which takes the databases over).
pub(crate) const INSTALLER_BLOCK: Block = Block {
    start: "// <api-maker-database-installer>",
    end: "// </api-maker-database-installer>",
    variable: "__amInstalledDatabases",
    root: "installedDatabases",
    who: "Database Installer",
    comment: "// Databases installed from the Database Installer page. API Maker manages this block, changes made in it are overwritten.",
};

/// The block an instance of a database reads its connection string from.
fn block_of(db: &Installed) -> Block {
    if db.layout == "local-run" { LAUNCHPAD_BLOCK } else { INSTALLER_BLOCK }
}

/// A route of the page.
#[allow(missing_docs, reason = "the names of the fields say what they are")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    Catalog,
    Suggest,
    Install,
    Job,
    List,
    Action,
    Logs,
    Details,
    Attach,
    Remove,
}

/// Every route with its name.
const ROUTES: [(&str, Route); 10] = [
    ("catalog", Route::Catalog),
    ("suggest", Route::Suggest),
    ("install", Route::Install),
    ("job", Route::Job),
    ("list", Route::List),
    ("action", Route::Action),
    ("logs", Route::Logs),
    ("details", Route::Details),
    ("attach", Route::Attach),
    ("remove", Route::Remove),
];

impl Route {
    /// The route of a request : `POST /api/sites/database-installer/:apiPath/<name>`, with its `apiPath`.
    #[must_use]
    pub fn of_path(method: &str, path: &str) -> Option<(Self, String)> {
        if method != "POST" {
            return None;
        }
        let rest = path.strip_prefix("/api/sites/database-installer/")?;
        let (api_path, name) = rest.split_once('/')?;
        if api_path.is_empty() || api_path.contains('/') {
            return None;
        }
        let route = ROUTES.iter().find(|(known, _)| *known == name)?.1;
        Some((route, api_path.to_owned()))
    }

    /// The name the requests of the route are counted under.
    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            Self::Catalog => "POST /api/sites/database-installer/:apiPath/catalog",
            Self::Suggest => "POST /api/sites/database-installer/:apiPath/suggest",
            Self::Install => "POST /api/sites/database-installer/:apiPath/install",
            Self::Job => "POST /api/sites/database-installer/:apiPath/job",
            Self::List => "POST /api/sites/database-installer/:apiPath/list",
            Self::Action => "POST /api/sites/database-installer/:apiPath/action",
            Self::Logs => "POST /api/sites/database-installer/:apiPath/logs",
            Self::Details => "POST /api/sites/database-installer/:apiPath/details",
            Self::Attach => "POST /api/sites/database-installer/:apiPath/attach",
            Self::Remove => "POST /api/sites/database-installer/:apiPath/remove",
        }
    }
}

fn bad(message: impl Into<String>) -> Thrown {
    Thrown::bad_request(message)
}

fn said(thrown: &Thrown) -> String {
    crate::system::indexes::said(thrown)
}

/// Answers a route of the page.
///
/// # Errors
///
/// A developer, a request which is not one, a server which does not answer, and what a server refused, in words.
#[am_boxed::boxed]
pub async fn handle(
    app: &Arc<App>,
    request: &ApiRequest,
    route: Route,
    person: Option<&Document>,
) -> Result<Bson, Thrown> {
    let owner = crate::sites::owner::owner_with(app, person, NOT_FOR_DEVELOPERS).await?;
    let scope = owner.account();
    let scope = scope.as_deref();
    let body: Value = request.body.as_document().map_or(Value::Null, json_of);
    let text = |name: &str| body[name].as_str().map(str::trim).unwrap_or_default().to_owned();
    let answer = match route {
        Route::Catalog => catalog(app, owner.root).await,
        Route::Suggest => suggest(app, &owner, &text("engine"), &text("server")).await?,
        Route::Install => install(app, &owner, &body).await?,
        Route::Job => {
            let job = super::jobs::load(app, &text("id")).await.filter(|job| job.is_of(scope));
            json!({ "job": job.ok_or_else(|| Thrown::not_found("This install is not known any more."))? })
        }
        Route::List => list(app, scope).await,
        Route::Action => {
            let asked = request_of(
                operation::ACTION,
                scope,
                json!({ "container": text("container"), "action": text("action") }),
            );
            on_server(app, &text("server"), asked).await?
        }
        Route::Logs => {
            let lines = body["lines"].as_u64().unwrap_or(400);
            let asked = request_of(operation::LOGS, scope, json!({ "container": text("container"), "lines": lines }));
            on_server(app, &text("server"), asked).await?
        }
        Route::Details => details(app, request.secure, scope, &text("server"), &text("container")).await?,
        Route::Attach => {
            let (db, password) = secret_of(app, scope, &text("server"), &text("container")).await?;
            let linked = attach_instance(app, &db, &password, None).await.map_err(bad)?;
            json!({ "instance": linked })
        }
        Route::Remove => {
            let (server, container) = (text("server"), text("container"));
            let (db, _) = secret_of(app, scope, &server, &container).await?;
            let mut instance = false;
            if body["removeInstance"].as_bool().unwrap_or(false) {
                instance = detach_instance(app, &db).await.map_err(bad)?;
            }
            let asked = request_of(
                operation::REMOVE,
                scope,
                json!({ "container": container, "deleteData": body["deleteData"].as_bool().unwrap_or(false) }),
            );
            let mut answer = on_server(app, &server, asked).await?;
            answer["instanceRemoved"] = Value::Bool(instance);
            answer
        }
    };
    Ok(crate::sites::owner::answer(answer))
}

/// Asks the server named (this one when none is) : its answer, its `error` as a refusal.
async fn on_server(app: &Arc<App>, server: &str, asked: Document) -> Result<Value, Thrown> {
    let server = if server.is_empty() { app.server.id.clone() } else { server.to_owned() };
    let answer = json_of(&crate::server_ops::on_server(app, &server, asked).await?);
    if let Some(error) = answer["error"].as_str().filter(|error| !error.is_empty()) {
        return Err(bad(error));
    }
    Ok(answer)
}

/// A database of the installer, and its password, as its server says them.
async fn secret_of(
    app: &Arc<App>,
    scope: Option<&str>,
    server: &str,
    container: &str,
) -> Result<(Installed, String), Thrown> {
    let answer =
        on_server(app, server, request_of(operation::SECRET, scope, json!({ "container": container }))).await?;
    let db: Installed = serde_json::from_value(answer["database"].clone())
        .map_err(|_| bad("The server did not describe the database."))?;
    Ok((db, answer["password"].as_str().unwrap_or_default().to_owned()))
}

/// What every server answered to an operation, by server : `None` for a server which did not answer in time.
async fn of_every_server(
    app: &Arc<App>,
    asked: &Document,
    wait: Duration,
) -> Vec<(crate::servers::Server, Option<Value>)> {
    let answers = crate::server_ops::on_each_server(app, asked, None, wait).await;
    let live = crate::servers::live(app).await;
    answers
        .into_iter()
        .map(|answered| {
            let server = live.iter().find(|server| server.id == answered.server).cloned().unwrap_or_else(|| {
                crate::servers::Server {
                    id: answered.server.clone(),
                    name: answered.server.clone(),
                    ..Default::default()
                }
            });
            (server, answered.answer.as_ref().map(json_of))
        })
        .collect()
}

/// The host of the address of a server (`http://10.0.0.5:48246` : `10.0.0.5`).
fn host_of_address(address: &str) -> String {
    let rest = address.split("://").nth(1).unwrap_or(address);
    let authority = rest.split('/').next().unwrap_or_default();
    if let Some(inside) = authority.strip_prefix('[') {
        return inside.split(']').next().unwrap_or_default().to_owned();
    }
    authority.rsplit_once(':').map_or(authority, |(host, _)| host).to_owned()
}

// ───────────────────────────── the routes ─────────────────────────────

async fn catalog(app: &Arc<App>, root: bool) -> Value {
    let asked = request_of(operation::HOST, None, json!({}));
    let servers: Vec<Value> = of_every_server(app, &asked, HOST_WAIT)
        .await
        .into_iter()
        .map(|(server, answer)| {
            let answer = answer.unwrap_or(Value::Null);
            let name = if server.name.is_empty() { &server.id } else { &server.name };
            json!({
                "id": server.id,
                "name": name,
                "address": host_of_address(&server.address),
                "here": server.id == app.server.id,
                "answered": !answer.is_null(),
                "layout": answer["layout"],
                "docker": answer["docker"].as_bool().unwrap_or(false),
                "error": if answer.is_null() { Value::String("The server did not answer.".to_owned()) } else { answer["error"].clone() },
                "platform": answer["platform"],
            })
        })
        .collect();
    json!({
        "engines": ENGINES,
        "servers": servers,
        "root": root,
        "canAttach": !root,
        "defaultDatabase": super::DEFAULT_DATABASE,
    })
}

/// The names the databases of every server and the instances of the account have : a new database takes none.
async fn names_taken(app: &Arc<App>, owner: &crate::sites::owner::Owner) -> Vec<String> {
    let asked = request_of(operation::LIST, None, json!({}));
    let mut taken: Vec<String> = Vec::new();
    for (_, answer) in of_every_server(app, &asked, LIST_WAIT).await {
        let Some(answer) = answer else { continue };
        for key in ["databases", "launchpad"] {
            if let Some(databases) = answer[key].as_array() {
                taken.extend(databases.iter().filter_map(|db| db["name"].as_str()).map(str::to_owned));
            }
        }
    }
    for job in super::jobs::listed(app, None).await.into_iter().filter(|job| job.state == "running") {
        taken.push(job.name);
    }
    if let Ok(id) = ObjectId::parse_str(&owner.id) {
        let instances = app.meta.database().collection::<Document>(collection::INSTANCES);
        if let Ok(mut found) = instances.find(doc! { "user": id }).projection(doc! { "name": 1 }).await {
            use futures_util::StreamExt as _;
            while let Some(Ok(instance)) = found.next().await {
                if let Ok(name) = instance.get_str("name") {
                    taken.push(name.to_owned());
                }
            }
        }
    }
    taken
}

/// Whether the installation has more than one server : the databases are reached from the others then.
async fn many_servers(app: &App) -> bool {
    crate::servers::live_ids(app).await.len() > 1
}

async fn suggest(
    app: &Arc<App>,
    owner: &crate::sites::owner::Owner,
    engine_id: &str,
    server: &str,
) -> Result<Value, Thrown> {
    let engine = engine(engine_id).ok_or_else(|| bad("Choose MongoDB, PostgreSQL, MySQL or MariaDB."))?;
    let taken = names_taken(app, owner).await;
    let name = super::free_name(engine.suggested_name, &taken);
    let asked = request_of(operation::PORT, None, json!({ "start": engine.default_port }));
    let port = on_server(app, server, asked).await?["port"].as_u64().unwrap_or(u64::from(engine.default_port));
    let reach = if many_servers(app).await { "network" } else { "local" };
    Ok(json!({
        "engine": engine.id,
        "version": engine.recommended().key,
        "name": name,
        "port": port,
        "username": engine.default_user,
        "password": super::new_password(),
        "database": super::DEFAULT_DATABASE,
        "reach": reach,
        "attach": !owner.root,
        // MongoDB runs alone unless the person asks for a replica set.
        "replicaSet": false,
    }))
}

/// A user name an install may be given (PostgreSQL and MongoDB) : a letter or `_`, then letters, digits and `_`.
fn is_user_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    (1..=32).contains(&bytes.len())
        && (bytes[0].is_ascii_alphabetic() || bytes[0] == b'_')
        && bytes.iter().all(|byte| byte.is_ascii_alphanumeric() || *byte == b'_')
}

/// A password an install may be given : letters, digits and `_`, 8 to 64.
fn is_password(text: &str) -> bool {
    (8..=64).contains(&text.len()) && text.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

async fn install(app: &Arc<App>, owner: &crate::sites::owner::Owner, body: &Value) -> Result<Value, Thrown> {
    let text = |name: &str| body[name].as_str().map(str::trim).unwrap_or_default().to_owned();
    let engine = engine(&text("engine")).ok_or_else(|| bad("Choose MongoDB, PostgreSQL, MySQL or MariaDB."))?;
    let version = engine
        .version(&text("version"))
        .ok_or_else(|| bad(format!("{} has no version '{}'.", engine.name, text("version"))))?;
    let name = text("name");
    super::check_name(&name).map_err(bad)?;
    let database = Some(text("database"))
        .filter(|database| !database.is_empty())
        .unwrap_or_else(|| super::DEFAULT_DATABASE.to_owned());
    super::check_database(&database).map_err(bad)?;
    let attach = body["attach"].as_bool().unwrap_or(false);
    // The default data goes into the database of the instance : asked unless the install says no.
    let default_data = attach && body["defaultData"].as_bool().unwrap_or(true);
    if attach && owner.root {
        return Err(bad("The root user has no instances : an admin installs the databases of its instances."));
    }
    let server = Some(text("server")).filter(|server| !server.is_empty()).unwrap_or_else(|| app.server.id.clone());
    let live = crate::servers::live(app).await;
    let target = live
        .iter()
        .find(|live| live.id == server)
        .ok_or_else(|| bad("This server is not live any more. Refresh the page."))?;
    let port = match body["port"].as_u64() {
        Some(port) => u16::try_from(port)
            .ok()
            .filter(|port| *port >= 1024)
            .ok_or_else(|| bad("The port must be a number from 1024 to 65535."))?,
        None => {
            let asked = request_of(operation::PORT, None, json!({ "start": engine.default_port }));
            u16::try_from(on_server(app, &server, asked).await?["port"].as_u64().unwrap_or(0))
                .unwrap_or(engine.default_port)
        }
    };
    let taken = names_taken(app, owner).await;
    if taken.iter().any(|other| other.eq_ignore_ascii_case(&name)) {
        return Err(bad(format!(
            "A database or an instance named '{name}' is there already. Please choose another name : '{}' is free.",
            super::free_name(&name, &taken)
        )));
    }
    let username = match text("username") {
        given if !given.is_empty() && matches!(engine.id, "postgresql" | "mongodb") && is_user_name(&given) => given,
        _ => engine.default_user.to_owned(),
    };
    let password = Some(text("password")).filter(|given| is_password(given)).unwrap_or_else(super::new_password);
    let reach = match text("reach").as_str() {
        "network" => "network",
        "local" => "local",
        _ if live.len() > 1 => "network",
        _ => "local",
    };
    // API Maker reaches a database of its own server at 127.0.0.1 ; the other servers at the address of its server.
    let host = if live.len() > 1 { host_of_address(&target.address) } else { "127.0.0.1".to_owned() };
    let host = if host.is_empty() || host == "localhost" { "127.0.0.1".to_owned() } else { host };
    let spec = Spec {
        id: super::new_id(),
        name,
        engine: engine.id.to_owned(),
        version: version.key.to_owned(),
        port,
        username,
        password,
        database,
        reach: reach.to_owned(),
        host,
        account: if owner.root { ROOT_ACCOUNT.to_owned() } else { owner.id.clone() },
        by: owner.email.clone(),
        first_collection: app.settings.am.db.mongo.default_first_collection_name.clone(),
        default_data,
        replica_set: engine.id == "mongodb" && body["replicaSet"].as_bool().unwrap_or(false),
    };
    let asked = request_of(operation::INSTALL, None, json!({ "spec": spec, "attach": attach }));
    on_server(app, &server, asked).await
}

async fn list(app: &Arc<App>, scope: Option<&str>) -> Value {
    let asked = request_of(operation::LIST, scope, json!({}));
    let mut databases: Vec<Installed> = Vec::new();
    let mut launchpad: Vec<Value> = Vec::new();
    let mut servers: Vec<Value> = Vec::new();
    for (server, answer) in of_every_server(app, &asked, LIST_WAIT).await {
        let error = match &answer {
            None => "The server did not answer.".to_owned(),
            Some(answer) => answer["error"].as_str().unwrap_or_default().to_owned(),
        };
        servers.push(json!({ "id": server.id, "name": server.name, "answered": answer.is_some(), "error": error }));
        let Some(answer) = answer else { continue };
        if let Ok(found) = serde_json::from_value::<Vec<Installed>>(answer["databases"].clone()) {
            databases.extend(found.into_iter().filter(|db| db.is_of(scope)));
        }
        if scope.is_none()
            && let Some(found) = answer["launchpad"].as_array()
        {
            launchpad.extend(found.iter().cloned());
        }
    }
    let links = instances_of(app, &databases).await;
    let databases: Vec<Value> = databases
        .iter()
        .map(|db| {
            let mut value = serde_json::to_value(db).unwrap_or(Value::Null);
            value["instance"] = links.get(&db.container).map_or(Value::Null, |name| Value::String(name.clone()));
            value
        })
        .collect();
    let since = crate::instance::now_millis() - JOBS_SHOWN_FOR_MS;
    let jobs: Vec<super::jobs::Job> = super::jobs::listed(app, scope)
        .await
        .into_iter()
        .filter(|job| job.state == "running" || job.started_at >= since)
        .collect();
    json!({ "databases": databases, "launchpad": launchpad, "jobs": jobs, "servers": servers })
}

/// The instances made of databases, by the containers of the databases : an instance of the account of a database, of
/// its name, which reads the key of the block of the secret the installer wrote for it.
async fn instances_of(app: &App, databases: &[Installed]) -> HashMap<String, String> {
    let mut links = HashMap::new();
    let mut by_account: HashMap<&str, Vec<&Installed>> = HashMap::new();
    for db in databases {
        by_account.entry(db.account.as_str()).or_default().push(db);
    }
    for (account, dbs) in by_account {
        let Ok(id) = ObjectId::parse_str(account) else { continue };
        let names: Vec<&str> = dbs.iter().map(|db| db.name.as_str()).collect();
        let Ok(found) = app.find(collection::INSTANCES, doc! { "user": id, "name": { "$in": names } }).await else {
            continue;
        };
        for instance in found.iter() {
            let (Ok(name), Ok(path)) = (instance.get_str("name"), instance.get_str("connectionString")) else {
                continue;
            };
            if let Some(db) =
                dbs.iter().find(|db| db.name == name && block_of(db).path(&db.name, "connectionString") == path)
            {
                links.insert(db.container.clone(), name.to_owned());
            }
        }
    }
    links
}

async fn details(
    app: &Arc<App>,
    secure: bool,
    scope: Option<&str>,
    server: &str,
    container: &str,
) -> Result<Value, Thrown> {
    let (db, password) = secret_of(app, scope, server, container).await?;
    let mut connections = Vec::new();
    for connection in super::connections(&db, &password) {
        let mut value = serde_json::to_value(&connection).unwrap_or(Value::Null);
        if connection.secret {
            value["value"] = Value::String(crate::sites::for_the_panel(app, secure, &connection.value)?);
        }
        connections.push(value);
    }
    let links = instances_of(app, std::slice::from_ref(&db)).await;
    let mut database = serde_json::to_value(&db).unwrap_or(Value::Null);
    database["instance"] = links.get(&db.container).map_or(Value::Null, |name| Value::String(name.clone()));
    Ok(json!({
        "database": database,
        "password": crate::sites::for_the_panel(app, secure, &password)?,
        "connections": connections,
        "secretPath": block_of(&db).path(&db.name, "connectionString"),
    }))
}

// ───────────────────────────── instances ─────────────────────────────

/// The admin a database belongs to.
async fn admin_of(app: &App, db: &Installed) -> Result<(ObjectId, Document), String> {
    if db.account.is_empty() || db.account == ROOT_ACCOUNT {
        return Err("The root user has no instances : an admin installs the databases of its instances.".to_owned());
    }
    let id = ObjectId::parse_str(&db.account).map_err(|_| "The account of this database is not known.".to_owned())?;
    let users = app.meta.database().collection::<Document>(collection::USERS);
    let admin = users
        .find_one(doc! { "_id": id, "userType": "ADMIN" })
        .await
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "The account of this database is not an admin any more.".to_owned())?;
    Ok((id, admin))
}

/// Makes the instance of a database, in one go : the database is tried as "Test instance" tries it (a few times : it
/// may have started a moment ago), its connection string goes into the block of the default secret, then the instance
/// is saved, named like the database. A database which has its instance already gives it again : never two.
/// `demo_password` : the password of the demo customers of the default data, kept next to the connection string
/// (`demoCustomerPassword`), where the code reads it with `g.sys.system.getSecret`.
///
/// # Errors
///
/// The root user's database, an instance of that name which reads another key, a database which does not answer, a
/// secret or an instance which could not be saved : in words.
pub(crate) async fn attach_instance(
    app: &Arc<App>,
    db: &Installed,
    password: &str,
    demo_password: Option<&str>,
) -> Result<LinkedInstance, String> {
    let engine = engine(&db.engine).ok_or("This database is not one the installer knows.")?;
    let (admin_id, admin) = admin_of(app, db).await?;
    let block = block_of(db);
    let path = block.path(&db.name, "connectionString");
    let host = if db.host.is_empty() { "127.0.0.1" } else { db.host.as_str() };
    let linked = LinkedInstance {
        name: db.name.clone(),
        api_path: admin.get_str("apiPath").unwrap_or_default().to_owned(),
        secret_path: path.clone(),
    };
    let user_id = admin_id.to_hex();
    let instance = doc! {
        "name": db.name.as_str(),
        "type": engine.instance_type,
        "connectionString": path.as_str(),
        "connectionStringSandbox": "",
        "username": "",
        "password": "",
        "privilege": "",
        // The pool of MongoDB is no matter of this number.
        "maxPoolConnections": if engine.id == "mongodb" { 10_000_i64 } else { 20_i64 },
        "user": user_id.as_str(),
        "active": true,
    };
    let mut values = doc! { "connectionString": super::connection_string(&db.engine, &db.username, password, host, db.port, db.replica_set) };
    if let Some(demo_password) = demo_password {
        values.insert(DEMO_PASSWORD, demo_password);
    }
    let _turn = crate::local_run::queue_turn().await;
    let instances = app.meta.database().collection::<Document>(collection::INSTANCES);
    let existing = instances
        .find_one(doc! { "name": db.name.as_str(), "user": admin_id })
        .await
        .map_err(|error| error.to_string())?;
    if let Some(existing) = existing {
        if existing.get_str("connectionString").ok() == Some(path.as_str()) {
            return Ok(linked);
        }
        return Err(format!(
            "The account has an instance named '{}' already, which reads another connection string. Remove it, or install the database under another name.",
            db.name
        ));
    }
    let mut failed = String::new();
    for attempt in 0..ATTACH_TRIES {
        match crate::local_run::try_instance(app, &instance, &values, &user_id).await {
            Ok(()) => {
                failed.clear();
                break;
            }
            Err(error) => failed = error,
        }
        if attempt + 1 < ATTACH_TRIES {
            tokio::time::sleep(ATTACH_EVERY).await;
        }
    }
    if !failed.is_empty() {
        return Err(format!("API Maker could not connect to the database : {failed}"));
    }
    let name = db.name.clone();
    crate::local_run::update_block(
        app,
        &block,
        &admin,
        move |databases| {
            databases.insert(name.as_str(), values.clone());
        },
        true,
    )
    .await
    .map_err(|failed| failed.message())?;
    let answer =
        crate::local_run::panel_call(app, Model::Instances, Operation::Create, None, Bson::Document(instance)).await;
    crate::local_run::succeeded(&answer, &format!("Unable to create the instance '{}'.", db.name)).map_err(
        |errors| {
            errors
                .iter()
                .filter_map(|error| error.get("message").map(am_value::js::value::to_text))
                .collect::<Vec<_>>()
                .join(" ")
        },
    )?;
    tracing::info!(instance = %db.name, "🛢️ [DB INSTALLER] Instance created for an installed database.");
    Ok(linked)
}

/// The key next to the connection string of a database which holds the password of the demo customers of its default
/// data.
pub(crate) const DEMO_PASSWORD: &str = "demoCustomerPassword";

/// Puts the default data into the first database of an installed database, once its instance is made : the sample shop
/// of the product tour (six small tables, their schemas and rows, the demo customers with `demo_password`), then the
/// sample data which uses it ([`crate::sites::hooks::users::database_sample_data`] : a login of the customers, custom
/// APIs, hooks, an event, a migration script). Says what it made, in a line.
///
/// # Errors
///
/// The shop could not be made : in words. A sample item which could not be saved is told in the line, the others are
/// made.
pub(crate) async fn insert_default_data(app: &Arc<App>, db: &Installed, demo_password: &str) -> Result<String, String> {
    let engine = engine(&db.engine).ok_or("This database is not one the installer knows.")?;
    let kind = am_ddl::Kind::of(engine.instance_type).ok_or("The tables of this database are not known.")?;
    let (admin_id, admin) = admin_of(app, db).await?;
    let body = doc! { "instance": db.name.as_str(), "database": db.database.as_str(), "existing": true };
    let shop = crate::product_tour::tour_data::add_with(app, &admin, &body, Some(demo_password))
        .await
        .map_err(|thrown| said(&thrown))?;
    let rows = shop.get_i64("rows").unwrap_or(0);
    let tables = shop.get_array("tables").map_or(0, Vec::len);
    let place = crate::sites::hooks::users::SamplePlace { instance: &db.name, database: &db.database, kind };
    let user = Bson::String(admin_id.to_hex());
    let failed = crate::sites::hooks::users::database_sample_data(app, &user, place).await;
    let path = block_of(db).path(&db.name, DEMO_PASSWORD);
    let mut line = format!(
        "{rows} rows in {tables} tables of {}, with their schemas, and the custom APIs, login and hooks which use them (/{}/login). The demo customers log in with the password at {path}.",
        db.database, db.name
    );
    if !failed.is_empty() {
        let labels: Vec<String> = failed.iter().map(|(label, thrown)| format!("{label} ({})", said(thrown))).collect();
        line.push_str(&format!(" Not made : {}.", labels.join(", ")));
    }
    tracing::info!(instance = %db.name, rows, "🛢️ [DB INSTALLER] Default data inserted.");
    Ok(line)
}

/// Removes the instance of a database and its key of the block of the secret : whether there was one.
///
/// # Errors
///
/// The instance or the secret could not be changed, in words.
pub(crate) async fn detach_instance(app: &Arc<App>, db: &Installed) -> Result<bool, String> {
    let Ok((admin_id, admin)) = admin_of(app, db).await else { return Ok(false) };
    let block = block_of(db);
    let path = block.path(&db.name, "connectionString");
    let _turn = crate::local_run::queue_turn().await;
    let instances = app.meta.database().collection::<Document>(collection::INSTANCES);
    let existing = instances
        .find_one(doc! { "name": db.name.as_str(), "user": admin_id, "connectionString": path.as_str() })
        .await
        .map_err(|error| error.to_string())?;
    let Some(existing) = existing else { return Ok(false) };
    let id = existing.get_object_id("_id").map(|id| id.to_hex()).unwrap_or_default();
    let answer =
        crate::local_run::panel_call(app, Model::Instances, Operation::Remove, Some(id), Bson::Undefined).await;
    crate::local_run::succeeded(&answer, &format!("Unable to remove the instance '{}'.", db.name)).map_err(
        |errors| {
            errors
                .iter()
                .filter_map(|error| error.get("message").map(am_value::js::value::to_text))
                .collect::<Vec<_>>()
                .join(" ")
        },
    )?;
    let name = db.name.clone();
    crate::local_run::update_block(
        app,
        &block,
        &admin,
        move |databases| {
            databases.remove(name.as_str());
        },
        false,
    )
    .await
    .map_err(|failed| failed.message())?;
    Ok(true)
}

/// The thrown of a refusal, in words (for the tests).
#[must_use]
pub fn message_of(thrown: &Thrown) -> String {
    said(thrown)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_routes_of_the_page_are_found_by_their_paths() {
        assert_eq!(
            Route::of_path("POST", "/api/sites/database-installer/admin/list"),
            Some((Route::List, "admin".to_owned()))
        );
        assert_eq!(
            Route::of_path("POST", "/api/sites/database-installer/root/install"),
            Some((Route::Install, "root".to_owned()))
        );
        assert_eq!(Route::of_path("GET", "/api/sites/database-installer/admin/list"), None);
        assert_eq!(Route::of_path("POST", "/api/sites/database-installer//list"), None);
        assert_eq!(Route::of_path("POST", "/api/sites/database-installer/admin/nothing"), None);
        for (name, route) in ROUTES {
            assert!(route.id().ends_with(&format!("/{name}")), "{name}");
        }
    }

    #[test]
    fn the_host_of_a_server_is_read_off_its_address() {
        assert_eq!(host_of_address("http://10.0.0.5:48246"), "10.0.0.5");
        assert_eq!(host_of_address("https://api.example.com"), "api.example.com");
        assert_eq!(host_of_address("http://[fd00::5]:48246/x"), "fd00::5");
        assert_eq!(host_of_address(""), "");
    }

    #[test]
    fn user_names_and_passwords_given_to_an_install() {
        assert!(is_user_name("app_user") && is_user_name("_x"));
        assert!(!is_user_name("1x") && !is_user_name("a-b") && !is_user_name(""));
        assert!(is_password("Abc_12345") && !is_password("short") && !is_password("with space1"));
    }

    #[test]
    fn the_instances_read_the_block_of_launchpad_in_a_folder_of_launchpad() {
        let local = Installed { name: "shop".into(), layout: "local-run".into(), ..Installed::default() };
        assert_eq!(block_of(&local).path(&local.name, "connectionString"), "localRun.shop.connectionString");
        let cloud = Installed { name: "shop".into(), layout: "cloud".into(), ..Installed::default() };
        assert_eq!(block_of(&cloud).path(&cloud.name, "connectionString"), "installedDatabases.shop.connectionString");
        let code = crate::local_run::write_block_in(
            &INSTALLER_BLOCK,
            "module.exports = {};\n",
            &doc! { "shop": { "connectionString": "postgresql://x" } },
        )
        .expect("written");
        assert!(
            code.contains("// <api-maker-database-installer>")
                && code.contains("secret.installedDatabases = Object.assign")
        );
        assert_eq!(
            crate::local_run::read_block_in(&INSTALLER_BLOCK, &code).expect("read"),
            doc! { "shop": { "connectionString": "postgresql://x" } }
        );
        assert_eq!(
            crate::local_run::read_block_in(&LAUNCHPAD_BLOCK, &code).expect("read"),
            Document::new(),
            "two blocks apart"
        );
    }
}
