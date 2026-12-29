//! The tools of the admin panel around the instances (`InstancesMUtils`) : the caches, what the panel starts with,
//! the keys of the Redis of the kept answers, the counters of the auto increment fields, the console of an
//! account, the keys of a secret an instance can name, the servers of the cluster.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use bson::{Bson, Document, doc};

use am_value::js::number::{number_to_string, string_to_number};
use am_value::js::value::{is_nullish, is_truthy, to_number, to_text};
use am_value::json5::number_value;

use super::{account, body_of, id_of, js_error};
use crate::app::{App, collection};
use crate::error::Thrown;
use crate::request::ApiRequest;
use crate::sites::generic;
use crate::sites::hooks::common::{flush_internal_caches, flush_kept_answers};
use crate::sites::models::Model;
use crate::sites::reach::{Asker, Reach};

/// The prefix of the counters of the auto increment fields (`keyPrefixAutoIncrement`).
const AUTO_INCREMENT: &str = "AM:important:auto-increment";
/// The deepest tree of names this backend writes : JavaScript runs out of stack on a deeper one, and so would
/// the writing of the answer here.
const DEEPEST_TREE: usize = 1000;

/// A key as `ioredis` sends it : nothing for `null` and `undefined`, else the text of the value.
fn key_of(value: Option<&Bson>) -> String {
    value.filter(|value| !is_nullish(value)).map(to_text).unwrap_or_default()
}

/// What a template literal of JavaScript writes for a value which may not be there.
fn shown(value: Option<&Bson>) -> String {
    value.map_or_else(|| "undefined".to_owned(), to_text)
}

/// The account of a path for the routes which name it without reading it first : `None` when there is none.
async fn account_or_none(app: &App, api_path: &str) -> Result<Option<Arc<Document>>, Thrown> {
    app.account_of_path(api_path).await
}

/// `POST /test-instance` (`testInstance`) : connects to the server of the instance the body describes, as the form
/// of an instance has it (its connection string is a path of the default secret of the account its `user`
/// names), and closes the connection again. A server MongoDB found none of in time is said in words of its own.
///
/// Like the Node.js backend, the account is the one the body names : for a person of the panel its own, the
/// connection string is read from the secrets of that account.
pub(super) async fn test_instance(app: &Arc<App>, request: &ApiRequest, asker: &Asker) -> Result<Bson, Thrown> {
    let instance = body_of(request);
    asker.admit_account(instance.get("user"))?;
    // A kind of database this server has no driver of : refused in words, as the save of an instance refuses it.
    let Some(engine) = app.engines.of_instance(&instance).cloned() else {
        let message =
            format!("Please provide valid instance type from [{}].", crate::sites::hooks::instances::KINDS.join(", "));
        return Err(Thrown::Errors(vec![doc! { "message": message, "code": crate::consts::status::BAD_REQUEST }]));
    };
    // The account as the secrets are asked for it : what is no id is refused the way mongoose refuses it.
    let user = instance.get("user").cloned().unwrap_or(Bson::Undefined);
    let filter = doc! { "isDefault": true, "user": user, "active": true };
    let user_id = match generic::cast_filter(Model::Secrets, &filter) {
        Ok(cast) => cast.get_object_id("user").ok(),
        Err(thrown) => {
            let message = match &thrown {
                Thrown::Exception(exception) => exception.message.clone(),
                Thrown::Errors(errors) => {
                    errors.first().and_then(|error| error.get("message")).map(to_text).unwrap_or_default()
                }
                _ => String::new(),
            };
            return Err(Thrown::Errors(vec![
                doc! { "message": message, "code": crate::consts::status::INTERNAL_SERVER_ERROR },
            ]));
        }
    };
    let user = Arc::new(user_id.map_or_else(Document::new, |id| doc! { "_id": id }));
    let common = crate::instance::context::of_account(app, user).await?;
    let names = crate::system::tables::Named {
        instance: instance.get("name").map(to_text).unwrap_or_default(),
        database: String::new(),
        table: String::new(),
    };
    let kind = crate::consts::InstanceApi { kind: crate::consts::InstanceApiKind::GetAll, schema: false };
    let am =
        crate::system::tables::request_of_table(&common, names, Arc::new(instance), Arc::clone(&engine), kind, None);
    match engine.try_connection(app, &am).await {
        Ok(()) => Ok(Bson::Boolean(true)),
        Err(Thrown::NotDone(what)) => Err(Thrown::NotDone(what)),
        Err(Thrown::Exception(exception))
            if exception.stack.as_deref().is_some_and(|stack| stack.starts_with("MongoServerSelectionError")) =>
        {
            Err(Thrown::Errors(vec![doc! { "message": "Connection timeout. Unable to connect to database." }]))
        }
        // `{ message: e.message, code: 500 }` : a list of errors has no message.
        Err(thrown) => {
            let mut error = Document::new();
            if let Thrown::Exception(exception) = &thrown {
                error.insert("message", exception.message.clone());
            }
            error.insert("code", crate::consts::status::INTERNAL_SERVER_ERROR);
            Err(Thrown::Errors(vec![error]))
        }
    }
}

