//! What a server does for the installer on its own engine of Docker (`DB_INSTALLER_*`, asked by the server a request of
//! the panel reached : [`crate::server_ops`]) : what it holds, an install started in the background, an action on a
//! database, its logs, its password, its removal.
//!
//! Who asks is in the request (`account`, empty for the root user) : the server reads the account of a container off its
//! own labels at the moment of the action, never off what the panel sent, and refuses a container of another account.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use bson::{Bson, Document, doc};
use hyper::Method;
use serde_json::{Value, json};

use super::host::{self, Layout};
use super::jobs::{self, Job};
use super::{Installed, Spec, Storage, engine, label};
use crate::app::App;

/// The operations, by the names the requests carry.
pub mod operation {
    #![allow(missing_docs, reason = "the names say what they are")]
    pub const HOST: &str = "DB_INSTALLER_HOST";
    pub const LIST: &str = "DB_INSTALLER_LIST";
    pub const PORT: &str = "DB_INSTALLER_PORT";
    pub const INSTALL: &str = "DB_INSTALLER_INSTALL";
    pub const ACTION: &str = "DB_INSTALLER_ACTION";
    pub const LOGS: &str = "DB_INSTALLER_LOGS";
    pub const SECRET: &str = "DB_INSTALLER_SECRET";
    pub const REMOVE: &str = "DB_INSTALLER_REMOVE";
}

/// How long an action may take before its answer says it goes on : another server's answer is dropped after 10 s.
const ACTION_BUDGET: Duration = Duration::from_secs(8);
/// How often a database which starts is asked whether it answers.
const READY_EVERY: Duration = Duration::from_secs(2);
/// How often an install is written down while its image is downloaded.
const PROGRESS_EVERY: Duration = Duration::from_millis(800);
/// The most lines of logs read.
const MOST_LOG_LINES: u64 = 5_000;
/// The most bytes of logs answered : the answer crosses Redis.
const MOST_LOG_BYTES: usize = 1024 * 1024;

fn docker() -> am_sandbox::docker::Docker {
    am_sandbox::docker::Docker::local()
}

fn escaped(text: &str) -> String {
    am_sandbox::docker::escaped(text)
}

/// A question to the engine : its answer as JSON, or what went wrong in its words.
async fn ask(method: Method, path: &str, body: Option<&Value>) -> Result<Value, String> {
    let body = body.map(|body| ("application/json", body.to_string().into_bytes()));
    let (status, answer) = docker()
        .api(method, path, body)
        .await
        .map_err(|error| format!("Docker does not answer on this server : {error}"))?;
    if !(200..300).contains(&status) && status != 304 {
        return Err(am_sandbox::docker::message_of(&answer));
    }
    if answer.is_empty() {
        return Ok(Value::Null);
    }
    Ok(serde_json::from_slice(&answer).unwrap_or(Value::Null))
}

/// The text of a stream of Docker without a terminal : every piece has a header of 8 bytes (its stream, its length).
fn demultiplexed(bytes: &[u8]) -> String {
    let mut text = String::new();
    let mut rest = bytes;
    let framed = rest.len() >= 8 && matches!(rest[0], 0..=2) && rest[1..4] == [0, 0, 0];
    if !framed {
        return String::from_utf8_lossy(bytes).into_owned();
    }
    while rest.len() >= 8 {
        let length = u32::from_be_bytes([rest[4], rest[5], rest[6], rest[7]]) as usize;
        let end = (8 + length).min(rest.len());
        text.push_str(&String::from_utf8_lossy(&rest[8..end]));
        rest = &rest[end..];
    }
    text
}

/// Runs a command of `sh` in a container : its code of exit and what it printed.
async fn exec(container: &str, script: &str) -> Result<(i64, String), String> {
    let made = ask(
        Method::POST,
        &format!("/containers/{}/exec", escaped(container)),
        Some(&json!({ "AttachStdout": true, "AttachStderr": true, "Cmd": ["sh", "-c", script] })),
    )
    .await?;
    let id = made["Id"].as_str().unwrap_or_default().to_owned();
    if id.is_empty() {
        return Err("Docker made no command in the container.".to_owned());
    }
    let body = json!({ "Detach": false, "Tty": false }).to_string().into_bytes();
    let (_, output) = docker()
        .api(Method::POST, &format!("/exec/{id}/start"), Some(("application/json", body)))
        .await
        .map_err(|error| format!("Docker does not answer on this server : {error}"))?;
    let described = ask(Method::GET, &format!("/exec/{id}/json"), None).await?;
    Ok((described["ExitCode"].as_i64().unwrap_or(-1), demultiplexed(&output)))
}

/// The labels of a container, as Docker lists them.
fn labels_of(container: &Value) -> HashMap<String, String> {
    container["Labels"]
        .as_object()
        .map(|labels| {
            labels.iter().map(|(key, value)| (key.clone(), value.as_str().unwrap_or_default().to_owned())).collect()
        })
        .unwrap_or_default()
}

fn name_of(container: &Value) -> String {
    container["Names"][0].as_str().unwrap_or_default().trim_start_matches('/').to_owned()
}

/// Every container of the engine, running or not.
async fn containers() -> Result<Vec<Value>, String> {
    Ok(ask(Method::GET, "/containers/json?all=true", None).await?.as_array().cloned().unwrap_or_default())
}

