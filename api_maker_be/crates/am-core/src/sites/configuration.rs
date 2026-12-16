//! The settings of the `am` block on the page Deployment settings of the root user : the values every server reads
//! from the main database when it starts ([`crate::configuration`]), kept with the other deployment settings. The
//! page reads them with the catalog of every setting and what each server says about them; checks a change on every
//! server before it is saved; saves it; exports it to a file whose secrets are sealed with a password, and reads such
//! a file back; restarts the servers.
//!
//! Like every page of the settings of the installation it is the root user's alone ([`super::settings::Name::of_root`]),
//! and its secrets travel as the other pages send them ([`super::for_the_panel`]).

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use bson::{Bson, Document, doc};
use serde_json::Value;

use am_settings::Configured;
use am_settings::catalog::{self, Kind};
use am_value::js::value::to_text;

use crate::app::App;
use crate::app::collection;
use crate::configuration::{self as stored, FIELD, HISTORY_KEPT, OPERATION};
use crate::consts::status;
use crate::error::Thrown;
use crate::request::ApiRequest;

/// What a file of exported settings says it is.
pub const EXPORT_FORMAT: &str = "api-maker-server-configuration";
/// The version of the layout of such a file.
const EXPORT_VERSION: i32 = 1;
/// What the secrets of such a file are sealed for : the additional data of the seal.
const SEAL_PURPOSE: &str = "api-maker server configuration secrets v1";
/// How a secret which changed is written in the history : never its value.
const HIDDEN: &str = "••••••";

/// A page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Name {
    /// `GET /api/sites/root-user-settings/server-configuration` : the catalog, the values saved, what every server says.
    Read,
    /// `POST /api/sites/root-user-settings/server-configuration/check` : a change checked on every server, not saved.
    Check,
    /// `PUT /api/sites/root-user-settings/server-configuration` : a change saved once every server can use it.
    Save,
    /// `POST /api/sites/root-user-settings/server-configuration/export` : the values saved, as a file.
    Export,
    /// `POST /api/sites/root-user-settings/server-configuration/import` : the values of such a file, for the page.
    Import,
    /// `POST /api/sites/root-user-settings/server-configuration/restart` : one server, or every one, starts again.
    Restart,
}

/// Does what a page asks, for the root user alone.
///
/// # Errors
///
/// `403` for everybody else, before anything is read; what the page refuses, with the status of a mistake of the
/// caller.
pub async fn handle(
    app: &Arc<App>,
    request: &ApiRequest,
    name: Name,
    person: Option<&Document>,
) -> Result<Bson, Thrown> {
    super::settings::only_root(app, person).await?;
    match name {
        Name::Read => read(app, request.secure).await,
        Name::Check => check(app, request).await,
        Name::Save => save(app, request, person).await,
        Name::Export => export(app, request).await,
        Name::Import => import(app, request),
        Name::Restart => restart(app, request),
    }
}

/// A refusal of the caller's mistake : `400` and what is wrong, one error each.
fn refused(messages: impl IntoIterator<Item = String>) -> Thrown {
    Thrown::Errors(
        messages.into_iter().map(|message| doc! { "message": message, "code": status::BAD_REQUEST }).collect(),
    )
}

/// The body of a request, `{}` when it has none.
fn body_of(request: &ApiRequest) -> Document {
    request.body.as_document().cloned().unwrap_or_default()
}

/// The values saved, and what the settings of the root user keep of them (`{ values, updatedAt, updatedBy, history }`).
async fn saved(app: &App) -> Result<(Configured, Option<Document>), Thrown> {
    let found = stored::stored(app).await.map_err(Thrown::exception)?;
    let values = found.as_ref().and_then(|found| found.get_array("values").ok()).map(Vec::as_slice).unwrap_or_default();
    let configured = stored::decode(values, &app.settings.am.pass_db_encrypt_decrypt).map_err(Thrown::exception)?;
    Ok((configured, found))
}

/// What every server which is there says, asked about `candidate` (values in their stored form).
async fn servers(app: &Arc<App>, candidate: Vec<Bson>) -> Vec<Bson> {
    let asked = doc! { "operationType": OPERATION, "candidate": candidate };
    crate::server_ops::on_every_server(app, &asked).await.into_iter().map(Bson::Document).collect()
}