/// `POST /:apiPath/restart-all-backend-processes` (`restartAllBackendProcesses`) : every process of the installation
/// is told to start again, a second from now (the answer leaves first).
pub(super) fn restart_all_processes(app: &Arc<App>) -> Bson {
    let app = Arc::clone(app);
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        app.events.cluster_event("RESTART_ALL_PROCESSES", serde_json::json!({})).await;
    });
    Bson::Boolean(true)
}

/// `POST /:apiPath/restart-all-sandbox` (`restartAllSandbox`) : the sandboxes of the account are made anew, on
/// every server.
pub(super) async fn restart_sandboxes(app: &App, api_path: &str) -> Result<Bson, Thrown> {
    let user = super::account(app, api_path, "_id").await?;
    let id = id_of(&user)?;
    app.events.cluster_event("REMOVE_SANDBOX_OF_ADMIN_USER", serde_json::json!({ "adminId": id.to_hex() })).await;
    Ok(Bson::Boolean(true))
}

/// `POST /:apiPath/get-generated-interface-code` (`getGeneratedInterfaceCode`) : the file of the interfaces of the
/// tables of the account, for `db-interfaces.ts`; nothing for any other file.
pub(super) async fn generated_interface_code(app: &App, request: &ApiRequest, api_path: &str) -> Result<Bson, Thrown> {
    if body_of(request).get_str("_id").ok() != Some("db-interfaces.ts") {
        return Ok(Bson::Undefined);
    }
    let user = super::account(app, api_path, "_id").await?;
    let admin = user.get("_id").cloned().unwrap_or(Bson::Undefined);
    Ok(Bson::Document(crate::sites::types::db_interfaces_of(app, &admin).await?))
}

/// `POST /execute-data-migration-script` (`executeDataMigrationScript`) : runs the migration scripts the body names
/// (an id, or a list of them) in the order of their `order`, each in the sandbox of its account. The answer is the
/// body, or what the scripts threw. A person of the panel runs the scripts of its own account : one script of another
/// account among them and none runs.
pub(super) async fn execute_migration_scripts(
    app: &Arc<App>,
    request: &ApiRequest,
    asker: &Asker,
) -> Result<Bson, Thrown> {
    let given = match &request.body {
        Bson::Array(items) => items.clone(),
        one => vec![one.clone()],
    };
    let filter = generic::cast_filter(Model::DatabasesMigrations, &doc! { "_id": { "$in": given } })
        .map_err(super::thrown_as_is)?;
    let ids: Vec<bson::oid::ObjectId> = filter
        .get_document("_id")
        .ok()
        .and_then(|condition| condition.get_array("$in").ok())
        .map(|ids| ids.iter().filter_map(Bson::as_object_id).collect())
        .unwrap_or_default();
    if let Reach::Account(account) = asker.reach {
        let of_others = doc! { "_id": { "$in": ids.clone() }, "user": { "$ne": account } };
        let found = generic::documents(app, Model::DatabasesMigrations).await.find_one(of_others).await;
        if found.map_err(crate::engine::mongo::exception)?.is_some() {
            return Err(Thrown::forbidden(crate::sites::reach::OTHER_ACCOUNT));
        }
    }
    let mut errors = Vec::new();
    crate::migrations::run_migration_scripts(app, &ids, &mut errors).await?;
    if errors.is_empty() { Ok(request.body.clone()) } else { Err(Thrown::Errors(errors)) }
}

