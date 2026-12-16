//! The settings of the `am` block the root user keeps on the page Deployment settings : values every server of the
//! installation reads from the main database when it starts ([`am_settings::Configured`]), over its settings file and
//! under its `.env` file, its environment and its command line.
//!
//! They are kept with the other deployment settings, in the active document of the settings of the root user
//! (`am_root_user_settings`), under [`FIELD`] : the values by their paths, each secret encrypted with
//! `passDBEncryptDecrypt` (the secret every server of the installation has), who changed them last and a short
//! history of the changes, which names the secrets which changed and never their values. A setting the deployment
//! settings have a field of their own for (the database of the logs, the Redis of the cached answers, the lifetime
//! of the tokens...) is not one of them : the catalog does not have it.
//!
//! A server reads the document before it builds the rest of itself ([`read_at_start`]) : the number of its threads is
//! one of the values. Values with which its settings could not be used are left out, and the server says why
//! ([`am_settings::Settings::configured_refused`]). What a server is asked about the configuration
//! ([`OPERATION`], [`report`]) is where each of its values comes from, and what a restart would change with the values
//! saved, or with values which are not saved yet : so a change is checked on every server before it is saved.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use am_settings::catalog::{self, Kind};
use am_settings::{Configured, Settings};
use bson::{Bson, Document, doc};
use serde_json::Value;

use crate::app::App;

/// The field of the settings of the root user the values are kept under : `{ values, updatedAt, updatedBy, history }`.
pub const FIELD: &str = "serverConfiguration";
/// What one server asks another about the configuration (`operationType`, [`crate::server_ops`]).
pub const OPERATION: &str = "SHARE_SERVER_CONFIGURATION";
/// The changes the history keeps : the newest.
pub const HISTORY_KEPT: i32 = 50;
/// How long a server looks for the main database when it starts, as the driver of MongoDB does by default.
const START_PATIENCE: Duration = Duration::from_secs(30);

/// Why the settings of the root user could not be read when a server started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotRead {
    /// The main database could not be reached : the server can not start either way.
    Unreachable(String),
    /// The document was read and what it holds can not be used by this server : it starts without it.
    Unusable(String),
}

/// [`read_at_start`] from an embedded store : nothing when its file is not there yet (a new installation : the
/// server makes it). A store which moved is refused, with where its data went.
async fn read_embedded_at_start(url: &str, key: &str, app_root: &std::path::Path) -> Result<Configured, NotRead> {
    let unreachable = |error: &dyn std::fmt::Display| {
        NotRead::Unreachable(format!("unable to read the server configuration from the main database: {error}"))
    };
    match am_internal_db::url::parse(url, Some(app_root)).map_err(|error| unreachable(&error))? {
        am_internal_db::url::Target::Sqlite(am_internal_db::url::SqliteLocation::File(file)) if file.exists() => {}
        _ => return Ok(Configured::default()),
    }
    let options = am_internal_db::StoreOptions {
        app_root: Some(app_root.to_path_buf()),
        readers: Some(1),
        ..am_internal_db::StoreOptions::default()
    };
    let store = am_internal_db::Store::open(url, &options).await.map_err(|error| unreachable(&error))?;
    let found = store
        .collection::<Document>(crate::app::collection::ROOT_USER_SETTINGS)
        .find_one(doc! { "active": true })
        .projection(doc! { FIELD: 1 })
        .await;
    store.close().await;
    let found = found.map_err(|error| unreachable(&error))?;
    let kept = found.as_ref().and_then(|found| found.get_document(FIELD).ok());
    let values = kept.and_then(|kept| kept.get_array("values").ok()).map(Vec::as_slice).unwrap_or_default();
    decode(values, key).map_err(NotRead::Unusable)
}