/// The values as the page reads them : `[{ path, value }]`, a secret as it travels to the panel.
fn values_for_the_panel(app: &App, secure: bool, configured: &Configured) -> Result<Vec<Bson>, Thrown> {
    configured
        .values
        .iter()
        .map(|(path, value)| {
            let value = if stored::is_secret(path) {
                let plain = match value {
                    Value::String(text) => text.clone(),
                    other => other.to_string(),
                };
                if secure {
                    am_value::json5::from_json(value.clone())
                } else {
                    Bson::String(super::for_the_panel(app, false, &plain)?)
                }
            } else {
                am_value::json5::from_json(value.clone())
            };
            Ok(Bson::Document(doc! { "path": path, "value": value }))
        })
        .collect()
}

/// `GET` : the catalog, the values saved (`values`), who saved them and when, the history of the changes, and what
/// every server says about them (`servers`).
async fn read(app: &Arc<App>, secure: bool) -> Result<Bson, Thrown> {
    let (configured, found) = saved(app).await?;
    let candidate =
        stored::encode(&configured, &app.settings.am.pass_db_encrypt_decrypt, app.settings.am.sealed_secrets)
            .map_err(Thrown::exception)?;
    let servers = servers(app, candidate).await;
    let found = found.unwrap_or_default();
    let catalog = serde_json::to_value(catalog::catalog()).map_err(|error| Thrown::exception(error.to_string()))?;
    Ok(Bson::Document(doc! {
        "catalog": am_value::json5::from_json(catalog),
        "values": values_for_the_panel(app, secure, &configured)?,
        "updatedAt": found.get("updatedAt").cloned().unwrap_or(Bson::Null),
        "updatedBy": found.get("updatedBy").cloned().unwrap_or(Bson::Null),
        "history": found.get("history").cloned().unwrap_or_else(|| Bson::Array(Vec::new())),
        "servers": servers,
        "thisServer": &app.server.id,
    }))
}

/// The values of a request (`values : [{ path, value }]`, a secret as the panel sends it), each checked against the
/// catalog : the ones which can be kept, or what is wrong with each of the others. A `null` value is no value.
fn values_of(app: &App, secure: bool, values: Option<&Bson>) -> Result<Configured, Vec<String>> {
    let mut checked = BTreeMap::new();
    let mut problems = Vec::new();
    let Some(Bson::Array(values)) = values else {
        return Err(vec!["Please provide 'values' : a list of { path, value }.".to_owned()]);
    };
    for item in values {
        let Some(item) = item.as_document() else {
            problems.push("Every item of 'values' is a { path, value }.".to_owned());
            continue;
        };
        let path = item.get_str("path").unwrap_or_default();
        let Some(entry) = catalog::entry(path) else {
            problems.push(format!("'{path}' is no known setting."));
            continue;
        };
        let value = item.get("value").cloned().unwrap_or(Bson::Null);
        if matches!(value, Bson::Null | Bson::Undefined) {
            continue;
        }
        // A secret sent outside the encrypted channel of the panel is encrypted for the way.
        let value = match (&value, entry.secret && !secure) {
            (Bson::String(sent), true) => match super::from_the_panel(app, false, sent) {
                Some(plain) if entry.kind == Kind::RedisNodes => serde_json::from_str(&plain).unwrap_or(Value::Null),
                Some(plain) => Value::String(plain),
                None => {
                    problems.push(format!("'{path}' could not be read."));
                    continue;
                }
            },
            _ => stored::json_of(&value),
        };
        match entry.check(&value).and_then(|value| server_check(entry.kind, path, value)) {
            Ok(value) => {
                checked.insert(path.to_owned(), value);
            }
            Err(problem) => problems.push(problem),
        }
    }
    if problems.is_empty() { Ok(Configured { values: checked }) } else { Err(problems) }
}

/// The checks the catalog leaves to the server : a cron expression as the clocks of API Maker read it, a time zone
/// they know.
fn server_check(kind: Kind, path: &str, value: Value) -> Result<Value, String> {
    match (kind, &value) {
        (Kind::Cron, Value::String(expression)) if !crate::cron::CronTime::is_valid(expression) => Err(format!(
            "'{path}' is no cron expression of six fields (the first one being the seconds) : '{expression}'."
        )),
        (Kind::Timezone, Value::String(zone)) if !zone.is_empty() && crate::cron::Zone::of(zone).is_none() => {
            Err(format!("'{path}' is no time zone : '{zone}'."))
        }
        _ => Ok(value),
    }
}

