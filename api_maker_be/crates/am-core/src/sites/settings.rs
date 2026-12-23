//! The settings of the installation the root user keeps (`RootUserSettings.ts`, `RootUserSettingsMUtils`) : read,
//! checked, saved. And the check of a cron expression of the page of the schedulers
//! (`SchedulersMUtils.isCronExpressionValid`).
//!
//! The secrets of the settings are kept encrypted for the database, and travel encrypted for the way : they are
//! turned from one into the other in both directions. A check of the settings connects to the database of the
//! logs and to the Redis they name, and says what went wrong in the words of Node.js.
//!
//! The settings and their check are for the root user alone ([`Name::of_root`]) : they hold the
//! secrets of the whole installation, and what travels "encrypted for the way" is encrypted with a key every
//! browser of the panel has. An administrator or a developer is refused, whatever the page.

use std::sync::Arc;
use std::time::Duration;

use bson::{Bson, Document, doc};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

use am_value::js::value::{is_truthy, to_number, to_text};

use super::instances::js_error;
use crate::app::{App, collection};
use crate::error::Thrown;
use crate::request::ApiRequest;

/// A page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Name {
    /// `GET /api/sites/schedulers/cron/is-expression-valid?expr=` : whether a cron expression is one.
    CronIsValid,
    /// `GET /api/sites/root-user-settings/get-root-user-settings`
    Get,
    /// `PUT /api/sites/root-user-settings/set-root-user-settings`
    Set,
    /// `POST /api/sites/root-user-settings/verify-root-user-settings` : the settings checked, nothing saved.
    Verify,
    /// `POST /api/sites/schedulers/run-info` : when intervals run next, and when a scheduler ran.
    SchedulerRunInfo,
    /// `GET /api/sites/schedulers/running-on` : which server runs each scheduler of the account.
    SchedulersRunningOn,
}

impl Name {
    /// Whether the Node.js backend catches what the page throws and answers it as errors : what the others throw
    /// reaches the error handler of the server.
    #[must_use]
    pub fn catches(self) -> bool {
        matches!(self, Self::SchedulerRunInfo | Self::SchedulersRunningOn)
    }

    /// Whether the page is for the root user alone : the settings of the installation read, saved, checked (a check
    /// connects to the servers the body names).
    #[must_use]
    pub fn of_root(self) -> bool {
        matches!(self, Self::Get | Self::Set | Self::Verify)
    }
}

/// What a person who is not the root user is answered by the pages of the settings of the installation.
pub const ONLY_ROOT: &str = "Only the root user can read or change the root user settings.";

/// Whether what is known of a person (the claims of its token, or the person as it is kept) says it is the root
/// user.
fn is_root(person: &Document) -> bool {
    person.get_str("userType").ok() == Some("ROOT")
}

/// Lets the root user through, and the token the process was started with (`person` is `None`, it is the
/// installation itself). What a token says is as old as the token : the person as it is kept today decides, so a
/// person who was the root user and is not any more is refused too.
///
/// # Errors
///
/// `403` for everybody else, before anything is read, checked or written.
pub(crate) async fn only_root(app: &App, person: Option<&Document>) -> Result<(), Thrown> {
    let Some(person) = person else { return Ok(()) };
    if !is_root(person) {
        return Err(Thrown::forbidden(ONLY_ROOT));
    }
    let email = person.get("email").cloned().unwrap_or(Bson::Null);
    let kept = app.find_one(collection::USERS, doc! { "email": email, "active": true }).await?;
    if kept.as_deref().is_some_and(is_root) { Ok(()) } else { Err(Thrown::forbidden(ONLY_ROOT)) }
}

/// The secrets of the settings, encrypted for the database.
const SECRETS: [&str; 5] = [
    "logDatabaseConnectionString",
    "passJWTOfAPIUsers",
    "externalRedisSettingsJsonString",
    "universalLoginCaptcha",
    "rootUserCommunicationToken",
];