/// Reads the settings of the root user from the main database, when a server starts : `connection` and `key` are
/// the connection string of that database and the secret of the encrypted values (`passDBEncryptDecrypt`), as the
/// other layers of the settings give them ([`am_settings::Layers::bootstrap`]).
///
/// # Errors
///
/// [`NotRead::Unreachable`] when the database can not be reached, [`NotRead::Unusable`] when a secret does not
/// decrypt with `key`.
pub async fn read_at_start(connection: &str, key: &str, app_root: &std::path::Path) -> Result<Configured, NotRead> {
    let unreachable = |error: &dyn std::fmt::Display| {
        NotRead::Unreachable(format!("unable to read the server configuration from the main database: {error}"))
    };
    if !connection.trim_start().starts_with("mongodb") {
        return read_embedded_at_start(connection, key, app_root).await;
    }
    let mut options = mongodb::options::ClientOptions::parse(connection).await.map_err(|error| unreachable(&error))?;
    options.server_selection_timeout = Some(START_PATIENCE);
    options.max_pool_size = Some(1);
    let client = mongodb::Client::with_options(options).map_err(|error| unreachable(&error))?;
    let read = async {
        let database =
            client.default_database().ok_or("the connection string of the main database names no database")?;
        let settings = database.collection::<Document>(crate::app::collection::ROOT_USER_SETTINGS);
        settings
            .find_one(doc! { "active": true })
            .projection(doc! { FIELD: 1 })
            .await
            .map_err(|error| error.to_string())
    };
    let found = read.await;
    client.shutdown().immediate(true).await;
    let found = found.map_err(|error| unreachable(&error))?;
    let kept = found.as_ref().and_then(|found| found.get_document(FIELD).ok());
    let values = kept.and_then(|kept| kept.get_array("values").ok()).map(Vec::as_slice).unwrap_or_default();
    decode(values, key).map_err(NotRead::Unusable)
}

/// The values as the database keeps them : `{ path, value }`, and `{ path, secret }` for a secret, encrypted with
/// `key` (a list of nodes of Redis as its JSON), sealed when `sealed` (the setting `sealedSecrets`).
///
/// # Errors
///
/// When a secret can not be encrypted with `key` (a key of another length than 32 characters, for the format of
/// the Node.js backend).
pub fn encode(configured: &Configured, key: &str, sealed: bool) -> Result<Vec<Bson>, String> {
    configured
        .values
        .iter()
        .map(|(path, value)| {
            if is_secret(path) {
                let text = match value {
                    Value::String(text) => text.clone(),
                    other => other.to_string(),
                };
                let encrypted = crate::app::encrypted_for_database(&text, key, sealed)
                    .map_err(|error| format!("'{path}' could not be encrypted with passDBEncryptDecrypt : {error}"))?;
                Ok(Bson::Document(doc! { "path": path, "secret": encrypted }))
            } else {
                Ok(Bson::Document(doc! { "path": path, "value": am_value::json5::from_json(value.clone()) }))
            }
        })
        .collect()
}

/// The values of their stored form ([`encode`]), the secrets decrypted with `key`.
///
/// # Errors
///
/// When a secret does not decrypt with `key` : it was saved by an installation with another `passDBEncryptDecrypt`.
pub fn decode(values: &[Bson], key: &str) -> Result<Configured, String> {
    let mut decoded = BTreeMap::new();
    for item in values.iter().filter_map(Bson::as_document) {
        let Ok(path) = item.get_str("path") else { continue };
        let value = if let Ok(secret) = item.get_str("secret") {
            let plain = am_crypto::fixed_iv::decrypt(secret, key).map_err(|_| {
                format!("'{path}' can not be decrypted : the passDBEncryptDecrypt of this server is not the one the server configuration was saved with.")
            })?;
            match catalog::entry(path).map(|entry| entry.kind) {
                Some(Kind::RedisNodes) => {
                    serde_json::from_str(&plain).map_err(|error| format!("'{path}' is no list of nodes : {error}"))?
                }
                _ => Value::String(plain),
            }
        } else {
            item.get("value").map_or(Value::Null, json_of)
        };
        decoded.insert(path.to_owned(), value);
    }
    Ok(Configured { values: decoded })
}

/// Whether the setting of a path is a secret.
#[must_use]
pub fn is_secret(path: &str) -> bool {
    catalog::entry(path).is_some_and(|entry| entry.secret)
}