/// `POST /settings/get-installed-packages-and-schemas` (`getInstalledPackages`) : the packages of JavaScript the
/// sandboxes of the account have, by name. Sandboxes come with no package of their own : these are the account's.
/// The account is the one the body names (`adminId`) : for a person of the panel its own.
pub(super) async fn installed_packages(app: &App, request: &ApiRequest, asker: &Asker) -> Result<Bson, Thrown> {
    let body = body_of(request);
    asker.admit_account(body.get("adminId"))?;
    let admin = body.get("adminId").cloned().unwrap_or(Bson::Undefined);
    // The account is read first (`getUserFromUserId`) : what is no id is refused there.
    let filter = generic::cast_filter(Model::Users, &doc! { "_id": admin }).map_err(super::thrown_as_is)?;
    let user = app.find_one(crate::app::collection::USERS, filter).await?;
    let mut packages: Vec<(String, String)> = user
        .and_then(|user| crate::sandbox_env::environment_of_family(app, &user, am_sandbox::Family::JavaScript))
        .map(|environment| environment.packages.into_iter().map(|package| (package.name, package.version)).collect())
        .unwrap_or_default();
    packages.sort_by(|left, right| left.0.encode_utf16().cmp(right.0.encode_utf16()));
    let mut dependencies = Document::new();
    for (name, version) in packages {
        dependencies.insert(name, version);
    }
    Ok(Bson::Document(doc! { "tpNpmPackageAndVersion": dependencies }))
}

/// `GET /cache/reset` (`resetCache`) : the kept answers of the APIs, then every cache of the installation.
pub(super) async fn reset_cache(app: &App) -> Result<Bson, Thrown> {
    flush_kept_answers(app).await;
    flush_internal_caches(app).await;
    Ok(Bson::Null)
}

/// `GET /settings/backend-settings` (`getBackendSettings`) : what the admin panel asks for each time it loads.
pub(super) fn backend_settings(app: &App) -> Bson {
    let mut settings = doc! { "extensions": true };
    settings.insert("osType", os_type());
    // API Maker v4 : the page of its updates deploys its package of npm (one per machine).
    settings.insert("edition", "rust");
    settings.insert("releasePackage", crate::self_update::package_name(crate::self_update::this_arch()));
    // A container of the image of Docker Hub (or of API Maker Launchpad, or API Maker Cloud) : its version is the one
    // of the image, the page of the updates says why instead of offering one, and who changes it.
    if let Some(image) = crate::self_update::docker_image() {
        settings.insert("dockerImage", image);
    }
    if let Some(refused) = crate::self_update::refusal_here(&app.settings) {
        settings.insert("selfUpdateRefusal", refused);
        settings.insert("selfUpdateBy", crate::self_update::container_run_by(&app.settings).as_str());
    }
    // How this server was installed : the panel suggests API Maker Launchpad when Launchpad does not run it.
    settings.insert("installedBy", crate::self_update::installed_by(&app.settings).as_str());
    // A project moved from Supabase : its account shows the Supabase section.
    if let Some(project) = app.supabase.get() {
        settings.insert(
            "supabase",
            doc! { "project": project.project.name.clone(), "adminPath": project.project.admin_path.clone() },
        );
    }
    Bson::Document(settings)
}

/// The name Node.js gives the system it runs on (`os.type()`).
fn os_type() -> &'static str {
    match std::env::consts::OS {
        "macos" | "ios" => "Darwin",
        "linux" | "android" => "Linux",
        "windows" => "Windows_NT",
        "freebsd" => "FreeBSD",
        "openbsd" => "OpenBSD",
        "netbsd" => "NetBSD",
        "solaris" | "illumos" => "SunOS",
        "aix" => "AIX",
        other => other,
    }
}

/// `GET /get-external-setup-status` (`getExternalSetupStatus`) : whether a Redis for the kept answers and a
/// database for the logs are set up.
pub(super) async fn external_setup_status(app: &App) -> Bson {
    Bson::Document(doc! {
        "isRedisSetupDone": app.answers.is_configured(),
        "isLogsSetupDone": app.logs.is_wanted(app).await,
    })
}

