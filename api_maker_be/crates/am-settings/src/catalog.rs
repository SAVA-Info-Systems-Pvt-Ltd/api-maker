//! What every setting of the `am` block the root user can keep in the database is, for who changes it : its kind, its
//! default, its limits and what it does (`catalog.json`). The root user changes them on the page Deployment settings
//! of the admin panel, which is drawn from this catalog, and what is saved there is checked against it
//! ([`Entry::check`]). A few settings are not on the page ([`Entry::hidden`]) : they keep their default, or what the
//! `.env` file of each server says.
//!
//! The settings of each server (its port, its address, its main database, its secret of the encrypted values...) are
//! not in it : the `.env` file of each server has them, and a server reads them before it reaches its database.
//!
//! The catalog also names the variables of the `.env` file and of the environment API Maker reads besides the `am`
//! block ([`Variable`]) : the page shows them and what each server has, and does not change them. What can be set in
//! the environment of the process only (`AM_LOG`, `TZ`...) is not shown.

use std::sync::LazyLock;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The catalog, as `catalog.json` writes it.
static CATALOG: &str = include_str!("catalog.json");

/// Every setting, its groups, and the variables of the environment.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Catalog {
    /// The groups the settings are shown in, in their order.
    pub groups: Vec<Group>,
    /// The settings, in their order.
    pub settings: Vec<Entry>,
    /// The variables of the environment a server reads before its database.
    pub environment: Vec<Variable>,
}

/// A group of settings.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Group {
    /// The name the settings refer to.
    pub key: String,
    /// What the page calls it.
    pub label: String,
    /// The icon of Font Awesome of the page.
    pub icon: String,
    /// What its settings are about.
    pub description: String,
}

/// The kind of value of a setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    /// Any text.
    Text,
    /// The path of a file or a folder.
    Path,
    /// A whole number in [`Entry::min`]..=[`Entry::max`].
    Integer,
    /// A number in [`Entry::min`]..=[`Entry::max`].
    Number,
    /// `true` or `false`.
    Boolean,
    /// A secret text.
    Secret,
    /// A cron expression of six fields; the server checks it.
    Cron,
    /// The name of a time zone of the IANA database; the server checks it.
    Timezone,
    /// One of [`Entry::options`].
    Enum,
    /// The nodes of a Redis : `[{ host, port, pass }]`.
    RedisNodes,
    /// One text, or a list of texts.
    Audience,
}

/// A setting of the `am` block.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    /// Its path in the block : `sandbox.sandboxReqTimeout`.
    pub path: String,
    /// The [`Group::key`] it is shown in.
    pub group: String,
    /// What the page calls it.
    pub label: String,
    /// The kind of its value.
    #[serde(rename = "type")]
    pub kind: Kind,
    /// Its value when nothing sets it : the one of the built-in settings. `null` for none.
    pub default: Value,
    /// The default in words, when the value alone says too little (`0 : every core of the machine`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_text: Option<String>,
    /// The smallest number.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    /// The largest number.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    /// What the number counts : `seconds`, `bytes`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    /// The values of an [`Kind::Enum`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
    /// Whether its value is a secret : kept encrypted, never written in a log or a history, sealed with a password
    /// in an export.
    #[serde(default)]
    pub secret: bool,
    /// Whether an empty value is refused : the settings can not be used without one.
    #[serde(default)]
    pub required: bool,
    /// `server` : a value of each server more often than not (its .env file has it then, and wins); `installation` : one
    /// value for all.
    pub scope: String,
    /// `basic` or `advanced`.
    pub level: String,
    /// Not on the page : a setting people need not change (the Redis of API Maker, the name of the sandbox images...).
    /// The `.env` file of a server still sets it, and the catalog still checks a value of it (an exported file may
    /// name one).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
    /// What it does.
    pub description: String,
    /// What else there is to know.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
    /// Other names of the environment it is read from, besides `am__<path>`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
    /// A value to show where none is set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub example: Option<String>,
}

/// A variable of the environment, or an argument, API Maker reads besides the `am` block.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Variable {
    /// Its name : `AM_LOG`, `--appRoot`.
    pub name: String,
    /// What the page calls it.
    pub label: String,
    /// `env` : the .env file or the environment of the process.
    pub read_from: String,
    /// Its value when it is not set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<String>,
    /// The default in words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_text: Option<String>,
    /// A value to show.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub example: Option<String>,
    /// Whether its value is a secret : the page is told whether it is set, not what it is.
    #[serde(default)]
    pub secret: bool,
    /// Other names it is read from.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
    /// What it does.
    pub description: String,
}