/// The problems the servers said, each with the name of its server.
fn problems_of_servers(servers: &[Bson]) -> Vec<String> {
    servers
        .iter()
        .filter_map(Bson::as_document)
        .flat_map(|server| {
            let name =
                server.get_str("serverName").or_else(|_| server.get_str("serverId")).unwrap_or("a server").to_owned();
            let problems = server.get_array("problems").map(Vec::as_slice).unwrap_or_default();
            problems.iter().map(to_text).map(move |problem| format!("{name} : {problem}")).collect::<Vec<_>>()
        })
        .collect()
}

/// `POST check` : what a change would do on every server, saved or not. `{ problems, servers }`.
async fn check(app: &Arc<App>, request: &ApiRequest) -> Result<Bson, Thrown> {
    let body = body_of(request);
    let configured = match values_of(app, request.secure, body.get("values")) {
        Ok(configured) => configured,
        Err(problems) => return Ok(Bson::Document(doc! { "problems": problems, "servers": [] })),
    };
    let candidate =
        stored::encode(&configured, &app.settings.am.pass_db_encrypt_decrypt, app.settings.am.sealed_secrets)
            .map_err(Thrown::exception)?;
    let servers = servers(app, candidate).await;
    Ok(Bson::Document(doc! { "problems": problems_of_servers(&servers), "servers": servers }))
}

/// `PUT` : the values of the request become the values of the installation, once every server which is there can
/// use them. A change of the history says which settings changed, and how, but never the value of a secret. The
/// servers take the values when they start again. The answer is what `GET` answers.
async fn save(app: &Arc<App>, request: &ApiRequest, person: Option<&Document>) -> Result<Bson, Thrown> {
    let body = body_of(request);
    let configured = values_of(app, request.secure, body.get("values")).map_err(refused)?;
    let key = &app.settings.am.pass_db_encrypt_decrypt;
    let candidate =
        stored::encode(&configured, key, app.settings.am.sealed_secrets).map_err(|problem| refused([problem]))?;
    let servers = servers(app, candidate.clone()).await;
    let problems = problems_of_servers(&servers);
    if !problems.is_empty() {
        return Err(refused(
            problems.into_iter().map(|problem| format!("With these values a server could not start : {problem}")),
        ));
    }
    let (before, _) = saved(app).await?;
    let changes = changes(&before, &configured);
    let by = person.and_then(|person| person.get_str("email").ok()).unwrap_or("the installation").to_owned();
    let now = bson::DateTime::now();
    let mut update = doc! { "$set": { "values": candidate, "updatedAt": now, "updatedBy": &by } };
    if !changes.is_empty() {
        let entry = doc! { "at": now, "by": &by, "changes": changes.clone() };
        update.insert("$push", doc! { "history": { "$each": [entry], "$slice": -HISTORY_KEPT } });
    }
    // In the active settings of the root user, which are made when there are none.
    super::settings::ensure(app).await?;
    let settings = app.meta.database().collection::<Document>(collection::ROOT_USER_SETTINGS);
    let update = prefixed(update);
    settings.update_one(doc! { "active": true }, update).await.map_err(|error| Thrown::exception(error.to_string()))?;
    super::written(app, collection::ROOT_USER_SETTINGS).await;
    if !changes.is_empty() {
        let names: Vec<String> = changes
            .iter()
            .filter_map(|change| change.as_document().and_then(|change| change.get_str("path").ok()).map(str::to_owned))
            .collect();
        tracing::warn!(
            by = by.as_str(),
            changed = names.join(", "),
            "[SYS] 👉 The server configuration was changed from the admin panel : it applies when each server starts again."
        );
    }
    read(app, request.secure).await
}

/// An update of `{ values, updatedAt, updatedBy, history }` as an update of the settings of the root user : every path
/// under [`FIELD`].
fn prefixed(update: Document) -> Document {
    update
        .into_iter()
        .map(|(operator, fields)| {
            let fields = match fields {
                Bson::Document(fields) => {
                    Bson::Document(fields.into_iter().map(|(path, value)| (format!("{FIELD}.{path}"), value)).collect())
                }
                other => other,
            };
            (operator, fields)
        })
        .collect()
}