/// The databases of the installer on this server which the person of `account` sees, and (for the root user) the
/// databases of Launchpad.
async fn databases(app: &App, account: Option<&str>) -> Result<(Vec<Installed>, Vec<Installed>), String> {
    let mut own = Vec::new();
    let mut launchpad = Vec::new();
    for container in containers().await? {
        let labels = labels_of(&container);
        let name = name_of(&container);
        let state = container["State"].as_str().unwrap_or_default().to_owned();
        let status = container["Status"].as_str().unwrap_or_default().to_owned();
        let image = container["Image"].as_str().unwrap_or_default().to_owned();
        if let Some(mut db) = Installed::of_labels(&labels, &name) {
            if db.is_of(account) {
                db.state = state;
                db.status = status;
                db.image = image;
                db.server.clone_from(&app.server.id);
                db.server_name.clone_from(&app.server.name);
                own.push(db);
            }
            continue;
        }
        if account.is_none()
            && let Some(mut db) = of_launchpad(&labels, &name, &image, &container)
        {
            db.state = state;
            db.status = status;
            db.server.clone_from(&app.server.id);
            db.server_name.clone_from(&app.server.name);
            launchpad.push(db);
        }
    }
    own.sort_by(|a, b| a.name.cmp(&b.name));
    launchpad.sort_by(|a, b| a.name.cmp(&b.name));
    Ok((own, launchpad))
}

/// A database Launchpad runs on this machine : a container of its Local mode which names a database, or a `db_…`
/// container of its Cloud mode. What the page shows of it : it is managed from Launchpad.
fn of_launchpad(labels: &HashMap<String, String>, name: &str, image: &str, container: &Value) -> Option<Installed> {
    let local = labels.contains_key(label::LAUNCHPAD_LOCAL_DATABASE);
    let cloud = labels.get(label::LAUNCHPAD_CLOUD).is_some_and(|value| value == "true") && name.starts_with("db_");
    if !local && !cloud {
        return None;
    }
    let repository = image.split(['/', ':']).rev().nth(usize::from(image.contains(':'))).unwrap_or_default();
    let engine = labels.get(label::LAUNCHPAD_LOCAL_ENGINE).cloned().unwrap_or_else(|| {
        match repository {
            "mongo" => "mongodb",
            "postgres" => "postgresql",
            "mysql" => "mysql",
            "mariadb" => "mariadb",
            other => other,
        }
        .to_owned()
    });
    let port = container["Ports"]
        .as_array()
        .and_then(|ports| ports.iter().find_map(|port| port["PublicPort"].as_u64()))
        .and_then(|port| u16::try_from(port).ok())
        .unwrap_or(0);
    // `amlr_<folder>_db_<name>` (Local mode), `db_<name>` (Cloud mode).
    let short =
        name.strip_prefix("db_").or_else(|| name.find("_db_").map(|at| &name[at + 4..])).unwrap_or(name).to_owned();
    Some(Installed {
        name: short,
        engine,
        version: image.rsplit(':').next().filter(|_| image.contains(':')).unwrap_or_default().to_owned(),
        image: image.to_owned(),
        container: name.to_owned(),
        port,
        layout: if local { "local-run" } else { "cloud" }.to_owned(),
        managed_by: "launchpad".to_owned(),
        ..Installed::default()
    })
}

/// The ports the containers of this machine hold : published by running ones, and the ports of the databases of the
/// installer, stopped ones too.
async fn ports_in_use() -> Vec<u16> {
    let mut used = Vec::new();
    for container in containers().await.unwrap_or_default() {
        if let Some(ports) = container["Ports"].as_array() {
            used.extend(
                ports.iter().filter_map(|port| port["PublicPort"].as_u64()).filter_map(|port| u16::try_from(port).ok()),
            );
        }
        if let Some(port) = labels_of(&container).get(label::PORT).and_then(|port| port.parse::<u16>().ok()) {
            used.push(port);
        }
    }
    used.sort_unstable();
    used.dedup();
    used
}

/// Whether nothing of this machine listens on a port.
fn port_is_free(port: u16) -> bool {
    std::net::TcpListener::bind(("0.0.0.0", port)).is_ok() && std::net::TcpListener::bind(("127.0.0.1", port)).is_ok()
}

/// The first free port from `start`.
async fn free_port(start: u16) -> Option<u16> {
    let used = ports_in_use().await;
    (start..=u16::MAX).find(|port| *port >= 1024 && !used.contains(port) && port_is_free(*port))
}

/// The address of the bridge of Docker : the sandboxes reach this machine there.
async fn gateway() -> Option<String> {
    let bridge = ask(Method::GET, "/networks/bridge", None).await.ok()?;
    bridge["IPAM"]["Config"]
        .as_array()?
        .iter()
        .filter_map(|config| config["Gateway"].as_str())
        .find(|gateway| gateway.parse::<std::net::Ipv4Addr>().is_ok())
        .map(str::to_owned)
}