/// What a check of the settings says, each empty when all is well.
const MESSAGES: [&str; 3] =
    ["logDatabaseConnectionMessage", "externalRedisSettingsJsonMessage", "logRemoveSchedulerIntervalMessage"];

/// How long the expiry of the tokens of the panel is when the settings say nothing : 3 days.
const DEFAULT_TOKEN_SECONDS: i32 = 259_200;

/// Does what a page asks. The pages of the settings of the installation are for the root user alone.
///
/// # Errors
///
/// What the page answers as errors, or throws; `403` for a person who is not the root user on a page of the root
/// user.
#[am_boxed::boxed]
pub async fn handle(
    app: &Arc<App>,
    request: &ApiRequest,
    name: Name,
    person: Option<&Document>,
) -> Result<Bson, Thrown> {
    if name.of_root() {
        only_root(app, person).await?;
    }
    match name {
        Name::CronIsValid => Ok(cron_is_valid(request)),
        Name::Get => get(app, request.secure).await,
        Name::Set => set(app, request).await,
        Name::Verify => verify(app, &request.body, request.secure).await,
        Name::SchedulerRunInfo => super::schedulers::run_info(app, request, person).await,
        Name::SchedulersRunningOn => super::schedulers::running_on(app, person).await,
    }
}

/// `{ valid }` : whether the `cron` package takes the expression (`new CronJob(expr, …)`). What is no text is
/// none.
fn cron_is_valid(request: &ApiRequest) -> Bson {
    let expression = request.query.as_document().and_then(|query| query.get("expr"));
    let valid = matches!(expression, Some(Bson::String(expression)) if crate::cron::CronTime::is_valid(expression));
    Bson::Document(doc! { "valid": valid })
}

/// What JavaScript says of a value which has no properties : `null` or `undefined`.
fn nullish(value: &Bson) -> &'static str {
    if matches!(value, Bson::Null) { "null" } else { "undefined" }
}

/// The settings, with the secrets encrypted for the way (`getRootUserSettings`), as they are inside the encrypted
/// channel of the panel (`secure`). Settings which are not there are made first. The settings of the `am` block the
/// page keeps with them ([`crate::configuration::FIELD`]) are read and saved by their own pages
/// ([`super::configuration`]) : they are not in the answer.
async fn get(app: &App, secure: bool) -> Result<Bson, Thrown> {
    let mut found = app.find_one(collection::ROOT_USER_SETTINGS, doc! { "active": true }).await?;
    if found.is_none() {
        ensure(app).await?;
        found = app.find_one(collection::ROOT_USER_SETTINGS, doc! { "active": true }).await?;
    }
    let Some(found) = found else {
        return Err(js_error("TypeError", "Cannot read properties of null (reading 'logDatabaseConnectionString')"));
    };
    let mut settings = (*found).clone();
    settings.remove(crate::configuration::FIELD);
    for field in SECRETS {
        if settings.get(field).is_some_and(is_truthy) {
            for_the_way(app, secure, &mut settings, field);
        }
    }
    Ok(Bson::Document(settings))
}

/// A secret kept for the database, encrypted for the way (`decryptAndEncryptUserPassBeforeSendingToUser`), plain
/// inside the encrypted channel of the panel. What can not be read is sent as an empty text.
fn for_the_way(app: &App, secure: bool, settings: &mut Document, field: &str) {
    let stored = settings.get(field).map(to_text).unwrap_or_default();
    let plain = am_crypto::fixed_iv::decrypt(&stored, &app.settings.am.pass_db_encrypt_decrypt).unwrap_or_default();
    let sent = super::for_the_panel(app, secure, &plain).unwrap_or_default();
    settings.insert(field, sent);
}

/// A secret sent encrypted for the way (plain inside the encrypted channel of the panel), as its plain value
/// (`decryptAndSetPlainValueFromJWT`). What can not be read is no value.
fn from_the_way(app: &App, secure: bool, settings: &mut Document, field: &str) {
    let plain = match settings.get(field) {
        Some(Bson::String(sent)) => super::from_the_panel(app, secure, sent),
        _ => None,
    };
    match plain {
        Some(plain) => {
            settings.insert(field, plain);
        }
        None => {
            settings.remove(field);
        }
    }
}