/// `GET /get-redis-keys-tree` (`getRedisKeysTree`) : the keys of the Redis of the kept answers as a tree of the
/// parts of their names, in the order of their names in small letters.
pub(super) async fn redis_keys_tree(app: &App) -> Result<Bson, Thrown> {
    let Some(mut keys) = app.answers.listed("*").await else {
        return Err(js_error("TypeError", "Cannot read properties of undefined (reading 'map')"));
    };
    // `_.orderBy` with `toLowerCase()` : the order of JavaScript (UTF-16 code units), equal ones as they were.
    keys.sort_by_cached_key(|key| key.to_lowercase().encode_utf16().collect::<Vec<u16>>());
    if keys.iter().any(|key| key.split(':').filter(|part| !part.is_empty()).count() > DEEPEST_TREE) {
        return Err(js_error("RangeError", "Maximum call stack size exceeded"));
    }
    Ok(Bson::Array(tree_of(&keys, ':')))
}

/// The tree of names made of parts (`GetTreeFromStringArray`) : a node per path, `{ text, _id, items }`, the
/// first name with a path making its node. Empty parts are left out.
fn tree_of(names: &[String], splitter: char) -> Vec<Bson> {
    struct Node {
        text: String,
        id: String,
        items: Vec<usize>,
    }
    let separator = splitter.to_string();
    let mut nodes: Vec<Node> = Vec::new();
    let mut roots: Vec<usize> = Vec::new();
    let mut by_path: HashMap<String, usize> = HashMap::new();
    for name in names {
        let mut path = String::new();
        let mut parent: Option<usize> = None;
        for part in name.split(splitter).filter(|part| !part.is_empty()) {
            if !path.is_empty() {
                path.push_str(&separator);
            }
            path.push_str(part);
            let index = match by_path.get(&path) {
                Some(&index) => index,
                None => {
                    let index = nodes.len();
                    nodes.push(Node { text: part.to_owned(), id: path.clone(), items: Vec::new() });
                    match parent {
                        Some(parent) => nodes[parent].items.push(index),
                        None => roots.push(index),
                    }
                    by_path.insert(path.clone(), index);
                    index
                }
            };
            parent = Some(index);
        }
    }
    // A node is made after its parent : built from the last one back, every child is ready before its parent.
    let mut built: Vec<Option<Document>> = Vec::with_capacity(nodes.len());
    built.resize_with(nodes.len(), || None);
    for index in (0..nodes.len()).rev() {
        let node = &mut nodes[index];
        let mut document = doc! { "text": std::mem::take(&mut node.text), "_id": std::mem::take(&mut node.id) };
        if !node.items.is_empty() {
            let items: Vec<Bson> =
                node.items.iter().filter_map(|&item| built[item].take()).map(Bson::Document).collect();
            document.insert("items", items);
        }
        built[index] = Some(document);
    }
    roots.into_iter().filter_map(|index| built[index].take()).map(Bson::Document).collect()
}

/// `POST /save-redis-keys` and `PUT /update-redis-keys` (`saveRedisKeys`, `updateRedisKeys`) : a key of the Redis
/// of the kept answers set to the JSON of a value, for the seconds the body gives.
pub(super) async fn set_redis_key(app: &App, request: &ApiRequest) -> Result<Bson, Thrown> {
    let body = body_of(request);
    let key = key_of(body.get("keyName"));
    let value = match body.get("redisCodeStr") {
        // `JSON.stringify(undefined)` is no text : `ioredis` sends nothing.
        None | Some(Bson::Undefined) => String::new(),
        Some(value) => am_value::json::to_string(value),
    };
    // `if (ttl) ... 'EX', Math.ceil(Math.abs(ttl))` : Redis says what it thinks of a number which is none.
    let seconds = body.get("ttl").filter(|ttl| is_truthy(ttl)).map(|ttl| number_to_string(to_number(ttl).abs().ceil()));
    if let Err(error) = app.answers.set(&key, &value, seconds.as_deref()).await {
        let mut args = vec![Bson::String(key), Bson::String(value)];
        if let Some(seconds) = seconds {
            args.extend([Bson::String("EX".to_owned()), Bson::String(seconds)]);
        }
        return Err(redis_error(&error, "set", args));
    }
    Ok(Bson::Boolean(true))
}