/// A container of the installer which the person of `account` may act on : its database, as its labels say.
async fn own_container(container: &str, account: Option<&str>) -> Result<(Installed, Value), String> {
    let described = ask(Method::GET, &format!("/containers/{}/json", escaped(container)), None)
        .await
        .map_err(|error| format!("The database '{container}' is not on this server. {error}"))?;
    let labels: HashMap<String, String> = described["Config"]["Labels"]
        .as_object()
        .map(|labels| {
            labels.iter().map(|(key, value)| (key.clone(), value.as_str().unwrap_or_default().to_owned())).collect()
        })
        .unwrap_or_default();
    let name = described["Name"].as_str().unwrap_or(container).trim_start_matches('/').to_owned();
    let mut db = Installed::of_labels(&labels, &name)
        .ok_or_else(|| format!("'{container}' is no database of the Database Installer."))?;
    if !db.is_of(account) {
        return Err(format!("The database '{}' belongs to another account.", db.name));
    }
    db.state = described["State"]["Status"].as_str().unwrap_or_default().to_owned();
    db.image = described["Config"]["Image"].as_str().unwrap_or_default().to_owned();
    Ok((db, described))
}

/// The password of a database : in the environment of its container, as its image takes it.
fn password_of(db: &Installed, described: &Value) -> String {
    let Some(engine) = engine(&db.engine) else { return String::new() };
    let start = format!("{}=", engine.password_env());
    described["Config"]["Env"]
        .as_array()
        .and_then(|env| env.iter().filter_map(Value::as_str).find_map(|entry| entry.strip_prefix(&start)))
        .unwrap_or_default()
        .to_owned()
}

/// Does an operation of the installer on this server (`runOnThisServer`) : what it answers. Nothing here fails : what
/// goes wrong is in `error`.
pub async fn run_here(app: &Arc<App>, kind: &str, asked: &Document) -> Document {
    let request: Value = serde_json::from_str(&am_value::json::document_to_string(asked)).unwrap_or(Value::Null);
    let account = request["account"].as_str().filter(|account| !account.is_empty()).map(str::to_owned);
    let account = account.as_deref();
    let text = |name: &str| request[name].as_str().unwrap_or_default().to_owned();
    let answered = match kind {
        operation::HOST => Ok(host_facts(app).await),
        operation::LIST => match databases(app, account).await {
            Ok((own, launchpad)) => Ok(json!({ "databases": own, "launchpad": launchpad })),
            Err(error) => Err(error),
        },
        operation::PORT => {
            let start = request["start"].as_u64().and_then(|start| u16::try_from(start).ok()).unwrap_or(1024);
            match free_port(start).await {
                Some(port) => Ok(json!({ "port": port })),
                None => Err(format!("No free port above {start} on this server.")),
            }
        }
        operation::INSTALL => install(app, &request).await.map(|job| json!({ "job": job })),
        operation::ACTION => action(&text("container"), &text("action"), account).await,
        operation::LOGS => {
            let lines = request["lines"].as_u64().unwrap_or(400).clamp(1, MOST_LOG_LINES);
            logs(&text("container"), lines, account).await.map(|text| json!({ "text": text }))
        }
        operation::SECRET => match own_container(&text("container"), account).await {
            Ok((mut db, described)) => {
                db.server.clone_from(&app.server.id);
                db.server_name.clone_from(&app.server.name);
                let password = password_of(&db, &described);
                Ok(json!({ "database": db, "password": password }))
            }
            Err(error) => Err(error),
        },
        operation::REMOVE => {
            remove(app, &text("container"), request["deleteData"].as_bool().unwrap_or(false), account).await
        }
        other => Err(format!("'{other}' is no work of the Database Installer.")),
    };
    let value = answered.unwrap_or_else(|error| json!({ "error": error }));
    match am_value::json5::from_json(value) {
        Bson::Document(document) => document,
        _ => Document::new(),
    }
}

/// What this server says of its machine : how it is laid out, whether Docker answers there.
async fn host_facts(app: &App) -> Value {
    let layout = host::layout(app);
    let docker = docker();
    let reached = docker.is_there().await;
    json!({
        "layout": layout.name(),
        "docker": reached,
        "error": if reached { String::new() } else { "Docker does not answer on this server. Install Docker, or start it, then refresh.".to_owned() },
        "platform": std::env::consts::OS,
    })
}

// ───────────────────────────── the install ─────────────────────────────