/// The settings saved (`setRootUserSettings`) once their check finds nothing wrong : the secrets encrypted for the
/// database. Every process applies them a second later (`ROOT_SETTINGS_UPDATED`).
async fn set(app: &Arc<App>, request: &ApiRequest) -> Result<Bson, Thrown> {
    let mut body = request.body.clone();
    match &mut body {
        Bson::Null | Bson::Undefined => {
            return Err(Thrown::bad_request("Please provide the settings."));
        }
        // Saved by its own page, with its checks on every server.
        Bson::Document(body) => {
            body.remove(crate::configuration::FIELD);
        }
        _ => {}
    }
    let checked = verify(app, &body, request.secure).await?;
    if checked
        .as_document()
        .is_some_and(|checked| MESSAGES.iter().any(|message| checked.get(*message).is_some_and(is_truthy)))
    {
        return Err(Thrown::Errors(vec![
            doc! { "message": "Please provide valid settings.", "code": crate::consts::status::BAD_REQUEST },
        ]));
    }
    let set = match body {
        Bson::Document(mut body) => {
            for field in SECRETS {
                if body.get(field).is_some_and(is_truthy) {
                    super::hooks::simple::reencrypt_for_database(app, request.secure, &mut body, field);
                }
            }
            body
        }
        // The indexes of a list are no paths of the settings : nothing is set.
        _ => Document::new(),
    };
    let Some(mongoose) = am_models::model(collection::ROOT_USER_SETTINGS) else {
        return Err(Thrown::exception("The model of the settings of the root user is not known."));
    };
    let update = super::with_models(|context| am_models::update(&mongoose, &set, context))
        .map_err(|error| super::instances::thrown_as_is(super::generic::cast_error(&error)))?;
    let answer = if update.is_empty() {
        doc! { "acknowledged": false }
    } else {
        let settings = app.meta.database().collection::<Document>(collection::ROOT_USER_SETTINGS);
        let updated = settings.update_one(doc! { "active": true }, update).await.map_err(|error| refused(&error))?;
        let count = |count: u64| Bson::Int64(i64::try_from(count).unwrap_or(i64::MAX));
        doc! {
            "acknowledged": true,
            "modifiedCount": count(updated.modified_count),
            "upsertedId": updated.upserted_id.clone().unwrap_or(Bson::Null),
            "upsertedCount": i32::from(updated.upserted_id.is_some()),
            "matchedCount": count(updated.matched_count),
        }
    };
    super::written(app, collection::ROOT_USER_SETTINGS).await;
    let app = Arc::clone(app);
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(1)).await;
        app.events.cluster_event("ROOT_SETTINGS_UPDATED", serde_json::json!({})).await;
    });
    Ok(Bson::Document(answer))
}

/// What MongoDB refused, as the error of its driver : its message and its code (which the error handler of the
/// server takes for the status of the answer).
fn refused(error: &am_internal_db::Error) -> Thrown {
    let (code, message) = match error.code() {
        Some(code) => (Some(code), error.message()),
        None => (None, error.to_string()),
    };
    let mut exception = crate::error::Exception::new(message.clone());
    exception.stack = Some(format!("MongoServerError: {message}"));
    if let Some(code) = code {
        exception.fields.insert("code", code);
    }
    Thrown::Exception(Box::new(exception))
}