/// An error of Redis as `ioredis` throws it : what the server answered as a `ReplyError` with the command it
/// refused, anything else as an `Error`.
fn redis_error(error: &redis::RedisError, name: &str, args: Vec<Bson>) -> Thrown {
    match (error.code(), error.detail()) {
        (Some(code), detail) => {
            let message = detail.map_or_else(|| code.to_owned(), |detail| format!("{code} {detail}"));
            Thrown::Exception(Box::new(crate::error::Exception {
                stack: Some(format!("ReplyError: {message}")),
                message,
                fields: doc! { "command": { "name": name, "args": args } },
            }))
        }
        (None, _) => Thrown::exception(error.to_string()),
    }
}

/// `POST /get-redis-value` (`getRedisValue`) : the value of a key of the Redis of the kept answers, read as JSON
/// when it is some, and the seconds it is kept for.
pub(super) async fn redis_value(app: &App, request: &ApiRequest) -> Bson {
    let body = body_of(request);
    let key = key_of(body.get("data"));
    let mut answer = Document::new();
    if let Some((text, ttl)) = app.answers.text_and_ttl(&key).await {
        if let Some(text) = text.filter(|text| !text.is_empty()) {
            let value = am_value::json::parse(&text).unwrap_or(Bson::String(text));
            answer.insert("value", value);
        }
        if let Some(ttl) = ttl {
            #[expect(clippy::cast_precision_loss, reason = "a JavaScript number is a double")]
            answer.insert("ttl", number_value(ttl as f64));
        }
    }
    Bson::Document(answer)
}

/// `POST /redis-keys-delete` (`deleteRedisKey`) : every key of the Redis of the kept answers which starts with
/// one of the body. A text is iterated as JavaScript iterates it : by its characters.
pub(super) async fn delete_redis_keys(app: &App, request: &ApiRequest) -> Result<Bson, Thrown> {
    let body = body_of(request);
    let starts: Vec<String> = match body.get("data") {
        Some(Bson::Array(items)) => items.iter().map(to_text).collect(),
        Some(Bson::String(text)) => text.chars().map(String::from).collect(),
        _ => return Err(js_error("TypeError", "keys is not iterable")),
    };
    for start in starts {
        app.answers.remove_starting(&start).await;
    }
    Ok(Bson::Boolean(true))
}

/// `POST /:apiPath/get-all-auto-increment` (`getAllAutoIncrementKeys`) : the counters of the auto increment
/// fields of an account, with the instance, the database, the table and the field each counts for.
pub(super) async fn auto_increments(app: &App, api_path: &str) -> Result<Bson, Thrown> {
    let user = account(app, api_path, "apiPath").await?;
    let path = user.get("apiPath").map(to_text).unwrap_or_default();
    let keys = crate::kv::listed(app, &format!("{AUTO_INCREMENT}:{path}*")).await;
    let values = crate::kv::values(app, &keys).await;
    let mut counters = Vec::with_capacity(keys.len());
    for (index, key) in keys.iter().enumerate() {
        // `AM:important:auto-increment:<apiPath>:<instance>:<database>:<table>:<field>`
        let parts: Vec<&str> = key.split(':').skip(4).collect();
        let mut counter = doc! { "key": parts.join(":") };
        match values.get(index) {
            Some(Some(value)) => counter.insert("value", value.as_str()),
            Some(None) => counter.insert("value", Bson::Null),
            None => None,
        };
        for (name, part) in ["instance", "database", "collection", "field"].into_iter().zip(&parts) {
            counter.insert(name, *part);
        }
        counters.push(Bson::Document(counter));
    }
    Ok(Bson::Array(counters))
}

/// The key of the counter the body names, for the account of a path (`getRedisKeyAutoIncrement`).
async fn counter_key(app: &App, api_path: &str, body: &Document) -> Result<String, Thrown> {
    let Some(user) = account_or_none(app, api_path).await? else {
        return Err(Thrown::exception(format!("Invalid user path '{api_path}' provided.")));
    };
    let key = match body.get("key") {
        Some(Bson::String(key)) => key,
        None | Some(Bson::Undefined) => {
            return Err(js_error("TypeError", "Cannot read properties of undefined (reading 'split')"));
        }
        Some(Bson::Null) => return Err(js_error("TypeError", "Cannot read properties of null (reading 'split')")),
        Some(_) => return Err(js_error("TypeError", "body.key.split is not a function")),
    };
    Ok(format!("{AUTO_INCREMENT}:{}:{key}", user.get("apiPath").map(to_text).unwrap_or_default()))
}