/// A value of BSON as JSON.
#[must_use]
pub fn json_of(value: &Bson) -> Value {
    serde_json::from_str(&am_value::json::to_string(value)).unwrap_or(Value::Null)
}

/// What the settings of the root user keep of the values ([`FIELD`]), as it is now in the database. `None` when
/// nothing was ever saved.
///
/// # Errors
///
/// When the database refuses.
pub async fn stored(app: &App) -> Result<Option<Document>, String> {
    let collection = app.meta.database().collection::<Document>(crate::app::collection::ROOT_USER_SETTINGS);
    let found = collection
        .find_one(doc! { "active": true })
        .projection(doc! { FIELD: 1 })
        .await
        .map_err(|error| error.to_string())?;
    Ok(found.and_then(|found| found.get_document(FIELD).ok().cloned()))
}

/// What this server says about the configuration when it is asked ([`OPERATION`]) : `candidate`, the values of the
/// root user in their stored form, are the ones a restart would take (the ones saved, or the ones of a change which
/// is not saved yet).
pub async fn run_here(app: &Arc<App>, asked: &Document) -> Document {
    let key = &app.settings.am.pass_db_encrypt_decrypt;
    let candidate = match asked.get_array("candidate") {
        Ok(values) => Some(decode(values, key)),
        Err(_) => None,
    };
    let app = Arc::clone(app);
    tokio::task::spawn_blocking(move || report(&app, candidate))
        .await
        .unwrap_or_else(|_| doc! { "error": "The server could not say its configuration." })
}

/// What a server says about its configuration : who it is, where each of its values comes from, and, with a
/// `candidate`, what a restart would change, or why its settings could not be used with it.
#[must_use]
pub fn report(app: &App, candidate: Option<Result<Configured, String>>) -> Document {
    let settings = &app.settings;
    let server = &app.server;
    let running = serde_json::to_value(&settings.am).unwrap_or(Value::Null);
    let origins = settings.origins();

    let mut problems: Vec<String> = Vec::new();
    let next = match candidate {
        None => None,
        Some(Err(problem)) => {
            problems.push(problem);
            None
        }
        Some(Ok(configured)) => match settings.preview(Some(configured)) {
            Ok(next) => Some(next),
            Err(error) => {
                problems.extend(problems_of(&error));
                None
            }
        },
    };
    let next_values = next.as_ref().map(|next| serde_json::to_value(&next.am).unwrap_or(Value::Null));
    let next_origins = next.as_ref().map(Settings::origins);

    let mut rows = Vec::new();
    for entry in &catalog::catalog().settings {
        let value = path_of(&running, &entry.path);
        let mut row = doc! {
            "path": &entry.path,
            "origin": origins.of(&entry.path).name(),
            "set": is_set(&value),
        };
        if !entry.secret {
            row.insert("value", am_value::json5::from_json(value.clone()));
        }
        if let (Some(next_values), Some(next_origins)) = (&next_values, &next_origins) {
            let after = path_of(next_values, &entry.path);
            row.insert("pending", after != value);
            row.insert("nextOrigin", next_origins.of(&entry.path).name());
            if !entry.secret {
                row.insert("nextValue", am_value::json5::from_json(after));
            }
        }
        rows.push(Bson::Document(row));
    }

    doc! {
        "serverId": &server.id,
        "serverName": &server.name,
        "address": &server.address,
        "version": &server.version,
        "startedAt": server.started_at,
        "process": &server.process,
        "appRoot": settings.app_root.display().to_string(),
        "envPath": settings.env_path.as_ref().map_or(Bson::Null, |path| Bson::String(path.display().to_string())),
        "settingsPath": settings.layers.settings_path.as_ref().map_or(Bson::Null, |path| Bson::String(path.display().to_string())),
        "configuredCount": i64::try_from(settings.configured.values.len()).unwrap_or(i64::MAX),
        "refused": settings.configured_refused.iter().map(|problem| Bson::String(problem.clone())).collect::<Vec<_>>(),
        "checked": next.is_some(),
        "problems": problems.into_iter().map(Bson::String).collect::<Vec<_>>(),
        "settings": rows,
        "environment": environment_of(settings),
    }
}