/// The settings checked (`verifyRootSettings`) : the database of the logs and the Redis they name are reached,
/// the cron expression of the removal of old logs is read. The answer is the settings with the secrets of the
/// way as their plain values, and what each check says. `secure` : the request came inside the encrypted channel of
/// the panel, its secrets are plain.
async fn verify(app: &App, body: &Bson, secure: bool) -> Result<Bson, Thrown> {
    let mut setting = match body {
        Bson::Document(body) => body.clone(),
        // A list has the messages as properties JSON does not write.
        Bson::Array(_) => return Ok(body.clone()),
        Bson::Null | Bson::Undefined => {
            return Err(js_error(
                "TypeError",
                format!("Cannot set properties of {} (setting 'logDatabaseConnectionMessage')", nullish(body)),
            ));
        }
        other => {
            let kind = match other {
                Bson::String(_) => "string",
                Bson::Boolean(_) => "boolean",
                _ => "number",
            };
            return Err(js_error(
                "TypeError",
                format!("Cannot create property 'logDatabaseConnectionMessage' on {kind} '{}'", to_text(other)),
            ));
        }
    };
    for message in MESSAGES {
        setting.insert(message, "");
    }
    for field in ["logDatabaseConnectionString", "passJWTOfAPIUsers", "externalRedisSettingsJsonString"] {
        if setting.get(field).is_some_and(is_truthy) {
            from_the_way(app, secure, &mut setting, field);
        }
    }
    if let Some(connection) =
        setting.get("logDatabaseConnectionString").filter(|connection| is_truthy(connection)).map(to_text)
        && let Err(message) = mongo_reachable(&connection, &app.settings.app_root).await
    {
        setting.insert("logDatabaseConnectionMessage", message);
    }
    if let Some(interval) = setting.get("logRemoveSchedulerInterval").filter(|interval| is_truthy(interval)) {
        let valid = matches!(interval, Bson::String(interval) if crate::cron::CronTime::is_valid(interval));
        if !valid {
            setting.insert(
                "logRemoveSchedulerIntervalMessage",
                "Please provide valid cron expression. It supports 6 items upto seconds.",
            );
        }
    }
    if let Some(redis) = setting.get("externalRedisSettingsJsonString").filter(|redis| is_truthy(redis)).map(to_text) {
        let reached = match am_value::json5::parse(&redis) {
            Ok(details) => redis_reachable(&details).await,
            Err(error) => Err(error.to_string()),
        };
        if let Err(message) = reached {
            setting.insert("externalRedisSettingsJsonMessage", message);
        }
    }
    Ok(Bson::Document(setting))
}

/// How long the driver of MongoDB looks for a server, as the Node.js backend sets it (`serverSelectionTimeoutMS`).
const MONGO_PATIENCE: Duration = Duration::from_secs(30);

/// Whether a MongoDB server can be reached with a connection string (`canConnectToConnectionString`) : what
/// went wrong, as the driver of Node.js says it where it can be said the same way.
async fn mongo_reachable(connection: &str, app_root: &std::path::Path) -> Result<(), String> {
    if connection.trim_start().starts_with("sqlite:") {
        return embedded_reachable(connection, app_root).await;
    }
    let connection = crate::engine::mongo::encode_password(connection);
    if !connection.starts_with("mongodb://") && !connection.starts_with("mongodb+srv://") {
        return Err(
            r#"Invalid scheme, expected connection string to start with "mongodb://" or "mongodb+srv://""#.to_owned()
        );
    }
    let mut options = mongodb::options::ClientOptions::parse(&connection).await.map_err(|error| driver_text(&error))?;
    options.server_selection_timeout = Some(MONGO_PATIENCE);
    options.connect_timeout = Some(MONGO_PATIENCE);
    options.max_pool_size = Some(1);
    let hosts = options.hosts.clone();
    let client = mongodb::Client::with_options(options).map_err(|error| driver_text(&error))?;
    let pinged = client.database("admin").run_command(doc! { "ping": 1 }).await;
    client.shutdown().immediate(true).await;
    let Err(error) = pinged else { return Ok(()) };
    if matches!(*error.kind, mongodb::error::ErrorKind::ServerSelection { .. })
        && let Some(mongodb::options::ServerAddress::Tcp { host, port }) = hosts.first()
        && let Err(failed) = crate::net::connect(host, port.unwrap_or(27017), MONGO_PATIENCE).await
    {
        return Err(failed.joined());
    }
    Err(driver_text(&error))
}