/// `PUT /:apiPath/update-auto-increment-key` (`updateAutoIncrementKey`) : a counter set to the value of the body,
/// answered as it was kept.
pub(super) async fn update_auto_increment(app: &App, request: &ApiRequest, api_path: &str) -> Result<Bson, Thrown> {
    let mut body = body_of(request);
    let key = counter_key(app, api_path, &body).await?;
    let value = match body.get("value") {
        None | Some(Bson::Undefined) => {
            return Err(js_error("TypeError", "Cannot read properties of undefined (reading 'toString')"));
        }
        Some(Bson::Null) => return Err(js_error("TypeError", "Cannot read properties of null (reading 'toString')")),
        Some(value) => to_text(value),
    };
    if !crate::kv::set(app, &key, &value, 0).await {
        return Err(Thrown::exception("The counter could not be written to the Redis of the installation."));
    }
    let kept = crate::kv::get(app, &key).await;
    // `Number(null)` is 0.
    let number = kept.as_deref().map_or(0.0, string_to_number);
    body.insert("value", number_value(number));
    Ok(Bson::Document(body))
}

/// `POST /:apiPath/delete-auto-increment-key` (`deleteAutoIncrement`) : a counter removed. The body is answered.
pub(super) async fn delete_auto_increment(app: &App, request: &ApiRequest, api_path: &str) -> Result<Bson, Thrown> {
    let body = body_of(request);
    let key = counter_key(app, api_path, &body).await?;
    crate::kv::remove(app, &[key.as_str()]).await;
    Ok(Bson::Document(body))
}

/// `GET /:apiPath/get-console-logs` (`getConsoleLogs`) : what the code of an account printed, what still waits
/// to be written too.
pub(super) async fn console_logs(app: &App, api_path: &str) -> Result<Bson, Thrown> {
    let user = account(app, api_path, "_id").await?;
    let id = id_of(&user)?.to_hex();
    app.console.flush(app, &id).await;
    Ok(crate::kv::get(app, &crate::console::key(&id)).await.map_or(Bson::Null, Bson::String))
}

/// `DELETE /:apiPath/clear-console-logs` (`clearConsoleLogs`)
pub(super) async fn clear_console_logs(app: &App, api_path: &str) -> Result<Bson, Thrown> {
    let user = account(app, api_path, "_id").await?;
    let key = crate::console::key(&id_of(&user)?.to_hex());
    crate::kv::remove(app, &[key.as_str()]).await;
    Ok(Bson::Boolean(true))
}

/// `POST /:apiPath/get-all-connected-servers` (`getAllConnectedServers`) : the servers of the cluster which are there
/// (`AM:important:servers`). `_id` is what the pages of the servers name a server by.
pub(super) async fn connected_servers(app: &App) -> Bson {
    let mut seen: HashSet<String> = HashSet::new();
    let mut servers = Vec::new();
    let live = crate::servers::live(app).await;
    for server in live {
        if seen.insert(server.id.clone()) {
            let name = if server.name.is_empty() || server.name == server.id {
                server.id.clone()
            } else {
                format!("{} ({})", server.name, server.id)
            };
            servers.push(Bson::Document(doc! { "_id": server.id, "name": name }));
        }
    }
    Bson::Array(servers)
}

/// The default secret of an account, with its keys (`getSecretFromRequestParams`, `setKeysParsedObjectInSecret`).
async fn default_secret_keys(app: &App, api_path: &str) -> Result<Option<Document>, Thrown> {
    let user = account(app, api_path, "_id").await?;
    let filter = doc! { "isDefault": true, "user": id_of(&user)?, "active": true };
    let Some(secret) = app.find_one(collection::SECRETS, filter).await? else { return Ok(None) };
    let keys = app.keys_of_secret(&secret)?;
    Ok(keys.as_ref().as_ref().ok().cloned())
}

/// `GET /:apiPath/get-connection-string-secret` (`getConnectionStringSecret`) : the paths of the default secret
/// of an account which hold a text, for the connection strings of the instances.
pub(super) async fn connection_string_secrets(app: &App, api_path: &str) -> Result<Bson, Thrown> {
    let Some(keys) = default_secret_keys(app, api_path).await? else { return Ok(Bson::Array(Vec::new())) };
    let flat = crate::instance::flat::flatten(&mut Bson::Document(keys.clone()), false)?;
    let mut paths = Vec::new();
    for path in am_value::js::object::in_js_order(flat).keys() {
        if matches!(crate::instance::schema::value_in(&keys, path), Some(Bson::String(_))) {
            paths.push(Bson::Document(doc! { "name": path.as_str(), "value": path.as_str() }));
        }
    }
    Ok(Bson::Array(paths))
}