/// What changed from `before` to `after` : `{ path, before, after }` for each setting, a secret written [`HIDDEN`].
fn changes(before: &Configured, after: &Configured) -> Vec<Bson> {
    let paths: std::collections::BTreeSet<&String> = before.values.keys().chain(after.values.keys()).collect();
    paths
        .into_iter()
        .filter_map(|path| {
            let (was, is) = (before.values.get(path), after.values.get(path));
            if was == is {
                return None;
            }
            let shown = |value: Option<&Value>| match value {
                None => Bson::Null,
                Some(_) if stored::is_secret(path) => Bson::String(HIDDEN.to_owned()),
                Some(value) => am_value::json5::from_json(value.clone()),
            };
            Some(Bson::Document(doc! { "path": path, "before": shown(was), "after": shown(is) }))
        })
        .collect()
}

/// `POST export` : the values saved as a file. What is no secret is written as it is; the secrets are sealed with
/// the password of the request (PBKDF2-HMAC-SHA256, AES-256-GCM), which the file is read back with. `{ file }`.
async fn export(app: &Arc<App>, request: &ApiRequest) -> Result<Bson, Thrown> {
    let body = body_of(request);
    let password = body
        .get("password")
        .filter(|password| !matches!(password, Bson::Null | Bson::Undefined))
        .map(to_text)
        .unwrap_or_default();
    let password = if password.is_empty() || request.secure {
        password
    } else {
        super::from_the_panel(app, false, &password).unwrap_or_default()
    };
    let (configured, _) = saved(app).await?;
    let mut settings = serde_json::Map::new();
    let mut secrets = serde_json::Map::new();
    for (path, value) in &configured.values {
        if stored::is_secret(path) {
            secrets.insert(path.clone(), value.clone());
        } else {
            settings.insert(path.clone(), value.clone());
        }
    }
    let mut file = serde_json::json!({
        "format": EXPORT_FORMAT,
        "version": EXPORT_VERSION,
        "exportedAt": bson::DateTime::now().try_to_rfc3339_string().unwrap_or_default(),
        "apiMakerVersion": app.settings.am.version,
        "settings": settings,
    });
    if !secrets.is_empty() {
        if password.chars().count() < am_crypto::sealed::MIN_PASSWORD_CHARS {
            return Err(refused([format!(
                "The configuration has {} secret{} : a password of at least {} characters seals {} in the file.",
                secrets.len(),
                if secrets.len() == 1 { "" } else { "s" },
                am_crypto::sealed::MIN_PASSWORD_CHARS,
                if secrets.len() == 1 { "it" } else { "them" },
            )]));
        }
        let paths: Vec<String> = secrets.keys().cloned().collect();
        let plain = Value::Object(secrets).to_string();
        let sealed =
            tokio::task::spawn_blocking(move || am_crypto::sealed::seal(plain.as_bytes(), &password, SEAL_PURPOSE))
                .await
                .map_err(|error| Thrown::exception(error.to_string()))?
                .map_err(|error| refused([error.to_string()]))?;
        file["secrets"] = serde_json::json!({ "paths": paths, "sealed": sealed.to_json() });
    }
    Ok(Bson::Document(doc! { "file": am_value::json5::from_json(file) }))
}