/// Whether an embedded store of the logs (`sqlite:data/api_maker_logs.db`) can be opened : its folder made, its file
/// made when it is not there (a setting names it), of a format this server reads. The folder of a relative path is the
/// one of this process (`--appRoot`).
async fn embedded_reachable(url: &str, app_root: &std::path::Path) -> Result<(), String> {
    let options = am_internal_db::StoreOptions {
        app_root: Some(app_root.to_path_buf()),
        create: true,
        readers: Some(1),
        ..am_internal_db::StoreOptions::default()
    };
    let store = am_internal_db::Store::open(url, &options).await.map_err(|error| error.to_string())?;
    let pinged = store.ping().await.map_err(|error| error.to_string());
    store.close().await;
    pinged
}

/// What the driver of MongoDB says, without the kind and the labels of the Rust driver.
fn driver_text(error: &mongodb::error::Error) -> String {
    use mongodb::error::ErrorKind;
    match &*error.kind {
        ErrorKind::Authentication { .. } => "Authentication failed.".to_owned(),
        ErrorKind::InvalidArgument { message, .. } | ErrorKind::ServerSelection { message, .. } => message.clone(),
        _ => error.to_string(),
    }
}

/// How long ioredis waits for a connection (`connectTimeout`).
const REDIS_PATIENCE: Duration = Duration::from_secs(10);

/// Whether the Redis of settings can be reached (`canConnectToRedis`) : a connection, then its password. Of
/// several nodes (a cluster), one has to answer.
async fn redis_reachable(details: &Bson) -> Result<(), String> {
    let nodes = match details {
        Bson::Null => return Err("Cannot read properties of null (reading 'nodes')".to_owned()),
        Bson::Document(details) => match details.get("nodes") {
            Some(Bson::Array(nodes)) => nodes.clone(),
            _ => Vec::new(),
        },
        _ => Vec::new(),
    };
    match nodes.as_slice() {
        [] => Err("Invalid details provided for redis connection.".to_owned()),
        [node] => redis_node(node).await,
        several => {
            for node in several {
                if redis_node(node).await.is_ok() {
                    return Ok(());
                }
            }
            Err("Failed to refresh slots cache.".to_owned())
        }
    }
}

/// One node of Redis : its host (`localhost` when none), its port (6379 when none), its password.
async fn redis_node(node: &Bson) -> Result<(), String> {
    let empty = Document::new();
    let node = node.as_document().unwrap_or(&empty);
    let host = node.get("host").filter(|host| is_truthy(host)).map_or_else(|| "localhost".to_owned(), to_text);
    let port = node
        .get("port")
        .filter(|port| is_truthy(port))
        .map(to_number)
        .filter(|port| port.fract() == 0.0 && (0.0..65536.0).contains(port));
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a port, in its range")]
    let port = port.map_or(6379, |port| port as u16);
    let stream = match crate::net::connect(&host, port, REDIS_PATIENCE).await {
        Ok(stream) => stream,
        Err(failed) if failed.errors.iter().all(|error| error.starts_with("connect ETIMEDOUT")) => {
            return Err("connect ETIMEDOUT".to_owned());
        }
        Err(failed) => return Err(failed.message()),
    };
    let Some(password) = node.get("pass").filter(|pass| is_truthy(pass)).map(to_text) else { return Ok(()) };
    let mut stream = BufReader::new(stream);
    let command = format!("*2\r\n$4\r\nAUTH\r\n${}\r\n{password}\r\n", password.len());
    let mut reply = String::new();
    let asked = async {
        stream.get_mut().write_all(command.as_bytes()).await?;
        stream.read_line(&mut reply).await
    };
    match tokio::time::timeout(REDIS_PATIENCE, asked).await {
        Ok(Ok(_)) => match reply.trim_end().strip_prefix('-') {
            Some(refused) => Err(refused.to_owned()),
            None => Ok(()),
        },
        Ok(Err(_)) => Err("Connection is closed.".to_owned()),
        Err(_) => Err("Command timed out".to_owned()),
    }
}