/// `POST /:apiPath/get-diagram-image` (`getDiagramImage`) : the active schemas of an account, the ones of the body
/// when it names some, for the diagram of its tables.
pub(super) async fn diagram_schemas(app: &App, request: &ApiRequest, api_path: &str) -> Result<Bson, Thrown> {
    let Some(user) = account_or_none(app, api_path).await? else {
        return Err(Thrown::Errors(vec![doc! { "message": format!("User not found with api path '{api_path}'.") }]));
    };
    let body = body_of(request);
    let mut filter = doc! { "user": id_of(&user)?, "active": true };
    if let Some(ids) = body.get("schemaIdArr").filter(|ids| has_length(ids)) {
        filter.insert("_id", doc! { "$in": ids.clone() });
    }
    let filter = generic::cast_filter(Model::Schemas, &filter)?;
    let schemas = app.find(collection::SCHEMAS, filter).await?;
    if schemas.is_empty() {
        return Err(Thrown::Errors(vec![
            doc! { "message": "Please create instance and create schemas to generate diagram." },
        ]));
    }
    Ok(Bson::Array(schemas.iter().map(|schema| Bson::Document(Document::clone(schema))).collect()))
}

/// `value?.length` is truthy : a list or a text with something in it.
fn has_length(value: &Bson) -> bool {
    match value {
        Bson::Array(items) => !items.is_empty(),
        Bson::String(text) => !text.is_empty(),
        _ => false,
    }
}

/// `POST /api/sites/instance-api-settings/:apiPath/get-instance-api-settings` (`getInstanceApiSettings`) : the
/// settings of an API of a table, an empty object when it has none.
pub(super) async fn instance_api_settings(app: &App, request: &ApiRequest, api_path: &str) -> Result<Bson, Thrown> {
    let body = body_of(request);
    let user = account(app, api_path, "_id").await?;
    let user_id = id_of(&user)?;
    let name = body.get("instanceName").cloned().unwrap_or(Bson::Undefined);
    let given = |key: &str| body.get(key).cloned().unwrap_or(Bson::Undefined);
    let database = match body.get("databaseName") {
        Some(database) => Bson::String(to_text(database)),
        None => given("databaseName"),
    };
    let filter = doc! {
        "instanceName": name,
        "databaseName": database,
        "collectionName": given("collectionName"),
        "apiId": given("apiId"),
        "user": user_id,
    };
    // Only the read itself is in the `try` of the Node.js backend.
    let read = async {
        let filter = generic::cast_filter(Model::InstanceApiSettings, &filter)?;
        app.find_one(collection::INSTANCE_API_SETTINGS, filter).await
    };
    let settings = read.await.map_err(|thrown| Thrown::Errors(super::errors_of(thrown)))?;
    Ok(Bson::Document(settings.map(|settings| Document::clone(&settings)).unwrap_or_default()))
}