/// Starts an install on this server : what it was asked is checked here, where the names and the ports are, then it
/// runs in the background. The install, as it starts.
async fn install(app: &Arc<App>, request: &Value) -> Result<Job, String> {
    let spec: Spec =
        serde_json::from_value(request["spec"].clone()).map_err(|error| format!("The install is not one : {error}"))?;
    let attach = request["attach"].as_bool().unwrap_or(false);
    let engine = engine(&spec.engine).ok_or("Choose MongoDB, PostgreSQL, MySQL or MariaDB.")?;
    let version =
        engine.version(&spec.version).ok_or_else(|| format!("{} has no version '{}'.", engine.name, spec.version))?;
    super::check_name(&spec.name)?;
    super::check_database(&spec.database)?;
    if !docker().is_there().await {
        return Err("Docker does not answer on this server. Install Docker, or start it, then try again.".to_owned());
    }
    let layout = host::layout(app);
    let linux = cfg!(target_os = "linux");
    let place = host::place(&layout, &spec.name, spec.reach == "network", linux, gateway().await.as_deref());
    let names: Vec<String> = containers().await?.iter().map(name_of).collect();
    if names.iter().any(|name| name.eq_ignore_ascii_case(&place.container)) {
        return Err(format!(
            "A container named '{}' is already on {}. Please choose another name.",
            place.container, app.server.name
        ));
    }
    // A database removed without its data left its volume : a new one of that name would start on that data, with the
    // password of the old one.
    if let Storage::Volume(volume) = &place.storage
        && ask(Method::GET, &format!("/volumes/{}", escaped(volume)), None).await.is_ok()
    {
        return Err(format!(
            "The data of an earlier database named '{}' is still on {} (the Docker volume {volume}). Please choose another name, or remove that volume first.",
            spec.name, app.server.name
        ));
    }
    if ports_in_use().await.contains(&spec.port) || !port_is_free(spec.port) {
        return Err(format!("Port {} is in use on {}. Please choose another port.", spec.port, app.server.name));
    }
    if !jobs::claim(app, &spec.name).await {
        return Err(format!("A database named '{}' is being installed now.", spec.name));
    }
    let mut job = Job::new(&spec, &app.server.id, &app.server.name, &place.container, attach);
    job.note(&format!("Install of {} on {} ({} layout).", version.label, app.server.name, layout.name()));
    jobs::save(app, &job).await;
    let started = job.clone();
    let app = Arc::clone(app);
    tokio::spawn(async move {
        let name = spec.name.clone();
        if let Err(error) = run(&app, &mut job, &spec, &place, &layout).await {
            tracing::warn!(database = %name, %error, "🛢️ [DB INSTALLER] An install failed.");
            job.fail(&error);
        }
        jobs::save(&app, &job).await;
        jobs::release(&app, &name).await;
    });
    Ok(started)
}

/// The steps of an install.
async fn run(app: &Arc<App>, job: &mut Job, spec: &Spec, place: &super::Place, layout: &Layout) -> Result<(), String> {
    let engine = engine(&spec.engine).ok_or("no engine")?;
    let image = engine.version(&spec.version).ok_or("no version")?.image;

    job.begin("pull", &format!("Downloading the image {image}…"));
    jobs::save(app, job).await;
    if docker().has_image(image).await.unwrap_or(false) {
        job.done("pull", &format!("The image {image} is on this server already."));
    } else {
        pull(app, job, image).await?;
        job.done("pull", &format!("Downloaded {image}."));
    }

    job.begin("create", &format!("Creating the container {}…", place.container));
    jobs::save(app, job).await;
    if let Storage::Volume(volume) = &place.storage {
        let body = json!({ "Name": volume, "Labels": { label::MANAGED: "true", label::NAME: spec.name, label::COMPOSE_PROJECT: place.project } });
        ask(Method::POST, "/volumes/create", Some(&body))
            .await
            .map_err(|error| format!("The volume {volume} could not be made : {error}"))?;
    }
    let config = super::container_config(spec, place, &super::new_replica_key(), crate::instance::now_millis());
    ask(Method::POST, &format!("/containers/create?name={}", escaped(&place.container)), Some(&config))
        .await
        .map_err(|error| format!("The container could not be made : {error}"))?;
    job.done(
        "create",
        &format!("Its data : {}. Its port : {} on {}.", place.storage.text(), spec.port, place.addresses.join(", ")),
    );

    job.begin("start", &format!("Starting {}… The first start makes its files.", engine.name));
    jobs::save(app, job).await;
    ask(Method::POST, &format!("/containers/{}/start", escaped(&place.container)), None)
        .await
        .map_err(|error| format!("The database could not start : {error}"))?;
    wait_ready(app, job, spec, &place.container, engine).await?;
    job.done("start", &format!("{} answers on port {}.", engine.name, spec.port));

    job.begin("database", &format!("Creating the database {}…", spec.database));
    // The images make the first database of PostgreSQL, MySQL and MariaDB on their first start ; MongoDB made it while
    // its replica set was made (`wait_ready`).
    job.done("database", &format!("The database {} is there.", spec.database));
    jobs::save(app, job).await;

    let mut installed = Installed {
        id: spec.id.clone(),
        name: spec.name.clone(),
        engine: spec.engine.clone(),
        version: spec.version.clone(),
        image: image.to_owned(),
        container: place.container.clone(),
        port: spec.port,
        username: spec.username.clone(),
        database: spec.database.clone(),
        account: spec.account.clone(),
        layout: place.layout.to_owned(),
        storage: place.storage.text().to_owned(),
        reach: spec.reach.clone(),
        host: spec.host.clone(),
        created_at: crate::instance::now_millis(),
        by: spec.by.clone(),
        replica_set: spec.engine == "mongodb" && spec.replica_set,
        state: "running".to_owned(),
        server: app.server.id.clone(),
        server_name: app.server.name.clone(),
        managed_by: "installer".to_owned(),
        ..Installed::default()
    };
    let mut entry = host::Entry::of(&installed, &spec.password, &app.server.id);

    if job.attach {
        job.begin("instance", &format!("Creating the instance {}…", spec.name));
        jobs::save(app, job).await;
        // The demo customers of the default data log in with a password of their own, kept next to the connection string.
        let demo_password = spec.default_data.then(super::new_password);
        let linked = super::pages::attach_instance(app, &installed, &spec.password, demo_password.as_deref()).await?;
        job.instance.clone_from(&linked.name);
        job.done(
            "instance",
            &format!("The instance {} reads its connection string from {}.", linked.name, linked.secret_path),
        );
        entry.instance = Some(linked);
        if let Some(demo_password) = demo_password {
            job.begin("data", &format!("Inserting the default data into {}…", spec.database));
            jobs::save(app, job).await;
            // The database and its instance are there : default data which fails is told, the install stays.
            match super::pages::insert_default_data(app, &installed, &demo_password).await {
                Ok(said) => job.done("data", &said),
                Err(error) => {
                    job.done("data", &format!("The default data could not be inserted : {error}"));
                    job.note(&format!("The default data could not be inserted : {error}"));
                }
            }
        }
    }
    installed.state = "running".to_owned();
    if let Some(path) = layout.manifest()
        && let Err(error) = host::change(&path, |manifest| {
            manifest.databases.retain(|other| other.id != entry.id && other.container != entry.container);
            manifest.databases.push(entry);
        })
    {
        job.note(&format!("The list of Launchpad could not be written : {error}"));
    }
    job.finish(&format!("{} {} is ready on {}, port {}.", engine.name, spec.version, app.server.name, spec.port));
    tracing::info!(database = %spec.name, server = %app.server.name, "🛢️ [DB INSTALLER] {} {} installed.", engine.name, spec.version);
    Ok(())
}