/// The lock the settings are made under when there are none, by one process of the installation at a time : two
/// servers of a new installation which start at the same moment would each make their own, each with a secret of its
/// own for the tokens of the API users. The one which waited finds the ones the other made.
const ROOT_SETTINGS_LOCK: &str = "AM:important:lock:root-settings";
/// How long it is held at most : what it guards is a read and a write.
const ROOT_SETTINGS_LOCK_HOLD: Duration = Duration::from_secs(10);

/// Makes the settings when there are none (`createEmptyRootUserSettingsIfNotExists`) : a new secret for the
/// tokens of the API users and the expiry of the tokens of the panel, by one process of the installation at a time
/// (the lock `AM:important:lock:root-settings`, asked for only then). Settings which lack one of them get it.
///
/// # Errors
///
/// When the database refuses.
#[am_boxed::boxed]
pub async fn ensure(app: &App) -> Result<(), Thrown> {
    let settings = app.meta.database().collection::<Document>(collection::ROOT_USER_SETTINGS);
    let found =
        settings.find_one(doc! { "active": true }).await.map_err(|error| Thrown::exception(error.to_string()))?;
    let secret = || app.encrypt_for_database(&secret_text()).unwrap_or_default();
    match found {
        None => {
            let made = make_first(app, &settings);
            crate::locks::holding(&app.events, ROOT_SETTINGS_LOCK, ROOT_SETTINGS_LOCK_HOLD, made).await?;
        }
        Some(found) => {
            let mut missing = Document::new();
            if !found.get("passJWTOfAPIUsers").is_some_and(is_truthy) {
                missing.insert("passJWTOfAPIUsers", secret());
            }
            if !found.get("jwtTokenExpiresInSeconds").is_some_and(is_truthy) {
                missing.insert("jwtTokenExpiresInSeconds", DEFAULT_TOKEN_SECONDS);
            }
            if missing.is_empty() {
                return Ok(());
            }
            let filter = doc! { "_id": found.get("_id").cloned().unwrap_or(Bson::Null) };
            settings
                .update_one(filter, doc! { "$set": missing })
                .await
                .map_err(|error| Thrown::exception(error.to_string()))?;
        }
    }
    super::written(app, collection::ROOT_USER_SETTINGS).await;
    Ok(())
}

/// The settings, when there are still none once this process holds [`ROOT_SETTINGS_LOCK`] : read again first, the
/// ones another server made meanwhile are kept.
async fn make_first(app: &App, settings: &am_internal_db::Collection<Document>) -> Result<(), Thrown> {
    let found =
        settings.find_one(doc! { "active": true }).await.map_err(|error| Thrown::exception(error.to_string()))?;
    if found.is_some() {
        return Ok(());
    }
    let Some(mongoose) = am_models::model(collection::ROOT_USER_SETTINGS) else { return Ok(()) };
    let secret = app.encrypt_for_database(&secret_text()).unwrap_or_default();
    let given = Bson::Document(
        doc! { "active": true, "passJWTOfAPIUsers": secret, "jwtTokenExpiresInSeconds": DEFAULT_TOKEN_SECONDS },
    );
    let made = super::with_models(|context| am_models::create(&mongoose, &given, context))
        .map_err(|error| super::generic::cast_error(&error))?;
    settings.insert_one(made).await.map_err(|error| Thrown::exception(error.to_string()))?;
    tracing::info!("Empty root user settings created.");
    Ok(())
}