/// `POST /api/sites/types/get-api-logs` (`getApiLogs`) : what the code of a request which is being tried printed.
pub(super) async fn api_logs(app: &App, request: &ApiRequest) -> Bson {
    let body = body_of(request);
    let key = crate::logs::key(&shown(body.get("requestId")));
    crate::kv::get(app, &key).await.map_or(Bson::Null, Bson::String)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|name| (*name).to_owned()).collect()
    }

    /// The keys a person deletes on the page of the Redis : the answers which are being made under them are not kept either,
    /// else the person finds the old ones there again.
    #[tokio::test]
    async fn the_answers_which_are_made_under_a_deleted_key_are_not_kept() {
        use crate::cache::{Kept, Looked};

        let Some(redis) = std::env::var("AM_TEST_REDIS").ok().filter(|redis| !redis.is_empty()) else { return };
        let (host, port) = redis.split_once(':').expect("host:port");
        let nodes = format!(r#"{{nodes: [{{port: {port}, host: "{host}", pass: ""}}]}}"#);
        let (app, _root) = crate::testing::app_with(&[("am__redisExternal", nodes.as_str())]).await;
        let of_account = format!("AM:temp:user:{}", uuid::Uuid::new_v4().simple());
        let table = format!("{of_account}:instance-api:shop:main:orders");
        let of_code = format!("{of_account}:key-of-code");
        let keys = [format!("{table}:h1"), format!("{of_account}:instance-api:shop:main:visits:h1")];
        let kept = async |key: &String| matches!(app.answers.look_up(key.clone(), false).await, Looked::Kept(_));
        let answer = Kept { body: "[]".to_owned(), status: Some(200), ..Kept::default() };
        for (deleted, wanted) in [
            (vec![], [true, true]),
            (vec![&keys[0]], [false, true]),
            (vec![&table], [false, true]),
            (vec![&of_account], [false, false]),
            (vec![&of_code], [true, true]),
        ] {
            app.answers.set(&of_code, "1", None).await.expect("written");
            let mut made = Vec::new();
            for key in &keys {
                let Looked::Nothing(making) = app.answers.look_up(key.clone(), false).await else {
                    panic!("nothing is kept under {key} yet");
                };
                made.push(making);
            }
            let request = ApiRequest { body: bson::bson!({ "data": deleted.clone() }), ..ApiRequest::default() };
            assert!(delete_redis_keys(&app, &request).await.is_ok());
            for (making, (key, wanted)) in made.iter().zip(keys.iter().zip(wanted)) {
                app.answers.put(making, &answer).await;
                assert_eq!(kept(key).await, wanted, "{key} after {deleted:?}");
            }
            let is_there = app.answers.listed(&of_code).await.is_some_and(|keys| !keys.is_empty());
            assert_eq!(is_there, !deleted.iter().any(|start| of_code.starts_with(start.as_str())), "{deleted:?}");
            app.answers.remove(&format!("{of_account}:*")).await;
        }
    }

    #[test]
    fn a_tree_is_made_as_get_tree_from_string_array_makes_it() {
        let tree = tree_of(&names(&["AM:temp:a", "AM:temp:b", "AM::x", "other", ":lead"]), ':');
        let expected = bson::bson!([
            { "text": "AM", "_id": "AM", "items": [
                { "text": "temp", "_id": "AM:temp", "items": [
                    { "text": "a", "_id": "AM:temp:a" },
                    { "text": "b", "_id": "AM:temp:b" },
                ] },
                { "text": "x", "_id": "AM:x" },
            ] },
            { "text": "other", "_id": "other" },
            { "text": "lead", "_id": "lead" },
        ]);
        assert_eq!(Bson::Array(tree), expected);
    }

    #[test]
    fn a_deep_name_makes_a_deep_tree_without_recursion() {
        let deep = vec!["k"; DEEPEST_TREE].join(":");
        let tree = tree_of(&[deep], ':');
        let mut depth = 0;
        let mut node = tree.first().and_then(Bson::as_document);
        while let Some(current) = node {
            depth += 1;
            node = current.get_array("items").ok().and_then(|items| items.first()).and_then(Bson::as_document);
        }
        assert_eq!(depth, DEEPEST_TREE);
        let mut out = Vec::new();
        am_value::json::write_bson(&mut out, &Bson::Array(tree));
        assert!(out.len() > DEEPEST_TREE * 20, "the deepest tree is written");
    }

    /// A kind of database this server has no driver of is refused in words when its connection is tried, as the save
    /// of an instance refuses it : nothing is tried, and no success is told.
    #[tokio::test]
    async fn a_kind_without_a_driver_is_refused_when_its_connection_is_tried() {
        let (app, _root) = crate::testing::app().await;
        for kind in ["CASSANDRA_DB", "SQLITE_DB", ""] {
            let request = ApiRequest {
                method: "POST".to_owned(),
                body: Bson::Document(doc! { "name": "tried", "type": kind, "connectionString": "common.x" }),
                ..ApiRequest::default()
            };
            let refused = test_instance(&app, &request, &Asker::everything()).await.expect_err("refused");
            let said = crate::sites::instances::errors_of(refused);
            assert_eq!(
                said.first().and_then(|error| error.get_str("message").ok()),
                Some("Please provide valid instance type from [MONGO_DB, MYSQL_DB, MARIA_DB, POSTGRE_SQL_DB]."),
                "{kind}"
            );
        }
        assert!(app.engines.loaded().is_empty(), "loaded : {:?}", app.engines.loaded());
    }
}