/// `POST import` : the values of a file of exported settings (`file`), its secrets opened with `password`, for the
/// page to show as changes which are not saved. What is no setting this server can take is said, and left out :
/// `{ values, ignored }`.
fn import(app: &Arc<App>, request: &ApiRequest) -> Result<Bson, Thrown> {
    let body = body_of(request);
    let file = match body.get("file") {
        Some(Bson::String(text)) => {
            serde_json::from_str::<Value>(text).map_err(|error| refused([format!("The file is no JSON : {error}")]))?
        }
        Some(Bson::Document(file)) => stored::json_of(&Bson::Document(file.clone())),
        _ => return Err(refused(["Please provide 'file' : the exported server configuration.".to_owned()])),
    };
    if file.get("format").and_then(Value::as_str) != Some(EXPORT_FORMAT) {
        return Err(refused(["This file is no exported server configuration.".to_owned()]));
    }
    if file.get("version").and_then(Value::as_i64).is_none_or(|version| version > i64::from(EXPORT_VERSION)) {
        return Err(refused(["This file was exported by a newer version : this one can not read it.".to_owned()]));
    }
    let mut found: BTreeMap<String, Value> = BTreeMap::new();
    if let Some(Value::Object(settings)) = file.get("settings") {
        for (path, value) in settings {
            found.insert(path.clone(), value.clone());
        }
    }
    if let Some(secrets) = file.get("secrets").filter(|secrets| !secrets.is_null()) {
        let password = body
            .get("password")
            .filter(|password| !matches!(password, Bson::Null | Bson::Undefined))
            .map(to_text)
            .unwrap_or_default();
        let password = if password.is_empty() || request.secure {
            password
        } else {
            super::from_the_panel(app, false, &password).unwrap_or_default()
        };
        if password.is_empty() {
            return Err(refused([
                "The file has secrets : please provide the password it was exported with.".to_owned()
            ]));
        }
        let sealed = secrets
            .get("sealed")
            .ok_or_else(|| refused(["The secrets of the file are not readable.".to_owned()]))
            .and_then(|sealed| {
                am_crypto::sealed::Sealed::from_json(sealed, SEAL_PURPOSE).map_err(|error| refused([error.to_string()]))
            })?;
        let opened = am_crypto::sealed::open(&sealed, &password).map_err(|error| match error {
            am_crypto::sealed::SealError::WrongPassword => {
                refused(["This password does not open the secrets of the file.".to_owned()])
            }
            other => refused([other.to_string()]),
        })?;
        let Ok(Value::Object(secrets)) = serde_json::from_slice::<Value>(&opened) else {
            return Err(refused(["The secrets of the file are not readable.".to_owned()]));
        };
        found.extend(secrets);
    }
    let mut values = Vec::new();
    let mut ignored = Vec::new();
    for (path, value) in found {
        let Some(entry) = catalog::entry(&path) else {
            ignored.push(Bson::Document(doc! { "path": &path, "reason": "No setting of this version." }));
            continue;
        };
        if value.is_null() {
            continue;
        }
        match entry.check(&value).and_then(|value| server_check(entry.kind, &path, value)) {
            Ok(value) => {
                let shown = if entry.secret && !request.secure {
                    let plain = match &value {
                        Value::String(text) => text.clone(),
                        other => other.to_string(),
                    };
                    Bson::String(super::for_the_panel(app, false, &plain)?)
                } else {
                    am_value::json5::from_json(value)
                };
                values.push(Bson::Document(doc! { "path": &path, "value": shown }));
            }
            Err(reason) => ignored.push(Bson::Document(doc! { "path": &path, "reason": reason })),
        }
    }
    Ok(Bson::Document(doc! { "values": values, "ignored": ignored }))
}