/// The catalog.
///
/// # Panics
///
/// Never : `catalog.json` is read by the tests of this crate.
#[must_use]
#[expect(clippy::expect_used, reason = "the file is part of the program and its tests read it")]
pub fn catalog() -> &'static Catalog {
    static PARSED: LazyLock<Catalog> =
        LazyLock::new(|| serde_json::from_str(CATALOG).expect("catalog.json is a catalog"));
    &PARSED
}

/// The setting of a path.
#[must_use]
pub fn entry(path: &str) -> Option<&'static Entry> {
    catalog().settings.iter().find(|entry| entry.path == path)
}

impl Entry {
    /// The variable of the environment a value of the setting is read from : `am__sandbox__sandboxReqTimeout`.
    #[must_use]
    pub fn variable(&self) -> String {
        format!("am__{}", self.path.replace('.', "__"))
    }

    /// A value for the setting, as it is kept : the value itself when it is one of its kind, numbers read from
    /// their text. `null` is no value : the setting is left to the layers below.
    ///
    /// The checks of a cron expression and of a time zone are the server's : the server of API Maker has the
    /// parsers of both.
    ///
    /// # Errors
    ///
    /// What is wrong with the value, in words.
    pub fn check(&self, value: &Value) -> Result<Value, String> {
        let empty = match value {
            Value::String(text) => text.trim().is_empty(),
            Value::Array(items) => items.is_empty(),
            _ => false,
        };
        if self.required && empty {
            return Err(format!("'{}' can not be empty : leave it to its default instead.", self.path));
        }
        match self.kind {
            Kind::Text | Kind::Path | Kind::Secret | Kind::Cron | Kind::Timezone => {
                let Value::String(text) = value else { return Err(format!("'{}' must be a text.", self.path)) };
                if matches!(self.kind, Kind::Cron | Kind::Timezone)
                    && text.trim().is_empty()
                    && self.default.as_str().is_some_and(|default| !default.is_empty())
                {
                    return Err(format!("'{}' can not be empty.", self.path));
                }
                Ok(Value::String(if self.kind == Kind::Secret { text.clone() } else { text.trim().to_owned() }))
            }
            Kind::Integer | Kind::Number => {
                let number = match value {
                    Value::Number(number) => number.as_f64(),
                    Value::String(text) => text.trim().parse::<f64>().ok(),
                    _ => None,
                }
                .filter(|number| number.is_finite())
                .ok_or_else(|| format!("'{}' must be a number.", self.path))?;
                if self.kind == Kind::Integer && number.fract() != 0.0 {
                    return Err(format!("'{}' must be a whole number.", self.path));
                }
                if self.min.is_some_and(|min| number < min) || self.max.is_some_and(|max| number > max) {
                    return Err(format!(
                        "'{}' must be between {} and {}.",
                        self.path,
                        bound(self.min, "-∞"),
                        bound(self.max, "∞")
                    ));
                }
                #[expect(clippy::cast_possible_truncation, reason = "a whole number which was checked to be one")]
                let checked = if self.kind == Kind::Integer && number.abs() < 9_007_199_254_740_992.0 {
                    Value::from(number as i64)
                } else {
                    serde_json::Number::from_f64(number).map_or(Value::Null, Value::Number)
                };
                Ok(checked)
            }
            Kind::Boolean => match value {
                Value::Bool(flag) => Ok(Value::Bool(*flag)),
                _ => Err(format!("'{}' must be true or false.", self.path)),
            },
            Kind::Enum => match value {
                Value::String(text) if self.options.iter().any(|option| option == text) => Ok(value.clone()),
                _ => Err(format!("'{}' must be one of {}.", self.path, self.options.join(", "))),
            },
            Kind::Audience => match value {
                Value::String(text) if !text.trim().is_empty() => Ok(Value::String(text.trim().to_owned())),
                Value::Array(items) if !items.is_empty() => {
                    let texts: Option<Vec<Value>> = items
                        .iter()
                        .map(|item| {
                            item.as_str()
                                .map(str::trim)
                                .filter(|text| !text.is_empty())
                                .map(|text| Value::String(text.to_owned()))
                        })
                        .collect();
                    let texts = texts.ok_or_else(|| format!("'{}' must be a text or a list of texts.", self.path))?;
                    Ok(if texts.len() == 1 {
                        texts.into_iter().next().unwrap_or(Value::Null)
                    } else {
                        Value::Array(texts)
                    })
                }
                _ => Err(format!("'{}' must be a text or a list of texts.", self.path)),
            },
            Kind::RedisNodes => {
                let Value::Array(nodes) = value else {
                    return Err(format!("'{}' must be a list of nodes.", self.path));
                };
                let mut checked = Vec::with_capacity(nodes.len());
                for (at, node) in nodes.iter().enumerate() {
                    let place = format!("node {} of '{}'", at + 1, self.path);
                    let host = node.get("host").and_then(Value::as_str).map(str::trim).filter(|host| !host.is_empty());
                    let host = host.ok_or_else(|| format!("The {place} has no host."))?;
                    let port = match node.get("port") {
                        Some(Value::Number(port)) => port.as_u64(),
                        Some(Value::String(port)) => port.trim().parse::<u64>().ok(),
                        _ => None,
                    }
                    .filter(|port| (1..=65_535).contains(port))
                    .ok_or_else(|| format!("The {place} needs a port between 1 and 65535."))?;
                    let pass = match node.get("pass") {
                        None | Some(Value::Null) => String::new(),
                        Some(Value::String(pass)) => pass.clone(),
                        Some(_) => return Err(format!("The password of the {place} must be a text.")),
                    };
                    checked.push(serde_json::json!({ "host": host, "port": port, "pass": pass }));
                }
                Ok(Value::Array(checked))
            }
        }
    }
}