/// Six groups of five letters or digits joined by `_` (`getRandomStringInPatternOf35`).
fn secret_text() -> String {
    (0..6).map(|_| super::random_text(5)).collect::<Vec<_>>().join("_")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_is_six_groups_of_five() {
        let secret = secret_text();
        assert_eq!(secret.len(), 35);
        let groups: Vec<&str> = secret.split('_').collect();
        assert_eq!(groups.len(), 6);
        assert!(groups.iter().all(|group| group.len() == 5 && group.bytes().all(|byte| byte.is_ascii_alphanumeric())));
        assert_ne!(secret, secret_text());
    }

    fn request(method: &str, body: Bson) -> ApiRequest {
        ApiRequest { method: method.to_owned(), body, ..ApiRequest::default() }
    }

    fn refusal(thrown: Thrown) -> (i32, String) {
        let Thrown::Errors(errors) = thrown else { panic!("{thrown:?}") };
        assert_eq!(errors.len(), 1);
        (errors[0].get_i32("code").expect("a code"), errors[0].get_str("message").expect("a message").to_owned())
    }

    #[test]
    fn the_pages_of_the_settings_of_the_installation_are_the_ones_of_the_root_user() {
        let of_root = [Name::Get, Name::Set, Name::Verify];
        let open = [Name::CronIsValid, Name::SchedulerRunInfo, Name::SchedulersRunningOn];
        assert!(of_root.iter().all(|name| name.of_root()));
        assert!(open.iter().all(|name| !name.of_root()));
        assert!(is_root(&doc! { "userType": "ROOT" }));
        for other in [
            doc! { "userType": "ADMIN" },
            doc! { "userType": "DEVELOPER" },
            doc! { "userType": "root" },
            doc! { "userType": 1 },
            doc! {},
        ] {
            assert!(!is_root(&other), "{other}");
        }
    }

    /// The application of these tests reaches no database : a refusal which came after a read would not come at all.
    #[tokio::test]
    async fn a_person_who_is_not_the_root_user_is_refused_before_anything_is_read_or_written() {
        let (app, _root) = crate::testing::app().await;
        let people = [
            doc! { "_id": "1", "email": "admin@example.com", "active": true, "userType": "ADMIN" },
            doc! { "_id": "2", "email": "dev@example.com", "active": true, "userType": "DEVELOPER" },
            doc! { "_id": "3", "email": "none@example.com", "active": true },
        ];
        let secrets = doc! { "passJWTOfAPIUsers": "x", "logDatabaseConnectionString": "mongodb://127.0.0.1:1/x", "toEmail": "a@b.c" };
        for person in &people {
            for (name, method) in [(Name::Get, "GET"), (Name::Set, "PUT"), (Name::Verify, "POST")] {
                let sent = request(method, Bson::Document(secrets.clone()));
                let refused = handle(&app, &sent, name, Some(person)).await.expect_err("refused");
                assert_eq!(refusal(refused), (403, ONLY_ROOT.to_owned()), "{name:?} as {person}");
            }
        }
        // What every person of the panel may ask stays open to them.
        let mut sent = request("GET", Bson::Undefined);
        sent.query = Bson::Document(doc! { "expr": "0 0 * * * *" });
        assert_eq!(
            handle(&app, &sent, Name::CronIsValid, Some(&people[0])).await.expect("answered"),
            Bson::Document(doc! { "valid": true })
        );
    }

    /// The token the process was started with is the installation itself : it is let through, as before.
    #[tokio::test]
    async fn the_token_of_the_process_is_let_through() {
        let (app, _root) = crate::testing::app().await;
        assert!(only_root(&app, None).await.is_ok());
        // A check of settings which name nothing connects to nothing : it answers, so the page was reached.
        let checked =
            handle(&app, &request("POST", Bson::Document(doc! {})), Name::Verify, None).await.expect("checked");
        assert_eq!(
            checked,
            Bson::Document(
                doc! { "logDatabaseConnectionMessage": "", "externalRedisSettingsJsonMessage": "", "logRemoveSchedulerIntervalMessage": "" }
            )
        );
    }

    /// What a token says is as old as the token : the person as it is kept decides. Runs when `AM_TEST_MONGODB`
    /// names a scratch database.
    #[tokio::test]
    async fn the_root_user_is_let_through_while_it_is_kept_as_the_root_user() {
        // A key of the length the installation asks for : the secret made on the first read is encrypted with it.
        let key = [("am__passDBEncryptDecrypt", "0123456789abcdef0123456789abcdef")];
        let Some((app, _root)) = crate::testing::app_on_store_with("settings_root", &key).await else { return };
        let people = app.meta.database().collection::<Document>(collection::USERS);
        let root = doc! { "email": "root@example.com", "active": true, "userType": "ROOT" };
        let admin = doc! { "email": "admin@example.com", "active": true, "userType": "ADMIN" };
        people.insert_many([root.clone(), admin.clone()]).await.expect("inserted");

        assert!(only_root(&app, Some(&root)).await.is_ok());
        let read = handle(&app, &request("GET", Bson::Undefined), Name::Get, Some(&root)).await.expect("the settings");
        let read = read.as_document().expect("the settings");
        assert_eq!(read.get_bool("active").ok(), Some(true));
        assert!(
            read.get_str("passJWTOfAPIUsers").is_ok_and(|secret| !secret.is_empty()),
            "made on the first read, encrypted for the way"
        );

        // A token which says "root" for a person who is kept as an administrator, who is gone, or who is not active.
        let forged = doc! { "email": "admin@example.com", "active": true, "userType": "ROOT" };
        let gone = doc! { "email": "nobody@example.com", "active": true, "userType": "ROOT" };
        for person in [&forged, &gone] {
            let refused =
                handle(&app, &request("GET", Bson::Undefined), Name::Get, Some(person)).await.expect_err("refused");
            assert_eq!(refusal(refused), (403, ONLY_ROOT.to_owned()), "{person}");
        }
        people
            .update_one(doc! { "email": "root@example.com" }, doc! { "$set": { "userType": "ADMIN" } })
            .await
            .expect("updated");
        app.meta.cache().invalidate(collection::USERS);
        assert_eq!(
            refusal(only_root(&app, Some(&root)).await.expect_err("refused")),
            (403, ONLY_ROOT.to_owned()),
            "not the root user any more"
        );
        // The administrator still reads nothing.
        let refused =
            handle(&app, &request("GET", Bson::Undefined), Name::Get, Some(&admin)).await.expect_err("refused");
        assert_eq!(refusal(refused), (403, ONLY_ROOT.to_owned()));
        crate::testing::drop_database(&app).await;
    }

    /// Two servers of a new installation which start at the same moment make the settings of the root user once : the
    /// second one waits while the first one makes them, then finds them made. (Each used to find none and make its
    /// own, each with a secret of its own for the tokens of the API users.)
    #[tokio::test]
    async fn a_server_which_waits_for_another_finds_the_root_settings_it_made() {
        let Some((app, _root)) = crate::testing::installation("root_settings_of_two_servers").await else { return };
        let settings = app.meta.database().collection::<Document>(collection::ROOT_USER_SETTINGS);
        // A new installation : no settings yet.
        settings.delete_many(doc! {}).await.expect("emptied");
        crate::sites::written(&app, collection::ROOT_USER_SETTINGS).await;
        // The first server holds the lock while it makes them.
        let held = crate::locks::take(&app.events, ROOT_SETTINGS_LOCK).await.expect("the lock");
        let (second, _folder) = crate::testing::another_server(&app, &[("uniqueServerId", "second")]).await;
        let waiting = tokio::spawn(async move { ensure(&second).await });
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert!(!waiting.is_finished(), "the second server waits for the first one");
        assert_eq!(settings.count_documents(doc! {}).await.expect("counted"), 0, "the second server made none");
        let secret = app.encrypt_for_database("the secret of the first server").expect("encrypted");
        let made = doc! { "active": true, "passJWTOfAPIUsers": secret.as_str(), "jwtTokenExpiresInSeconds": 3600 };
        settings.insert_one(made).await.expect("stored");
        crate::locks::release(&app.events, held).await;
        waiting.await.expect("the second server").expect("its settings");
        assert_eq!(settings.count_documents(doc! {}).await.expect("counted"), 1);
        let kept = settings.find_one(doc! {}).await.expect("read").expect("the settings");
        assert_eq!(kept.get_str("passJWTOfAPIUsers").ok(), Some(secret.as_str()), "the secret of the first server");
        crate::testing::drop_database(&app).await;
    }
}