/// `POST restart` : `{ server }` starts again, or every server when none is named, a second from now (the answer
/// leaves first). A server which starts again reads the server configuration as it is saved.
fn restart(app: &Arc<App>, request: &ApiRequest) -> Result<Bson, Thrown> {
    let body = body_of(request);
    let server = body
        .get("server")
        .filter(|server| !matches!(server, Bson::Null | Bson::Undefined))
        .map(to_text)
        .filter(|server| !server.is_empty());
    let (event, data) = match &server {
        Some(server) => ("RESTART_TARGETED_PROCESSES", serde_json::json!({ "targetServerId": server })),
        None => ("RESTART_ALL_PROCESSES", serde_json::json!({})),
    };
    tracing::warn!(
        server = server.as_deref().unwrap_or("ALL"),
        "[SYS] 👉 The page of the server configuration asked for a restart."
    );
    let state = Arc::clone(app);
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(1)).await;
        state.events.cluster_event(event, data).await;
    });
    Ok(Bson::Document(doc! { "restarting": server.map_or(Bson::String("ALL".to_owned()), Bson::String) }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(method: &str, body: Document) -> ApiRequest {
        ApiRequest { method: method.to_owned(), body: Bson::Document(body), secure: true, ..ApiRequest::default() }
    }

    fn values(pairs: &[(&str, Bson)]) -> Bson {
        Bson::Array(
            pairs.iter().map(|(path, value)| Bson::Document(doc! { "path": *path, "value": value.clone() })).collect(),
        )
    }

    fn messages(thrown: Thrown) -> Vec<String> {
        let Thrown::Errors(errors) = thrown else { panic!("{thrown:?}") };
        errors.iter().map(|error| error.get_str("message").unwrap_or_default().to_owned()).collect()
    }

    #[tokio::test]
    async fn the_values_of_a_change_are_checked_against_the_catalog() {
        let (app, _root) = crate::testing::app().await;
        let checked = values_of(
            &app,
            true,
            Some(&values(&[
                ("db.mongo.default_port", Bson::Int32(27018)),
                ("sandbox.sandboxReqTimeout", Bson::String("9000".to_owned())),
                ("cron_job_time_zone", Bson::Null),
            ])),
        );
        let checked = checked.expect("checked");
        assert_eq!(checked.values.get("db.mongo.default_port"), Some(&serde_json::json!(27018)));
        assert_eq!(checked.values.get("sandbox.sandboxReqTimeout"), Some(&serde_json::json!(9000)));
        assert!(!checked.values.contains_key("cron_job_time_zone"), "null is no value");
        let problems = values_of(
            &app,
            true,
            Some(&values(&[
                ("db.mongo.default_port", Bson::Int32(0)),
                ("processTitle", Bson::String("x".to_owned())),
                // A setting of each server is in its .env file.
                ("mongo_db_connection", Bson::String("mongodb://x/y".to_owned())),
                ("uploadedFileCleaningSchedulerCron", Bson::String("every night".to_owned())),
                ("cron_job_time_zone", Bson::String("Mars/Olympus".to_owned())),
            ])),
        )
        .expect_err("refused");
        assert_eq!(problems.len(), 5, "{problems:?}");
        assert!(problems.iter().any(|problem| problem.contains("Mars/Olympus")), "{problems:?}");
        assert!(
            values_of(&app, true, Some(&values(&[("cron_job_time_zone", Bson::String("Asia/Kolkata".to_owned()))])))
                .is_ok()
        );
        assert!(values_of(&app, true, None).is_err());
    }

    #[test]
    fn the_history_never_holds_a_secret() {
        let before = Configured {
            values: [
                ("passJWT".to_owned(), serde_json::json!("first-secret")),
                ("bodyLimit".to_owned(), serde_json::json!(5)),
            ]
            .into_iter()
            .collect(),
        };
        let after = Configured {
            values: [
                ("passJWT".to_owned(), serde_json::json!("second-secret")),
                ("compressThreshold".to_owned(), serde_json::json!(7)),
            ]
            .into_iter()
            .collect(),
        };
        let changed = changes(&before, &after);
        let text = am_value::json::to_string(&Bson::Array(changed.clone()));
        assert!(!text.contains("first-secret") && !text.contains("second-secret"), "{text}");
        assert_eq!(changed.len(), 3, "{text}");
        assert!(text.contains(HIDDEN));
        assert!(changes(&after, &after).is_empty());
    }

    #[tokio::test]
    async fn a_file_is_read_back_with_its_password_only() {
        let (app, _root) = crate::testing::app_with(&[("am__passDBEncryptDecrypt", crate::testing::DB_KEY)]).await;
        let secrets = serde_json::json!({ "passJWT": "jwt-secret", "redisInternal.nodes": [{ "host": "10.0.0.2", "port": 6390, "pass": "p" }] });
        let sealed =
            am_crypto::sealed::seal(secrets.to_string().as_bytes(), "a long password", SEAL_PURPOSE).expect("sealed");
        let file = serde_json::json!({
            "format": EXPORT_FORMAT, "version": 1,
            "settings": { "sandbox.sandboxReqTimeout": 9000, "processTitle": "x", "port": 0 },
            "secrets": { "paths": ["passJWT", "redisInternal.nodes"], "sealed": sealed.to_json() },
        });
        let ask = |password: &str| request("POST", doc! { "file": file.to_string(), "password": password });
        let read = import(&app, &ask("a long password")).expect("read");
        let read = read.as_document().expect("an answer");
        let paths: Vec<&str> = read
            .get_array("values")
            .expect("values")
            .iter()
            .filter_map(|value| value.as_document()?.get_str("path").ok())
            .collect();
        assert_eq!(paths, ["passJWT", "redisInternal.nodes", "sandbox.sandboxReqTimeout"]);
        let ignored: Vec<&str> = read
            .get_array("ignored")
            .expect("ignored")
            .iter()
            .filter_map(|value| value.as_document()?.get_str("path").ok())
            .collect();
        assert_eq!(ignored, ["port", "processTitle"]);
        assert_eq!(
            messages(import(&app, &ask("another password")).expect_err("refused")),
            ["This password does not open the secrets of the file."]
        );
        assert_eq!(
            messages(import(&app, &ask("")).expect_err("refused")),
            ["The file has secrets : please provide the password it was exported with."]
        );
        let other = request("POST", doc! { "file": r#"{"format":"something"}"# });
        assert_eq!(
            messages(import(&app, &other).expect_err("refused")),
            ["This file is no exported server configuration."]
        );
    }

    /// Saved, read, exported and imported against a real database : runs when `AM_TEST_MONGODB` and `AM_TEST_REDIS`
    /// name a scratch database and a Redis.
    #[tokio::test]
    async fn a_change_is_saved_exported_and_read_back() {
        let Some((app, _root)) = crate::testing::installation("server_configuration").await else { return };
        let root = crate::testing::person(&app, "ROOT", "root@example.com", "Root_123456789").await;
        // Nobody else reads or changes it.
        let admin = crate::testing::person(&app, "ADMIN", "admin@example.com", "Admin_123456789").await;
        assert_eq!(
            messages(handle(&app, &request("GET", doc! {}), Name::Read, Some(&admin)).await.expect_err("refused")),
            [super::super::settings::ONLY_ROOT]
        );
        let change = request(
            "PUT",
            doc! { "values": values(&[("sandbox.sandboxReqTimeout", Bson::Int32(9000)), ("passJWT", Bson::String("jwt-secret".to_owned()))]) },
        );
        let answer = handle(&app, &change, Name::Save, Some(&root)).await.expect("saved");
        let answer = answer.as_document().expect("an answer");
        assert_eq!(answer.get_str("updatedBy").ok(), Some("root@example.com"));
        let history = answer.get_array("history").expect("the history");
        assert_eq!(history.len(), 1);
        assert!(!am_value::json::to_string(&Bson::Array(history.clone())).contains("jwt-secret"));
        // The settings of the root user keep the secret encrypted, and the page of their other fields does not show it.
        let kept = crate::configuration::stored(&app).await.expect("read").expect("a document");
        assert!(!am_value::json::to_string(&Bson::Document(kept)).contains("jwt-secret"));
        let others = super::super::settings::handle(
            &app,
            &request("GET", doc! {}),
            super::super::settings::Name::Get,
            Some(&root),
        )
        .await
        .expect("read");
        assert!(others.as_document().is_some_and(|others| !others.contains_key(FIELD)), "{others}");
        // This server says what a restart would change.
        let this = answer
            .get_array("servers")
            .expect("the servers")
            .iter()
            .filter_map(Bson::as_document)
            .find(|server| server.get_str("serverId").ok() == Some(app.server.id.as_str()))
            .cloned()
            .expect("this server");
        let timeout = this
            .get_array("settings")
            .expect("its settings")
            .iter()
            .filter_map(Bson::as_document)
            .find(|row| row.get_str("path").ok() == Some("sandbox.sandboxReqTimeout"))
            .cloned()
            .expect("a row");
        assert_eq!(timeout.get_bool("pending").ok(), Some(true));
        // A change a server could not start with is not saved.
        let wrong = request(
            "PUT",
            doc! { "values": values(&[("sandbox.imageName.sandboxNode", Bson::String(" ".to_owned()))]) },
        );
        let problems = messages(handle(&app, &wrong, Name::Save, Some(&root)).await.expect_err("refused"));
        assert_eq!(problems, ["'sandbox.imageName.sandboxNode' can not be empty : leave it to its default instead."]);
        // A value the catalog takes and a server could not start with is refused by that server
        // (`configuration::tests`) : with these layers there is none, the catalog has the limits of the check.
        // Exported : a short password does not seal the secrets.
        let short = request("POST", doc! { "password": "short" });
        assert!(
            messages(handle(&app, &short, Name::Export, Some(&root)).await.expect_err("refused"))[0]
                .contains("at least 8 characters")
        );
        let exported =
            handle(&app, &request("POST", doc! { "password": "a long password" }), Name::Export, Some(&root))
                .await
                .expect("exported");
        let file =
            exported.as_document().and_then(|exported| exported.get_document("file").ok()).cloned().expect("a file");
        assert!(!am_value::json::to_string(&Bson::Document(file.clone())).contains("jwt-secret"));
        let read = handle(
            &app,
            &request("POST", doc! { "file": file, "password": "a long password" }),
            Name::Import,
            Some(&root),
        )
        .await
        .expect("imported");
        let read = read.as_document().and_then(|read| read.get_array("values").ok()).cloned().expect("values");
        assert!(
            read.iter().filter_map(Bson::as_document).any(|value| value.get_str("path").ok() == Some("passJWT")
                && value.get_str("value").ok() == Some("jwt-secret"))
        );
        crate::testing::drop_database(&app).await;
    }
}