/// Downloads an image, the install saying how far it is.
async fn pull(app: &Arc<App>, job: &mut Job, image: &str) -> Result<(), String> {
    let (repository, tag) = image.rsplit_once(':').unwrap_or((image, "latest"));
    let path = format!("/images/create?fromImage={}&tag={}", escaped(repository), escaped(tag));
    let (sender, mut receiver) = tokio::sync::mpsc::unbounded_channel::<Vec<u8>>();
    let pulling = tokio::spawn(async move {
        let mut send = |piece: &[u8]| {
            let _ = sender.send(piece.to_vec());
        };
        docker().api_streamed(Method::POST, &path, None, &mut send).await
    });
    let mut layers: HashMap<String, (f64, f64, bool)> = HashMap::new();
    let mut pending = String::new();
    let mut failed: Option<String> = None;
    let mut written = std::time::Instant::now();
    while let Some(piece) = receiver.recv().await {
        pending.push_str(&String::from_utf8_lossy(&piece));
        while let Some(at) = pending.find('\n') {
            let line: String = pending.drain(..=at).collect();
            let Ok(event) = serde_json::from_str::<Value>(line.trim()) else { continue };
            if let Some(error) = event["error"].as_str() {
                failed = Some(error.to_owned());
                continue;
            }
            let id = event["id"].as_str().unwrap_or_default().to_owned();
            let status = event["status"].as_str().unwrap_or_default();
            if id.is_empty() {
                continue;
            }
            let layer = layers.entry(id).or_insert((0.0, 0.0, false));
            match status {
                "Downloading" => {
                    layer.0 = event["progressDetail"]["current"].as_f64().unwrap_or(layer.0);
                    layer.1 = event["progressDetail"]["total"].as_f64().unwrap_or(layer.1);
                }
                "Download complete" | "Pull complete" | "Already exists" => {
                    layer.2 = true;
                    layer.0 = layer.1;
                }
                _ => {}
            }
        }
        if written.elapsed() >= PROGRESS_EVERY && !layers.is_empty() {
            let done = layers.values().filter(|layer| layer.2).count();
            let (current, total) = layers.values().fold((0.0, 0.0), |(c, t), layer| (c + layer.0, t + layer.1));
            let by_bytes = if total > 0.0 { current / total } else { 0.0 };
            #[expect(clippy::cast_precision_loss, reason = "a few layers")]
            let by_layers = done as f64 / layers.len() as f64;
            job.progress = (by_bytes.max(by_layers) * 100.0).clamp(0.0, 99.0).round();
            job.message = format!(
                "Downloading the image {image}… {}% ({done} of {} layers, {:.0} MB)",
                job.progress,
                layers.len(),
                current / 1_048_576.0
            );
            jobs::save(app, job).await;
            written = std::time::Instant::now();
        }
    }
    let status = pulling.await.map_err(|error| error.to_string())??;
    if let Some(error) = failed {
        return Err(format!("The image {image} could not be downloaded : {error}"));
    }
    if !(200..300).contains(&status) {
        return Err(format!("The image {image} could not be downloaded : Docker answered {status}."));
    }
    job.progress = 100.0;
    Ok(())
}