fn bound(limit: Option<f64>, none: &str) -> String {
    limit.map_or_else(
        || none.to_owned(),
        |limit| if limit.fract() == 0.0 { format!("{limit:.0}") } else { limit.to_string() },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_catalog_is_read_and_every_entry_is_in_a_group() {
        let catalog = catalog();
        assert!(catalog.settings.len() > 25, "{} settings", catalog.settings.len());
        for entry in &catalog.settings {
            assert!(
                catalog.groups.iter().any(|group| group.key == entry.group),
                "{} : group {}",
                entry.path,
                entry.group
            );
            assert!(matches!(entry.scope.as_str(), "server" | "installation"), "{}", entry.path);
            assert!(matches!(entry.level.as_str(), "basic" | "advanced"), "{}", entry.path);
            assert!(!entry.description.is_empty(), "{}", entry.path);
            assert_eq!(
                catalog.settings.iter().filter(|other| other.path == entry.path).count(),
                1,
                "{} twice",
                entry.path
            );
            if entry.kind == Kind::Enum {
                assert!(!entry.options.is_empty(), "{}", entry.path);
            }
            if matches!(entry.kind, Kind::Secret | Kind::RedisNodes) {
                assert!(entry.secret, "{} holds a secret", entry.path);
            }
        }
        // What can be set in the environment of the process only is not on the page.
        for variable in &catalog.environment {
            assert_eq!(variable.read_from, "env", "{}", variable.name);
        }
        assert_eq!(
            entry("sandbox.sandboxReqTimeout").map(Entry::variable).as_deref(),
            Some("am__sandbox__sandboxReqTimeout")
        );
        // The settings of each server are in its .env file, and what is not used any more is nowhere.
        for path in [
            "port",
            "BE_HOST_PORT",
            "BE_WS_HOST_PORT",
            "serverName",
            "logFilePath",
            "mongo_db_connection",
            "passDBEncryptDecrypt",
            "adminPanel.folder",
            "adminPanel.port",
            "sandbox.sandboxCountForAdmin",
            "cpuCount",
            "workerThreads",
            "processTitle",
            "docker.socketPath",
            "db.mongo.max_rows_return",
        ] {
            assert!(entry(path).is_none(), "{path}");
        }
        // The deployment settings have their own fields for these : the page shows each setting once.
        for path in [
            "logs.mongo_db_connection_logs",
            "logs.logRemoveSchedulerInterval",
            "logs.maxLogsCount",
            "jwtOptions.expiresIn",
            "redisExternal.nodes",
        ] {
            assert!(entry(path).is_none(), "{path}");
        }
        for name in
            ["AM_LOG", "TZ", "ACCESS_TOKEN", "RUST_BACKTRACE", "PGSSLMODE", "PGSSLNEGOTIATION", "envPath", "--envPath"]
        {
            assert!(catalog.environment.iter().all(|variable| variable.name != name), "{name}");
        }
        // Not on the page : their default, or the .env file of each server.
        let hidden: Vec<&str> =
            catalog.settings.iter().filter(|entry| entry.hidden).map(|entry| entry.path.as_str()).collect();
        assert_eq!(
            hidden,
            [
                "db.common.cleanPoolInMinutes",
                "db.mongo.admin_db_name",
                "db.mongo.default_first_collection_name",
                "db.mongo.default_port",
                "redisInternal.nodes",
                "sandbox.imageName.sandboxNode",
                "importDefaultUsers",
                "defaultCreation.apiUserPass",
            ]
        );
        // Every group the page draws has a setting to show.
        for group in &catalog.groups {
            assert!(
                catalog.settings.iter().any(|entry| entry.group == group.key && !entry.hidden),
                "{} shows nothing",
                group.key
            );
        }
    }

    /// The default of each setting is the one of the built-in settings, where they have one; where they have none,
    /// it is what the typed settings make of nothing.
    #[test]
    fn the_defaults_are_the_ones_of_the_built_in_settings() {
        let built_in: Value = serde_json::from_str(crate::DEFAULT_SETTINGS).expect("the built-in settings");
        let typed = serde_json::to_value(crate::AmSettings::default()).expect("the typed settings");
        for entry in &catalog().settings {
            let found = crate::overrides::get_path(&built_in, &entry.path);
            match found {
                Some(value) => assert_eq!(value, &entry.default, "{}", entry.path),
                None => {
                    let made = crate::overrides::get_path(&typed, &entry.path).cloned().unwrap_or(Value::Null);
                    assert_eq!(made, entry.default, "{} : not in the built-in settings", entry.path);
                }
            }
        }
    }

    #[test]
    fn values_are_checked_against_their_kind() {
        let check = |path: &str, value: Value| entry(path).expect("an entry").check(&value);
        assert_eq!(check("db.mongo.default_port", serde_json::json!(27018)), Ok(serde_json::json!(27018)));
        assert_eq!(
            check("db.mongo.default_port", serde_json::json!("27018")),
            Ok(serde_json::json!(27018)),
            "numbers from their text"
        );
        assert!(check("db.mongo.default_port", serde_json::json!(0)).is_err());
        assert!(check("db.mongo.default_port", serde_json::json!(70000)).is_err());
        assert!(check("db.mongo.default_port", serde_json::json!(80.5)).is_err());
        assert!(check("db.mongo.default_port", serde_json::json!(true)).is_err());
        assert_eq!(
            check("sandbox.removeSandboxInactiveSinceMinutes", serde_json::json!(0.5)),
            Ok(serde_json::json!(0.5))
        );
        assert_eq!(check("logs.enableLogs", serde_json::json!(false)), Ok(serde_json::json!(false)));
        assert!(check("logs.enableLogs", serde_json::json!("false")).is_err());
        // What the settings can not be used without is never empty.
        assert!(check("redisInternal.nodes", serde_json::json!([])).is_err());
        assert!(check("passJWT", serde_json::json!("")).is_err());
        assert!(check("sandbox.imageName.sandboxNode", serde_json::json!(" ")).is_err());
        assert_eq!(check("jwtOptions.algorithm", serde_json::json!("HS512")), Ok(serde_json::json!("HS512")));
        assert!(check("jwtOptions.algorithm", serde_json::json!("RS256")).is_err());
        assert_eq!(check("jwtOptions.audience", serde_json::json!(["a", " b "])), Ok(serde_json::json!(["a", "b"])));
        assert_eq!(check("jwtOptions.audience", serde_json::json!(["a"])), Ok(serde_json::json!("a")));
        assert_eq!(
            check("passJWT", serde_json::json!(" keep spaces ")),
            Ok(serde_json::json!(" keep spaces ")),
            "a secret is as it is"
        );
        assert!(check("uploadedFileCleaningSchedulerCron", serde_json::json!(" ")).is_err());
        assert_eq!(
            check("redisInternal.nodes", serde_json::json!([{ "host": " 127.0.0.1 ", "port": "6379" }])),
            Ok(serde_json::json!([{ "host": "127.0.0.1", "port": 6379, "pass": "" }]))
        );
        assert!(check("redisInternal.nodes", serde_json::json!([{ "host": "", "port": 6379 }])).is_err());
        assert!(check("redisInternal.nodes", serde_json::json!([{ "host": "x", "port": 0 }])).is_err());
        assert!(check("redisInternal.nodes", serde_json::json!({})).is_err());
    }
}