/// The problems an error of the settings names, one per line.
#[must_use]
pub fn problems_of(error: &am_settings::Error) -> Vec<String> {
    match error {
        am_settings::Error::Invalid(problems) => problems.clone(),
        other => vec![other.to_string()],
    }
}

/// The value at a path, `null` when there is none.
fn path_of(root: &Value, path: &str) -> Value {
    path.split('.').try_fold(root, |current, segment| current.get(segment)).cloned().unwrap_or(Value::Null)
}

/// Whether a value says something : not `null`, not empty.
fn is_set(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::String(text) => !text.is_empty(),
        Value::Array(items) => !items.is_empty(),
        _ => true,
    }
}

/// The variables of the environment of the catalog, as this server has them : whether it has each, where from (its
/// `.env` file, its environment or its command line), and its value unless it is a secret.
fn environment_of(settings: &Settings) -> Vec<Bson> {
    catalog::catalog()
        .environment
        .iter()
        .map(|variable| {
            let names = std::iter::once(variable.name.as_str()).chain(variable.aliases.iter().map(String::as_str));
            let found = names.into_iter().find_map(|name| match name.strip_prefix("--") {
                Some(argument) => {
                    settings.args.get_string(argument).filter(|text| !text.is_empty()).map(|text| (text, "commandLine"))
                }
                None => settings.env.get(name).filter(|text| !text.is_empty()).map(|text| {
                    let from = if settings.layers.env_file.get(name) == Some(text) { "envFile" } else { "environment" };
                    (text.clone(), from)
                }),
            });
            let mut row = doc! { "name": &variable.name, "set": found.is_some() };
            if let Some((value, from)) = found {
                row.insert("from", from);
                if !variable.secret {
                    row.insert("value", value);
                }
            }
            Bson::Document(row)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "0123456789abcdef0123456789abcdef";

    fn configured(pairs: &[(&str, Value)]) -> Configured {
        Configured { values: pairs.iter().map(|(path, value)| ((*path).to_owned(), value.clone())).collect() }
    }

    #[test]
    fn the_secrets_are_kept_encrypted_and_read_back() {
        let values = configured(&[
            ("sandbox.sandboxReqTimeout", serde_json::json!(9000)),
            ("passJWT", serde_json::json!("jwt secret")),
            ("redisInternal.nodes", serde_json::json!([{ "host": "10.0.0.2", "port": 6390, "pass": "p" }])),
            ("dbTokenCache.maxEntries", serde_json::json!(100_000_000_000_000_u64)),
        ]);
        let stored = encode(&values, KEY, false).expect("encoded");
        let text = am_value::json::to_string(&Bson::Array(stored.clone()));
        assert!(!text.contains("jwt secret") && !text.contains("10.0.0.2"), "{text}");
        assert!(text.contains("9000"), "a value which is no secret is kept as it is");
        assert_eq!(decode(&stored, KEY).expect("decoded"), values);
        // Another secret of the encrypted values reads nothing.
        let refused = decode(&stored, "fedcba9876543210fedcba9876543210").expect_err("refused");
        assert!(refused.contains("passDBEncryptDecrypt"), "{refused}");
        // A key of the wrong length encrypts nothing.
        assert!(encode(&values, "short", false).is_err());

        // Sealed where the settings say so : read back by the same reader, and nothing of a secret shows either.
        let sealed = encode(&values, KEY, true).expect("encoded");
        let text = am_value::json::to_string(&Bson::Array(sealed.clone()));
        assert!(!text.contains("jwt secret") && !text.contains("10.0.0.2") && text.contains("\"v2:"), "{text}");
        assert_eq!(decode(&sealed, KEY).expect("decoded"), values);
        assert_ne!(sealed, stored);
        // A sealed secret which was changed in the database is refused, where the other format reads it as
        // something else or fails by chance.
        let changed: Vec<Bson> = sealed
            .iter()
            .map(|value| match value {
                Bson::Document(kept) if kept.get_str("path").ok() == Some("passJWT") => {
                    let mut kept = kept.clone();
                    let secret = kept.get_str("secret").expect("a secret").to_owned();
                    let swapped = if secret.ends_with('A') { "B" } else { "A" };
                    kept.insert("secret", format!("{}{swapped}", &secret[..secret.len() - 1]));
                    Bson::Document(kept)
                }
                other => other.clone(),
            })
            .collect();
        assert!(decode(&changed, KEY).expect_err("refused").contains("passDBEncryptDecrypt"));
        assert!(decode(&sealed, "fedcba9876543210fedcba9876543210").is_err());
    }

    #[tokio::test]
    async fn a_server_says_where_its_values_come_from_and_what_a_restart_would_change() {
        let (app, _root) =
            crate::testing::app_with(&[("am__passDBEncryptDecrypt", KEY), ("am__compressThreshold", "3")]).await;
        let candidate = configured(&[
            ("compressThreshold", serde_json::json!(2)),
            ("sandbox.sandboxReqTimeout", serde_json::json!(9000)),
            ("passJWT", serde_json::json!("another")),
            ("defaultCreation.apiUserPass", serde_json::json!("api-user-password")),
        ]);
        let asked = doc! { "candidate": encode(&candidate, KEY, false).expect("encoded") };
        let said = run_here(&app, &asked).await;
        assert_eq!(said.get_str("serverId").ok(), Some(app.server.id.as_str()));
        assert_eq!(said.get_bool("checked").ok(), Some(true));
        let row = |path: &str| {
            said.get_array("settings")
                .expect("the settings")
                .iter()
                .filter_map(Bson::as_document)
                .find(|row| row.get_str("path").ok() == Some(path))
                .cloned()
                .expect("a row")
        };
        let timeout = row("sandbox.sandboxReqTimeout");
        assert_eq!(
            (timeout.get_str("origin").ok(), timeout.get_bool("pending").ok(), timeout.get_str("nextOrigin").ok()),
            (Some("default"), Some(true), Some("configured"))
        );
        assert_eq!(timeout.get("nextValue"), Some(&Bson::Int32(9000)));
        // The environment wins : nothing changes there.
        let compress = row("compressThreshold");
        assert_eq!(
            (compress.get_str("origin").ok(), compress.get_bool("pending").ok(), compress.get_str("nextOrigin").ok()),
            (Some("environment"), Some(false), Some("environment"))
        );
        // A secret says whether it is set and whether it changes, never what it is.
        let secret = row("defaultCreation.apiUserPass");
        assert!(secret.get("value").is_none() && secret.get("nextValue").is_none(), "{secret}");
        assert_eq!((secret.get_bool("set").ok(), secret.get_bool("pending").ok()), (Some(false), Some(true)));
        // The environment names the secret of the tokens : the one of the root user is not taken there.
        let secret = row("passJWT");
        assert_eq!(
            (secret.get_bool("pending").ok(), secret.get_str("nextOrigin").ok()),
            (Some(false), Some("environment"))
        );

        // Values the settings can not be used with are said, and nothing is pending then.
        let too_short = configured(&[("uploadedFileRemoveOlderThanThisTimeInSeconds", serde_json::json!(10))]);
        let asked = doc! { "candidate": encode(&too_short, KEY, false).expect("encoded") };
        let said = run_here(&app, &asked).await;
        assert_eq!(said.get_bool("checked").ok(), Some(false));
        let problems = said.get_array("problems").expect("the problems");
        assert!(
            problems.iter().any(|problem| problem
                .as_str()
                .is_some_and(|problem| problem.contains("uploadedFileRemoveOlderThanThisTimeInSeconds"))),
            "{problems:?}"
        );
        // Asked about nothing to come, a server says what it runs with.
        let said = run_here(&app, &Document::new()).await;
        assert_eq!(said.get_bool("checked").ok(), Some(false));
        assert!(
            said.get_array("environment")
                .is_ok_and(|variables| variables.len() == catalog::catalog().environment.len())
        );
    }
}