/// Waits for a database which starts to answer : the command of its engine passes in its container. A container which
/// stops meanwhile failed : its last lines say why. MongoDB gets its replica set and its first database here.
async fn wait_ready(
    app: &Arc<App>,
    job: &mut Job,
    spec: &Spec,
    container: &str,
    engine: &super::Engine,
) -> Result<(), String> {
    let deadline = std::time::Instant::now() + Duration::from_secs(engine.ready_seconds);
    let check = if engine.id == "mongodb" {
        super::mongo_start_command(
            &spec.database,
            if spec.first_collection.is_empty() { "items" } else { &spec.first_collection },
            spec.replica_set,
        )
    } else {
        super::ready_command(engine)
    };
    let mut tries = 0_u32;
    loop {
        tokio::time::sleep(READY_EVERY).await;
        tries += 1;
        let described = ask(Method::GET, &format!("/containers/{}/json", escaped(container)), None).await?;
        let state = described["State"]["Status"].as_str().unwrap_or_default();
        if state != "running" {
            let lines = docker().logs(container).await;
            let last: Vec<&str> = lines.lines().rev().take(6).collect::<Vec<_>>().into_iter().rev().collect();
            return Err(format!("{} stopped while it started ({state}). {}", engine.name, last.join(" | ")));
        }
        match exec(container, &check).await {
            Ok((0, output)) if engine.id != "mongodb" || output.contains("AMDB_PRIMARY") => return Ok(()),
            Ok(_) | Err(_) => {}
        }
        if tries % 5 == 0 {
            job.message = format!("Waiting for {} to answer… ({} s)", engine.name, tries * 2);
            jobs::save(app, job).await;
        }
        if std::time::Instant::now() > deadline {
            let lines = docker().logs(container).await;
            let last: Vec<&str> = lines.lines().rev().take(6).collect::<Vec<_>>().into_iter().rev().collect();
            return Err(format!(
                "{} did not answer within {} s. {}",
                engine.name,
                engine.ready_seconds,
                last.join(" | ")
            ));
        }
    }
}

// ───────────────────────────── actions ─────────────────────────────

/// Starts, stops or restarts a database. One which takes longer than [`ACTION_BUDGET`] goes on, the answer says so.
async fn action(container: &str, action: &str, account: Option<&str>) -> Result<Value, String> {
    let (db, _) = own_container(container, account).await?;
    let path = match action {
        "start" => format!("/containers/{}/start", escaped(&db.container)),
        "stop" => format!("/containers/{}/stop?t=30", escaped(&db.container)),
        "restart" => format!("/containers/{}/restart?t=30", escaped(&db.container)),
        other => return Err(format!("'{other}' is no action of a database : start, stop or restart.")),
    };
    let work = tokio::spawn(async move { ask(Method::POST, &path, None).await });
    match tokio::time::timeout(ACTION_BUDGET, work).await {
        Ok(Ok(Ok(_))) => Ok(json!({ "done": true })),
        Ok(Ok(Err(error))) => Err(error),
        Ok(Err(error)) => Err(error.to_string()),
        Err(_) => Ok(json!({ "done": false, "pending": true })),
    }
}

/// The last lines of the logs of a database.
async fn logs(container: &str, lines: u64, account: Option<&str>) -> Result<String, String> {
    let (db, _) = own_container(container, account).await?;
    let path = format!("/containers/{}/logs?stdout=1&stderr=1&timestamps=1&tail={lines}", escaped(&db.container));
    let (status, bytes) = docker().api(Method::GET, &path, None).await?;
    if !(200..300).contains(&status) {
        return Err(am_sandbox::docker::message_of(&bytes));
    }
    let mut text = demultiplexed(&bytes);
    if text.len() > MOST_LOG_BYTES {
        let cut = text.len() - MOST_LOG_BYTES;
        let start = (cut..text.len()).find(|at| text.is_char_boundary(*at)).unwrap_or(text.len());
        text = text.split_off(start);
    }
    Ok(text)
}

/// Removes a database : its container, and its data when `delete_data` (the Docker volume, or the folder of the
/// server). Its line of the manifest of Launchpad goes too.
async fn remove(app: &App, container: &str, delete_data: bool, account: Option<&str>) -> Result<Value, String> {
    let (db, described) = own_container(container, account).await?;
    let removing = format!("/containers/{}?force=true", escaped(&db.container));
    let work = tokio::spawn(async move {
        let _ = ask(Method::POST, &format!("/containers/{}/stop?t=30", escaped(&db.container)), None).await;
        ask(Method::DELETE, &removing, None).await?;
        if delete_data {
            delete_storage(&db, &described).await?;
        }
        Ok::<Installed, String>(db)
    });
    let db = match tokio::time::timeout(ACTION_BUDGET, work).await {
        Ok(Ok(done)) => done?,
        Ok(Err(error)) => return Err(error.to_string()),
        Err(_) => return Ok(json!({ "done": false, "pending": true })),
    };
    if let Some(path) = host::layout(app).manifest().filter(|path| path.is_file())
        && let Err(error) =
            host::change(&path, |manifest| manifest.databases.retain(|entry| entry.container != db.container))
    {
        tracing::warn!(%error, "🛢️ [DB INSTALLER] The list of Launchpad could not be written.");
    }
    tracing::info!(database = %db.name, delete_data, "🛢️ [DB INSTALLER] A database was removed.");
    Ok(json!({ "done": true }))
}

/// The data of a removed database : its Docker volume, or its folder, removed by a container of its image which sees
/// the folder above it (API Maker may run in a container which does not).
async fn delete_storage(db: &Installed, described: &Value) -> Result<(), String> {
    if !db.storage.starts_with('/') {
        return ask(Method::DELETE, &format!("/volumes/{}", escaped(&db.storage)), None)
            .await
            .map(|_| ())
            .map_err(|error| format!("The volume {} could not be removed : {error}", db.storage));
    }
    let folder = std::path::Path::new(&db.storage);
    let (Some(parent), Some(name)) = (folder.parent(), folder.file_name().and_then(|name| name.to_str())) else {
        return Err(format!("{} is no folder of data.", db.storage));
    };
    if !name.starts_with("db_") || parent.as_os_str().len() < 2 {
        return Err(format!("{} is no folder of data of the installer.", db.storage));
    }
    let image = described["Config"]["Image"].as_str().unwrap_or_default();
    let config = json!({
        "Image": image,
        "Entrypoint": ["sh", "-c", format!("rm -rf '/amdb-data/{name}'")],
        "HostConfig": { "Binds": [format!("{}:/amdb-data", parent.display())] },
        "Labels": { label::MANAGED: "cleanup" },
    });
    let made = ask(Method::POST, "/containers/create", Some(&config)).await?;
    let id = made["Id"].as_str().unwrap_or_default().to_owned();
    ask(Method::POST, &format!("/containers/{id}/start"), None).await?;
    let waited = ask(Method::POST, &format!("/containers/{id}/wait"), None).await;
    let _ = ask(Method::DELETE, &format!("/containers/{id}?force=true"), None).await;
    match waited {
        Ok(answer) if answer["StatusCode"].as_i64() == Some(0) => Ok(()),
        Ok(answer) => Err(format!("The folder {} could not be removed (code {}).", db.storage, answer["StatusCode"])),
        Err(error) => Err(error),
    }
}

/// The answer of a server as a document of JSON.
#[must_use]
pub fn json_of(answer: &Document) -> Value {
    serde_json::from_str(&am_value::json::document_to_string(answer)).unwrap_or(Value::Null)
}

/// A request to a server, as a document.
#[must_use]
pub fn request_of(kind: &str, account: Option<&str>, mut payload: Value) -> Document {
    payload["operationType"] = Value::String(kind.to_owned());
    payload["account"] = Value::String(account.unwrap_or_default().to_owned());
    match am_value::json5::from_json(payload) {
        Bson::Document(document) => document,
        _ => doc! {},
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_streams_of_docker_are_read_with_or_without_their_headers() {
        let mut framed = vec![1, 0, 0, 0, 0, 0, 0, 3];
        framed.extend_from_slice(b"abc");
        framed.extend_from_slice(&[2, 0, 0, 0, 0, 0, 0, 2]);
        framed.extend_from_slice(b"de");
        assert_eq!(demultiplexed(&framed), "abcde");
        assert_eq!(demultiplexed(b"plain text"), "plain text");
    }

    #[test]
    fn the_databases_of_launchpad_are_recognized_by_their_labels() {
        let mut labels = HashMap::new();
        labels.insert(label::LAUNCHPAD_LOCAL_DATABASE.to_owned(), "k1".to_owned());
        labels.insert(label::LAUNCHPAD_LOCAL_ENGINE.to_owned(), "postgresql".to_owned());
        let container = json!({ "Ports": [{ "PublicPort": 5433, "PrivatePort": 5432 }] });
        let db = of_launchpad(&labels, "amlr_ab12_db_shop", "postgres:17", &container).expect("a database");
        assert_eq!(
            (db.name.as_str(), db.engine.as_str(), db.port, db.version.as_str()),
            ("shop", "postgresql", 5433, "17")
        );
        assert_eq!((db.layout.as_str(), db.managed_by.as_str()), ("local-run", "launchpad"));
        let mut cloud = HashMap::new();
        cloud.insert(label::LAUNCHPAD_CLOUD.to_owned(), "true".to_owned());
        let db = of_launchpad(&cloud, "db_orders", "mongo:8.0", &json!({})).expect("a database");
        assert_eq!((db.name.as_str(), db.engine.as_str(), db.layout.as_str()), ("orders", "mongodb", "cloud"));
        assert!(
            of_launchpad(&cloud, "api_maker_mongodb", "mongo:8.0", &json!({})).is_none(),
            "API Maker's own MongoDB"
        );
        assert!(of_launchpad(&HashMap::new(), "db_x", "mysql:8.4", &json!({})).is_none());
    }

    /// Installs each engine as an install does, on the Docker of this machine, from images it has already : the body of
    /// the container, the command which says it answers, the first database of MongoDB alone and as a replica set, the
    /// password read back, the logs, a stop and a start, the removal with the data. Only containers and volumes named
    /// `db_amdbtest_…` are made and removed.
    ///
    /// `cargo test -p am-core --lib db_installer::local::tests::every_engine_is_installed_on_docker -- --ignored`
    #[tokio::test]
    #[ignore = "needs Docker, and the images postgres:17, mysql:8.4, mariadb:11.4 and mongo:8.0"]
    async fn every_engine_is_installed_on_docker() {
        use super::super::{Spec, container_config, engine as engine_of, host, mongo_start_command, ready_command};
        assert!(docker().is_there().await, "Docker answers");
        for (engine_id, version, replica_set) in [
            ("postgresql", "17", false),
            ("mysql", "8.4", false),
            ("mariadb", "11.4", false),
            ("mongodb", "8.0", false),
            ("mongodb", "8.0", true),
        ] {
            let engine = engine_of(engine_id).expect("an engine");
            let image = engine.version(version).expect("a version").image;
            assert!(docker().has_image(image).await.unwrap_or(false), "{image} is on this machine");
            let name = format!("amdbtest_{}", super::super::new_id());
            let port = free_port(engine.default_port).await.expect("a free port");
            let spec = Spec {
                id: super::super::new_id(),
                name: name.clone(),
                engine: engine_id.into(),
                version: version.into(),
                port,
                username: engine.default_user.into(),
                password: super::super::new_password(),
                database: "app_db".into(),
                reach: "local".into(),
                host: "127.0.0.1".into(),
                account: "65a1b2c3d4e5f6a7b8c9d0e1".into(),
                by: "test@example.com".into(),
                first_collection: "items".into(),
                default_data: false,
                replica_set,
            };
            let place = host::place(
                &host::Layout::Standalone,
                &name,
                false,
                cfg!(target_os = "linux"),
                gateway().await.as_deref(),
            );
            let Storage::Volume(volume) = &place.storage else { panic!("a volume") };
            ask(Method::POST, "/volumes/create", Some(&json!({ "Name": volume }))).await.expect("the volume");
            let config =
                container_config(&spec, &place, &super::super::new_replica_key(), crate::instance::now_millis());
            ask(Method::POST, &format!("/containers/create?name={}", place.container), Some(&config))
                .await
                .expect("the container");
            ask(Method::POST, &format!("/containers/{}/start", place.container), None).await.expect("started");

            let check = if engine_id == "mongodb" {
                mongo_start_command(&spec.database, "items", replica_set)
            } else {
                ready_command(engine)
            };
            let deadline = std::time::Instant::now() + Duration::from_secs(engine.ready_seconds);
            loop {
                tokio::time::sleep(READY_EVERY).await;
                if let Ok((0, output)) = exec(&place.container, &check).await
                    && (engine_id != "mongodb" || output.contains("AMDB_PRIMARY"))
                {
                    break;
                }
                assert!(
                    std::time::Instant::now() < deadline,
                    "{engine_id} answers in time : {}",
                    docker().logs(&place.container).await
                );
            }

            // The first database is there, and the password of the container opens it.
            let list = match engine_id {
                "postgresql" => format!("psql -h 127.0.0.1 -U {} -d app_db -tAc 'select current_database()'", spec.username),
                "mysql" => "mysql -h 127.0.0.1 -uroot --password=\"$MYSQL_ROOT_PASSWORD\" -N -e 'SHOW DATABASES'".to_owned(),
                "mariadb" => "mariadb -h 127.0.0.1 -uroot --password=\"$MARIADB_ROOT_PASSWORD\" -N -e 'SHOW DATABASES'".to_owned(),
                _ => "mongosh --quiet --norc -u \"$MONGO_INITDB_ROOT_USERNAME\" -p \"$MONGO_INITDB_ROOT_PASSWORD\" --authenticationDatabase admin --eval \"db.getMongo().getDBNames().join(' ') + ' ' + (db.hello().setName || 'alone')\"".to_owned(),
            };
            let (code, output) = exec(&place.container, &list).await.expect("asked");
            assert_eq!(code, 0, "{engine_id} : {output}");
            assert!(output.contains("app_db"), "{engine_id} has its first database : {output}");
            if engine_id == "mongodb" {
                let set = if replica_set { "rs0" } else { "alone" };
                assert!(output.contains(set), "{set} : {output}");
            }
            // The port of the machine reaches it.
            assert!(tokio::net::TcpStream::connect(("127.0.0.1", port)).await.is_ok(), "{engine_id} on port {port}");

            // What the page reads : its labels, its password, its logs.
            let (db, described) = own_container(&place.container, Some(&spec.account)).await.expect("its database");
            assert_eq!((db.name.as_str(), db.port, db.state.as_str()), (name.as_str(), port, "running"));
            assert_eq!(db.replica_set, replica_set, "{engine_id} : read back from its labels");
            assert_eq!(password_of(&db, &described), spec.password);
            assert!(own_container(&place.container, Some("another")).await.is_err(), "another account is refused");
            assert!(!logs(&place.container, 50, None).await.expect("its logs").is_empty());
            assert!(ports_in_use().await.contains(&port));

            // Stopped, started again : it answers again on its data.
            let stopped = action(&place.container, "stop", None).await.expect("stopped");
            if stopped["done"] == json!(true) {
                let (_, described) = own_container(&place.container, None).await.expect("its database");
                assert_ne!(described["State"]["Status"], "running");
            }
            action(&place.container, "start", None).await.expect("started");

            // Removed with its data.
            let _ = ask(Method::POST, &format!("/containers/{}/stop?t=10", place.container), None).await;
            ask(Method::DELETE, &format!("/containers/{}?force=true", place.container), None).await.expect("removed");
            delete_storage(&db, &described).await.expect("its volume removed");
            assert!(ask(Method::GET, &format!("/volumes/{volume}"), None).await.is_err(), "the volume is gone");
        }
    }

    #[test]
    fn a_request_to_a_server_says_the_operation_and_the_account() {
        let request = request_of(operation::LOGS, Some("a1"), json!({ "container": "db_shop" }));
        assert_eq!(request.get_str("operationType").ok(), Some(operation::LOGS));
        assert_eq!(request.get_str("account").ok(), Some("a1"));
        assert_eq!(request_of(operation::LIST, None, json!({})).get_str("account").ok(), Some(""));
    }
}
