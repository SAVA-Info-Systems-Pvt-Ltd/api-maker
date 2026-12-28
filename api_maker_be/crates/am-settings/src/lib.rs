//! Settings of API Maker.
//!
//! The settings are one JSON object, the `am` block. Its values come from, lowest priority first :
//!
//! 1. the defaults built into the binary,
//! 2. the `am` object of a settings file (`--settingsPath=<file>`, else `package.json` of the application root),
//! 3. the settings the root user keeps in the database of the installation ([`Configured`] : the page Deployment
//!    settings of the admin panel),
//! 4. the `.env` file (`--envPath=<file>`, an argument of the command line only, else `.env` of the application root),
//! 5. the environment of the process,
//! 6. the command line.
//!
//! Environment variables and arguments address a setting by its path, see [`overrides`](self). The names and the
//! lookup rules are the ones of the Node.js backend, so an existing `.env` file or start script configures this
//! backend the same way.
//!
//! The third layer is read from the database, so a server needs the others first : [`Layers::bootstrap`] says where
//! the database is, then [`Settings::assemble`] makes the settings with what it holds. What a server was started
//! with is kept ([`Settings::layers`]) : the same settings with other values of the root user are worked out
//! without reading a file again ([`Settings::preview`]), and so is the layer each value comes from ([`Origins`]).

mod args;
pub mod catalog;
mod env_file;
pub use env_file::names_with_escaped_quotes;
mod model;
mod overrides;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{Map, Value};

pub use crate::args::Args;
pub use crate::catalog::{Catalog, Entry, Kind, catalog};
pub use crate::model::{
    AmSettings, DEFAULT_STORE, Db, DbCommon, DbMongo, DbTokenCache, DefaultCreation, ImageName, JwtOptions, Logs,
    Redis, RedisNode, Sandbox,
};
pub use crate::overrides::EnvMap;

/// The settings built into the binary.
static DEFAULT_SETTINGS: &str = include_str!("default-settings.json");

/// Placeholder of `BE_HOST_PORT` for "the address of this machine".
const IP_ADDRESS_PLACEHOLDER: &str = "__ip_address__";

/// The processors of the machine, 1 when they can not be counted : the threads of the process, and the most runners
/// of a runtime one sandbox opens.
#[must_use]
pub fn machine_cores() -> usize {
    std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get)
}

/// Why the settings could not be loaded.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A file named on the command line or found on disk could not be read.
    #[error("unable to read '{path}': {source}")]
    Read {
        /// The file.
        path: PathBuf,
        /// What the operating system said.
        source: std::io::Error,
    },
    /// The settings file is not a JSON object.
    #[error("invalid settings file '{path}': {message}")]
    InvalidSettingsFile {
        /// The file.
        path: PathBuf,
        /// What is wrong with it.
        message: String,
    },
    /// The value of one environment variable or argument could not be read as JSON5.
    #[error("invalid value of setting '{name}': {message}")]
    InvalidSettingValue {
        /// The variable, in its `am__` spelling.
        name: String,
        /// What is wrong with it.
        message: String,
    },
    /// The settings were read, and one or more of them can not be used.
    #[error("invalid settings:\n{}", .0.iter().map(|problem| format!("  - {problem}")).collect::<Vec<_>>().join("\n"))]
    Invalid(Vec<String>),
}

/// What the process does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RunMode {
    /// Serves the APIs.
    #[default]
    ApiMaker,
    /// Runs user code for an API Maker server, inside a container.
    Sandbox,
}

/// Who this process is among the servers of one installation : a server runs one process of API Maker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessIdentity {
    /// Id of the server, as the settings name it (`uniqueServerId`) : empty when they do not, the server is known
    /// by the name of its machine and its port then (`am_core::servers::Server::this`).
    pub unique_server_id: String,
    /// Id of this run of the process : `uniqueProcessId` of the environment, else one made up at start.
    pub unique_process_id: String,
}

/// Addresses the backend is reached at from the inside.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct InternalHosts {
    /// `BE_HOST_PORT` with this machine's address filled in : `http://127.0.0.1:48246`.
    pub be_protocol_host_port: String,
    /// How code of the users reaches the backend : `127.0.0.1` on the server, `host.docker.internal` in a sandbox.
    pub be_protocol_host_port_sandbox: String,
    /// The host alone.
    pub be_host: String,
}

/// What [`Settings::load`] reads from.
#[derive(Debug, Clone)]
pub struct LoadOptions {
    /// Folder the backend runs in : where `.env`, `package.json`, uploads and temporary files are.
    pub app_root: PathBuf,
    /// Arguments of the process, without the program name.
    pub args: Vec<String>,
    /// Environment of the process.
    pub process_env: EnvMap,
    /// What the process does.
    pub run_mode: RunMode,
}

/// Everything the process is configured with.
#[derive(Debug, Clone)]
pub struct Settings {
    /// The `am` block, typed.
    pub am: AmSettings,
    /// The `am` block as it was merged, including settings this version does not know.
    pub raw: Value,
    /// Arguments of the process.
    pub args: Args,
    /// The `.env` file with the environment of the process on top.
    pub env: EnvMap,
    /// A value of the `authorization` header which is accepted without a token check (`--ACCESS_TOKEN` of the command
    /// line, nothing else). Empty means none. For the API test sheets and development only.
    pub access_token: String,
    /// Folder the backend runs in.
    pub app_root: PathBuf,
    /// The `.env` file which was read, when there was one.
    pub env_path: Option<PathBuf>,
    /// Who this process is.
    pub identity: ProcessIdentity,
    /// Addresses the backend is reached at from the inside.
    pub internal: InternalHosts,
    /// What the process does.
    pub run_mode: RunMode,
    /// What the settings were made of : every layer but the one of the root user.
    pub layers: Arc<Layers>,
    /// The settings of the root user the process runs with (none when it was started without them).
    pub configured: Configured,
    /// Why the settings of the root user were left out when the process started : with them the settings could not
    /// be used. Empty when they were taken, or when there were none.
    pub configured_refused: Vec<String>,
}

/// The settings the root user keeps in the database of the installation : one layer of the settings, over the
/// settings file and under the `.env` file, the environment and the command line (the page Deployment settings of
/// the admin panel). Every server of the installation reads the same layer when it starts.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Configured {
    /// The values by their paths in the `am` block (`sandbox.sandboxReqTimeout`), plain : the secrets decrypted.
    pub values: BTreeMap<String, Value>,
}

impl Configured {
    /// Whether nothing is set.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

    /// The values a server takes : the paths of the catalog. What the database holds besides is not read : a setting
    /// of each server (its `.env` file has it), or one this version does not know.
    fn taken(&self) -> impl Iterator<Item = (&String, &Value)> {
        self.values.iter().filter(|(path, value)| !value.is_null() && catalog::entry(path).is_some())
    }
}

/// What the settings of a process are made of, but the layer of the root user : what was read from the files, the
/// environment and the command line when it started.
#[derive(Debug, Clone)]
pub struct Layers {
    /// Folder the backend runs in.
    pub app_root: PathBuf,
    /// Arguments of the process.
    pub args: Args,
    /// The `.env` file alone.
    pub env_file: EnvMap,
    /// The environment of the process alone.
    pub process_env: EnvMap,
    /// The `.env` file with the environment of the process on top.
    pub env: EnvMap,
    /// The `.env` file which was read, when there was one.
    pub env_path: Option<PathBuf>,
    /// The settings file which was read, when there was one.
    pub settings_path: Option<PathBuf>,
    /// The `am` object of the settings file alone, `null` without one.
    file_block: Value,
    /// The built-in settings with the `am` object of the settings file merged over them.
    with_file: Value,
    /// The version the settings file says.
    package_version: Option<String>,
    /// What the process does.
    pub run_mode: RunMode,
}

/// The layer a value of the settings comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// Nothing sets it : the default built into API Maker.
    Default,
    /// The settings file (`package.json`, or `--settingsPath`).
    File,
    /// The settings of the root user.
    Configured,
    /// The `.env` file.
    EnvFile,
    /// The environment of the process.
    Environment,
    /// The command line.
    CommandLine,
}

impl Origin {
    /// The name of the layer, as the admin panel reads it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::File => "file",
            Self::Configured => "configured",
            Self::EnvFile => "envFile",
            Self::Environment => "environment",
            Self::CommandLine => "commandLine",
        }
    }
}

/// What tells which layer a value comes from ([`Origins::of`]) : the layers of a process and the settings of the
/// root user it runs with.
#[derive(Debug, Clone, Copy)]
pub struct Origins<'a> {
    layers: &'a Layers,
    configured: Option<&'a Configured>,
}

impl Origins<'_> {
    /// The layer the value of a path comes from : the highest one which names it, or one of the objects it is in
    /// (`am__redisInternal={…}` names `redisInternal.nodes`). A layer which names a setting with its default value
    /// is where the value comes from all the same.
    #[must_use]
    pub fn of(&self, path: &str) -> Origin {
        let layers = self.layers;
        let names =
            |key: &str| path_of_name(key).is_some_and(|named| path == named || path.starts_with(&format!("{named}.")));
        if layers.args.names().any(|key| names(key) && layers.args.get(key).is_some_and(overrides::is_truthy)) {
            return Origin::CommandLine;
        }
        let in_env = |env: &EnvMap| env.iter().any(|(key, value)| !value.is_empty() && names(key));
        if in_env(&layers.process_env) {
            return Origin::Environment;
        }
        if in_env(&layers.env_file) {
            return Origin::EnvFile;
        }
        if self.configured.is_some_and(|configured| configured.taken().any(|(set, _)| set == path)) {
            return Origin::Configured;
        }
        let mut ancestors = path.split('.').scan(String::new(), |so_far, segment| {
            if !so_far.is_empty() {
                so_far.push('.');
            }
            so_far.push_str(segment);
            Some(so_far.clone())
        });
        if ancestors.any(|ancestor| overrides::get_path(&layers.file_block, &ancestor).is_some()) {
            return Origin::File;
        }
        Origin::Default
    }
}

/// The path of the setting a variable or an argument names : `am__logs__maxLogsCount` and `am.logs.maxLogsCount`
/// name `logs.maxLogsCount`, and the few names read without the prefix name themselves. `None` for a name which
/// names no setting.
fn path_of_name(key: &str) -> Option<String> {
    if key.starts_with("am.") || key.starts_with("am__") {
        return Some(key.replacen("am.", "", 1).replacen("am__", "", 1).replace("__", "."));
    }
    overrides::BARE_NAMES.contains(&key).then(|| key.to_owned())
}

impl Layers {
    /// Reads the `.env` file and the settings file, and takes the environment and the arguments of the process.
    ///
    /// # Errors
    ///
    /// When a file named on the command line is missing, or a file can not be read or parsed.
    pub fn read(options: LoadOptions) -> Result<Self, Error> {
        let LoadOptions { app_root, args, process_env, run_mode } = options;
        let args = Args::parse(args);
        let (env_path, env_file, env) = read_env(&app_root, &args, process_env.clone())?;
        let (file_block, with_file, package_version, settings_path) = read_am_block(&app_root, &args)?;
        Ok(Self {
            app_root,
            args,
            env_file,
            process_env,
            env,
            env_path,
            settings_path,
            file_block,
            with_file,
            package_version,
            run_mode,
        })
    }

    /// The layers of an agent : the block of its server, as that server merged it, is all there is.
    fn of_agent(raw: Value, app_root: PathBuf, env: EnvMap) -> Self {
        Self {
            app_root,
            args: Args::default(),
            env_file: EnvMap::new(),
            process_env: env.clone(),
            env,
            env_path: None,
            settings_path: None,
            file_block: raw.clone(),
            with_file: raw,
            package_version: None,
            run_mode: RunMode::Sandbox,
        }
    }

    /// The `am` block of these layers with `configured`, before the values encrypted with RSA are read and the
    /// values the process works out are set.
    fn block(&self, configured: Option<&Configured>) -> Result<Value, Error> {
        let mut raw = self.with_file.clone();
        if let Some(configured) = configured {
            for (path, value) in configured.taken() {
                overrides::set_path(&mut raw, path, value.clone());
            }
        }
        overrides::apply(&mut raw, &self.env, &self.args)?;
        Ok(raw)
    }

    /// What a server needs to read the settings of the root user : the connection string of the main database and
    /// the secret of the encrypted values, as the other layers give them. `None` when one of them is missing : the
    /// settings can not be used then, whatever the root user set.
    #[must_use]
    pub fn bootstrap(&self) -> Option<(String, String)> {
        let mut raw = self.block(None).ok()?;
        decrypt_encrypted_values(&mut raw).ok()?;
        let text = |path: &str| {
            overrides::get_path(&raw, path).and_then(Value::as_str).filter(|text| !text.is_empty()).map(str::to_owned)
        };
        let store =
            text("dataStore").or_else(|| text("mongo_db_connection")).unwrap_or_else(|| DEFAULT_STORE.to_owned());
        Some((store, text("passDBEncryptDecrypt")?))
    }

    /// The layer each value of the settings comes from, with `configured` as the settings of the root user.
    #[must_use]
    pub fn origins<'a>(&'a self, configured: Option<&'a Configured>) -> Origins<'a> {
        Origins { layers: self, configured }
    }
}

impl Settings {
    /// Loads and checks the settings, without the settings of the root user.
    ///
    /// # Errors
    ///
    /// When a file can not be read or parsed, when a value has the wrong type, and when a required setting
    /// (database connection, secrets, Redis) is missing.
    pub fn load(options: LoadOptions) -> Result<Self, Error> {
        Self::assemble(Arc::new(Layers::read(options)?), None)
    }

    /// The settings of `layers` with the settings of the root user, checked.
    ///
    /// # Errors
    ///
    /// When a value has the wrong type, and when a required setting (database connection, secrets, Redis) is missing.
    pub fn assemble(layers: Arc<Layers>, configured: Option<Configured>) -> Result<Self, Error> {
        let mut raw = layers.block(configured.as_ref())?;
        decrypt_encrypted_values(&mut raw)?;

        if !is_present(raw.get("version")) {
            let version = layers.package_version.clone().unwrap_or_else(|| am_version::version().to_owned());
            overrides::set_path(&mut raw, "version", Value::String(version));
        }

        let am = typed(&raw)?;
        let env = layers.env.clone();
        let args = layers.args.clone();
        let access_token = args.get_string("ACCESS_TOKEN").unwrap_or_default();
        let identity = ProcessIdentity {
            unique_server_id: env_or(&env, "uniqueServerId", ""),
            unique_process_id: env
                .get("uniqueProcessId")
                .filter(|id| !id.is_empty())
                .cloned()
                .unwrap_or_else(generated_process_id),
        };
        let run_mode = layers.run_mode;
        let internal = internal_hosts(&am, run_mode);
        let app_root = layers.app_root.clone();
        let env_path = layers.env_path.clone();
        let configured = configured.unwrap_or_default();
        Ok(Self {
            am,
            raw,
            args,
            env,
            access_token,
            app_root,
            env_path,
            identity,
            internal,
            run_mode,
            layers,
            configured,
            configured_refused: Vec::new(),
        })
    }

    /// The settings this process would have with `configured` as the settings of the root user : the files are not
    /// read again.
    ///
    /// # Errors
    ///
    /// What makes them settings which can not be used, as [`Settings::assemble`] says it.
    pub fn preview(&self, configured: Option<Configured>) -> Result<Self, Error> {
        Self::assemble(Arc::clone(&self.layers), configured)
    }

    /// The layer each value of the settings of this process comes from.
    #[must_use]
    pub fn origins(&self) -> Origins<'_> {
        self.layers.origins(Some(&self.configured))
    }

    /// The settings of an agent : the core of API Maker inside a sandbox, which reads the databases for the code
    /// of an account right where that code runs. An agent is handed the `am` block of the server which started
    /// its sandbox, as that server merged it ([`Settings::raw`]), and the token that server accepts without a
    /// check : nothing is read from a file. `env` is the environment of the sandbox. An agent is a process of the
    /// installation of its own (it hears what the others write, under an id no other process has), on the server
    /// `server`.
    ///
    /// # Errors
    ///
    /// When the block can not be read as settings.
    pub fn for_agent(
        raw: Value,
        access_token: String,
        server: &str,
        app_root: PathBuf,
        env: EnvMap,
    ) -> Result<Self, Error> {
        let run_mode = RunMode::Sandbox;
        let am = typed(&raw)?;
        let identity =
            ProcessIdentity { unique_server_id: server.to_owned(), unique_process_id: generated_process_id() };
        let internal = internal_hosts(&am, run_mode);
        let layers = Arc::new(Layers::of_agent(raw.clone(), app_root.clone(), env.clone()));
        Ok(Self {
            am,
            raw,
            args: Args::default(),
            env,
            access_token,
            app_root,
            env_path: None,
            identity,
            internal,
            run_mode,
            layers,
            configured: Configured::default(),
            configured_refused: Vec::new(),
        })
    }
}

/// The block as typed settings, checked.
fn typed(raw: &Value) -> Result<AmSettings, Error> {
    let am: AmSettings = serde_path_to_error::deserialize(raw)
        .map_err(|error| Error::Invalid(vec![format!("'{}': {}", error.path(), error.inner())]))?;
    validate(&am)?;
    Ok(am)
}

/// The settings built into the binary.
fn built_in() -> Result<Value, Error> {
    serde_json::from_str(DEFAULT_SETTINGS)
        .map_err(|error| Error::Invalid(vec![format!("the built-in settings are not valid JSON: {error}")]))
}

/// The settings which can be kept encrypted with RSA (`EncDecEnvUtils.d`, tried by `MongooseUtils.connect` and
/// `RedisUtils`) : the stores and the connection strings of MongoDB, the settings of Redis as a whole and the passwords
/// of its nodes. A value which does not decrypt is a plain value.
fn decrypt_encrypted_values(raw: &mut Value) -> Result<(), Error> {
    for path in ["mongo_db_connection", "logs.mongo_db_connection_logs", "dataStore", "logs.dataStore"] {
        if let Some(Value::String(text)) = overrides::get_path_mut(raw, path) {
            *text = am_crypto::env::plain(text);
        }
    }
    for name in ["redisInternal", "redisExternal"] {
        if let Some(Value::String(text)) = raw.get(name) {
            let plain = am_crypto::env::plain(text);
            let trimmed = plain.trim();
            if trimmed.starts_with('{') || trimmed.starts_with('[') {
                let parsed = json5::from_str::<Value>(trimmed).map_err(|source| Error::InvalidSettingValue {
                    name: name.to_owned(),
                    message: source.to_string(),
                })?;
                overrides::set_path(raw, name, parsed);
            }
        }
        if let Some(Value::Array(nodes)) = raw.get_mut(name).and_then(|redis| redis.get_mut("nodes")) {
            for node in nodes {
                if let Some(Value::String(pass)) = node.get_mut("pass") {
                    *pass = am_crypto::env::plain(pass);
                }
            }
        }
    }
    Ok(())
}

/// An id no other process of the installation has : processes ignore the cache events carrying their own id, so
/// two processes sharing one would never hear each other.
fn generated_process_id() -> String {
    let nanos =
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.subsec_nanos());
    format!("AMR-{}-{nanos}", std::process::id())
}

fn env_or(env: &EnvMap, name: &str, default: &str) -> String {
    env.get(name).filter(|value| !value.is_empty()).cloned().unwrap_or_else(|| default.to_owned())
}

fn is_present(value: Option<&Value>) -> bool {
    !matches!(value, None | Some(Value::Null)) && value.and_then(Value::as_str) != Some("")
}

/// The path of the `.env` file when one was read, the file alone, and the file with the environment of the process on
/// top.
///
/// The file is named on the command line only (`--envPath`) : not by a `.env` file, the environment or the `am` block.
/// A file named there must exist. The default one (`.env` of the application root) is optional : a container or a
/// service unit can pass every variable itself.
fn read_env(app_root: &Path, args: &Args, process_env: EnvMap) -> Result<(Option<PathBuf>, EnvMap, EnvMap), Error> {
    let explicit = args.get_string("envPath").filter(|path| !path.is_empty()).map(PathBuf::from);
    let path = explicit.clone().unwrap_or_else(|| app_root.join(".env"));

    let mut env = EnvMap::new();
    let env_path = match std::fs::read_to_string(&path) {
        Ok(source) => {
            env.extend(env_file::parse(&source)); // a name written twice keeps its last value.
            Some(path)
        }
        Err(source) if explicit.is_some() || source.kind() != std::io::ErrorKind::NotFound => {
            return Err(Error::Read { path, source });
        }
        Err(_) => None,
    };

    let env_file = env.clone();
    env.extend(process_env); // what the process was started with wins over the file.
    Ok((env_path, env_file, env))
}

/// The built-in `am` block with the one of the settings file merged over it, the version of that file, and its path
/// when there was one.
fn read_am_block(app_root: &Path, args: &Args) -> Result<(Value, Value, Option<String>, Option<PathBuf>), Error> {
    let mut am = built_in()?;

    let explicit = args.get_string("settingsPath").filter(|path| !path.is_empty()).map(PathBuf::from);
    let path = explicit.clone().unwrap_or_else(|| app_root.join("package.json"));
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(source) if explicit.is_some() || source.kind() != std::io::ErrorKind::NotFound => {
            return Err(Error::Read { path, source });
        }
        Err(_) => return Ok((Value::Null, am, None, None)),
    };

    let file: Value = json5::from_str(&text)
        .map_err(|error| Error::InvalidSettingsFile { path: path.clone(), message: error.to_string() })?;
    let Value::Object(file) = file else {
        return Err(Error::InvalidSettingsFile { path, message: "the file must hold a JSON object".to_owned() });
    };
    let version = file.get("version").and_then(Value::as_str).map(str::to_owned);
    let block = match file.get("am") {
        Some(block @ Value::Object(_)) => block.clone(),
        Some(_) => return Err(Error::InvalidSettingsFile { path, message: "'am' must be an object".to_owned() }),
        // A file given on purpose which has no `am` object is the block itself.
        None if explicit.is_some() => Value::Object(file),
        None => Value::Null,
    };
    if block.is_object() {
        merge(&mut am, &block);
    }
    Ok((block, am, version, Some(path)))
}

/// Deep merge of objects : values of `overlay` replace the ones of `base`, objects are merged key by key.
fn merge(base: &mut Value, overlay: &Value) {
    match (base, overlay) {
        (Value::Object(base), Value::Object(overlay)) => {
            for (key, value) in overlay {
                merge(base.entry(key.clone()).or_insert(Value::Object(Map::new())), value);
            }
        }
        (base, overlay) => *base = overlay.clone(),
    }
}

fn validate(am: &AmSettings) -> Result<(), Error> {
    let mut problems = Vec::new();
    let mut require = |ok: bool, problem: &str| {
        if !ok {
            problems.push(problem.to_owned());
        }
    };

    require(am.port >= 1, "'port' must be integer between 1-65535.");
    require(
        !am.be_host_port.is_empty(),
        "'BE_HOST_PORT' must be string. ex: http://127.0.0.1:48246 | https://example.com",
    );
    require(!am.pass_communication.is_empty(), "Please provide 'passCommunication'.");
    require(!am.pass_jwt.is_empty(), "Please provide 'passJWT'.");
    require(!am.pass_db_encrypt_decrypt.is_empty(), "Please provide 'passDBEncryptDecrypt'.");
    require(!am.redis_internal.nodes.is_empty(), "Please provide 'nodes' in 'redisInternal'.");
    require(
        !am.sandbox.image_name.sandbox_node.is_empty(),
        "Please provide 'sandboxNode' in 'imageName' in 'sandbox'.",
    );
    require(am.jwt_options.expires_in > 0, "'expiresIn' must be integer.");
    require(
        (60..=864_000).contains(&am.uploaded_file_remove_older_than_this_time_in_seconds),
        "'uploadedFileRemoveOlderThanThisTimeInSeconds' must be integer between 60-864000.",
    );

    if problems.is_empty() { Ok(()) } else { Err(Error::Invalid(problems)) }
}

fn internal_hosts(am: &AmSettings, run_mode: RunMode) -> InternalHosts {
    let be_protocol_host_port = am.be_host_port.replacen(IP_ADDRESS_PLACEHOLDER, "127.0.0.1", 1);
    let be_protocol_host_port_sandbox = match run_mode {
        RunMode::ApiMaker => format!("http://127.0.0.1:{}", am.port),
        RunMode::Sandbox => format!("http://host.docker.internal:{}", am.port),
    };
    let be_host = be_protocol_host_port.replacen("http://", "", 1).replacen("https://", "", 1).replacen(
        &format!(":{}", am.port),
        "",
        1,
    );
    InternalHosts { be_protocol_host_port, be_protocol_host_port_sandbox, be_host }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    const REQUIRED: [(&str, &str); 5] = [
        ("am__dataStore", "sqlite:data/api_maker.db"),
        ("am__passCommunication", "communication"),
        ("am__passJWT", "jwt"),
        ("am__passDBEncryptDecrypt", "db"),
        ("am__redisInternal", r#"{nodes: [{port: 6379, host: "127.0.0.1", pass: ""}]}"#),
    ];

    fn env(pairs: &[(&str, &str)]) -> EnvMap {
        pairs.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect()
    }

    fn options(app_root: &Path, args: &[&str], process_env: EnvMap) -> LoadOptions {
        LoadOptions {
            app_root: app_root.to_path_buf(),
            args: args.iter().map(|arg| (*arg).to_owned()).collect(),
            process_env,
            run_mode: RunMode::ApiMaker,
        }
    }

    #[test]
    fn values_encrypted_with_rsa_are_read_as_their_plain_values() {
        // `EncDecEnvUtils.e` of the Node.js backend.
        let encrypted_password = "dtYANSmT0gPZxUYS+mB3h35Ru8Zq6DBN2DlkQJfIixDrUY4rwHOV73A0oFx6c04+1DqPXLy4PTDy7oL83Ok2/0d9cZvDEvYaV6vOkKLl9vLuxVtV4VRdYIWKokIUylYgW4LPgEMBJUu2xnDR8BKSAcV0LrDlE+CJ+SXiW4xJH1kvR/IiQJgXkdvMOiTBOKBQjUzfq35UUTSmQL7SuhoNWY5DcdjAT+3dUQBp15BBiGMRTnJxGigzmTSmyVm39moVUbkjG5PNd+JMkKVQD5kBVXo6xh+9BYIJwAiowkapttrERlGBBfKly6PeC3M8PgofJFhgHUpnLB41ZEG7XxuRJg==";
        let encrypted_connection = "CXAL+WuK2jgPvIax+K6b4jLa6XZUctNtySW0dLiDFO3pfzYO7Fuk26j2QzKbJGPvLcZ2EKt9CKY6aRwHciZuR++VUnWztAvsVIeBg7aMPF/eyHLpav9bIxNOKKzERfaGyD3KS0BfWllMP+bgs8QthI3vOWztaLxVqP+jOAL9QSaXYmNtvxXPDza5csjOnOJas22TAosV8ktnq/+01YVe00K47Cqrvh4egPoePN0OERctlrKBFWjetvRQFHWnXq1kW/qF/9bNel82s/4ncfTuX1JQCZUpbuAzkseYNJbW95NiuWC922gXI5UiQeGo+3Ks9b3i3sTx04lpryHwU1I83g==";
        let mut raw = serde_json::json!({
            "dataStore": encrypted_connection,
            "logs": { "dataStore": "sqlite:data/api_maker_logs.db" },
            "redisInternal": { "nodes": [{ "port": 6379, "host": "127.0.0.1", "pass": encrypted_password }, { "pass": "plain" }] },
            "redisExternal": am_crypto::env::encrypt(br#"{nodes: [{port: 6390, host: "10.0.0.2", pass: ""}]}"#).expect("encrypted"),
        });
        decrypt_encrypted_values(&mut raw).expect("decrypted");
        assert_eq!(raw["dataStore"], "mongodb://user:pass@127.0.0.1:27017/am?authSource=admin");
        assert_eq!(raw["logs"]["dataStore"], "sqlite:data/api_maker_logs.db");
        assert_eq!(raw["redisInternal"]["nodes"][0]["pass"], "redis-password");
        assert_eq!(raw["redisInternal"]["nodes"][1]["pass"], "plain");
        assert_eq!(raw["redisExternal"]["nodes"][0]["host"], "10.0.0.2");
    }

    #[test]
    fn defaults_with_the_required_settings_from_the_environment() {
        let root = tempfile::tempdir().expect("temporary folder");
        let settings = Settings::load(options(root.path(), &[], env(&REQUIRED))).expect("settings load");

        assert_eq!(settings.am.port, 48246);
        assert_eq!(settings.am.store_url(), "sqlite:data/api_maker.db");
        assert_eq!(
            settings.am.redis_internal.nodes,
            [RedisNode { port: 6379, host: "127.0.0.1".to_owned(), pass: String::new() }]
        );
        assert_eq!(settings.am.sandbox.sandbox_req_timeout, 13_000);
        assert_eq!(settings.am.version, am_version::version());
        assert!(machine_cores() >= 1);
        assert_eq!(settings.env_path, None);
        assert_eq!(settings.access_token, "");
        // A server without an id of its settings is known by its machine and its port.
        assert_eq!(settings.identity.unique_server_id, "");
        assert!(settings.identity.unique_process_id.starts_with("AMR-"), "made up, so no two processes share it");
        assert_eq!(
            settings.internal,
            InternalHosts {
                be_protocol_host_port: "http://127.0.0.1:48246".to_owned(),
                be_protocol_host_port_sandbox: "http://127.0.0.1:48246".to_owned(),
                be_host: "127.0.0.1".to_owned(),
            }
        );
    }

    #[test]
    fn file_then_environment_then_arguments() {
        let root = tempfile::tempdir().expect("temporary folder");
        fs::write(
            root.path().join("package.json"),
            r#"{ "version": "3.2.1", "am": { "port": 1001, "bodyLimit": 1002, "serverName": "from-file", "logs": { "maxLogsCount": 7 } } }"#,
        )
        .expect("write package.json");
        fs::write(
            root.path().join(".env"),
            "# comment\nam__port=2001 # inline comment\nam__bodyLimit=2002\nam__serverName=from-env-file\nam__passJWT='from file'\nACCESS_TOKEN=from-env-file\n",
        )
        .expect("write .env");

        let mut process_env = env(&REQUIRED);
        process_env.insert("am__bodyLimit".to_owned(), "3002".to_owned());
        let settings =
            Settings::load(options(root.path(), &["--am.serverName=from-args", "--ACCESS_TOKEN=abcd"], process_env))
                .expect("settings load");

        assert_eq!(settings.am.port, 2001, ".env file over the settings file");
        assert_eq!(settings.am.body_limit, 3002, "process environment over the .env file");
        assert_eq!(settings.am.server_name, "from-args", "arguments over everything");
        assert_eq!(settings.am.pass_jwt, "jwt", "process environment over the .env file");
        assert_eq!(settings.am.logs.max_logs_count, 7);
        assert!(settings.am.logs.enable_logs, "the built-in default stays under a partial object of the file");
        assert_eq!(settings.am.version, "3.2.1");
        assert_eq!(settings.access_token, "abcd", "the command line only");
        assert_eq!(settings.env_path.as_deref(), Some(root.path().join(".env").as_path()));
        let without_argument = Settings::load(options(root.path(), &[], env(&REQUIRED))).expect("settings load");
        assert_eq!(without_argument.access_token, "", "never the .env file nor the environment");
        assert_eq!(settings.internal.be_protocol_host_port_sandbox, "http://127.0.0.1:2001");
    }

    #[test]
    fn a_named_settings_file_can_be_the_block_itself() {
        let root = tempfile::tempdir().expect("temporary folder");
        let file = root.path().join("am.json5");
        fs::write(&file, "{ port: 4001, // json5\n serverName: 'named' }").expect("write settings file");

        let arg = format!("--settingsPath={}", file.display());
        let settings = Settings::load(options(root.path(), &[&arg], env(&REQUIRED))).expect("settings load");
        assert_eq!(settings.am.port, 4001);
        assert_eq!(settings.am.server_name, "named");
    }

    #[test]
    fn code_runs_in_the_server_unless_the_settings_say_no() {
        // `sandbox.codeInServer` : unset, code which needs nothing of a sandbox runs in the server ; `false` keeps
        // every piece of code in its sandbox.
        let root = tempfile::tempdir().expect("temporary folder");
        let unset = Settings::load(options(root.path(), &[], env(&REQUIRED))).expect("settings load");
        assert_eq!(unset.am.sandbox.code_in_server, None);
        let file = root.path().join("am.json5");
        for (said, read) in [("false", Some(false)), ("true", Some(true))] {
            fs::write(&file, format!("{{ sandbox: {{ codeInServer: {said}, sandboxReqTimeout: 9000 }} }}"))
                .expect("write settings file");
            let arg = format!("--settingsPath={}", file.display());
            let settings = Settings::load(options(root.path(), &[&arg], env(&REQUIRED))).expect("settings load");
            assert_eq!(settings.am.sandbox.code_in_server, read);
            assert_eq!(settings.am.sandbox.sandbox_req_timeout, 9000);
        }
    }

    #[test]
    fn the_flag_of_the_sandboxes_is_read_from_a_file_and_from_the_environment() {
        // `sandbox.codeInServer` is the one flag of the sandboxes : in the settings file, or in the environment,
        // where a flag is a text.
        let root = tempfile::tempdir().expect("temporary folder");
        let file = root.path().join("am.json5");
        fs::write(&file, "{ sandbox: { codeInServer: null } }").expect("write settings file");
        let arg = format!("--settingsPath={}", file.display());
        let of_file = Settings::load(options(root.path(), &[&arg], env(&REQUIRED))).expect("settings load");
        assert_eq!(of_file.am.sandbox.code_in_server, None);
        for (said, read) in [("true", Some(true)), ("TRUE", Some(true)), ("false", Some(false)), ("", None)] {
            let mut given: Vec<(&str, &str)> = REQUIRED.to_vec();
            given.push(("am__sandbox__codeInServer", said));
            let settings = Settings::load(options(root.path(), &[], env(&given))).expect("settings load");
            assert_eq!(settings.am.sandbox.code_in_server, read, "{said:?}");
        }
        // What is neither is said so.
        let mut given: Vec<(&str, &str)> = REQUIRED.to_vec();
        given.push(("am__sandbox__codeInServer", "yes"));
        assert!(Settings::load(options(root.path(), &[], env(&given))).is_err());
    }

    #[test]
    fn who_answers_the_calls_of_code_in_a_sandbox_is_no_setting() {
        // The agent of a sandbox answers what its code asks of `g.sys` : nothing in the settings changes that. What
        // an older settings file says of it (`sandbox.agent`, `sandbox.handOver`) is read over.
        let root = tempfile::tempdir().expect("temporary folder");
        let file = root.path().join("am.json5");
        fs::write(&file, "{ sandbox: { agent: false, handOver: true, sandboxReqTimeout: 9000 } }")
            .expect("write settings file");
        let arg = format!("--settingsPath={}", file.display());
        let mut given: Vec<(&str, &str)> = REQUIRED.to_vec();
        given.extend([("am__sandbox__agent", "false"), ("am__sandbox__handOver", "true")]);
        let settings = Settings::load(options(root.path(), &[&arg], env(&given))).expect("settings load");
        assert_eq!(settings.am.sandbox.sandbox_req_timeout, 9000);
        let written = serde_json::to_value(&settings.am.sandbox).expect("the settings as JSON");
        assert!(written.get("agent").is_none() && written.get("handOver").is_none(), "{written}");
    }

    #[test]
    fn named_files_must_exist() {
        let root = tempfile::tempdir().expect("temporary folder");
        let error = Settings::load(options(root.path(), &["--envPath=/nonexistent/.env"], env(&REQUIRED)))
            .expect_err("must fail");
        assert!(matches!(error, Error::Read { .. }), "{error}");

        let error = Settings::load(options(root.path(), &["--settingsPath=/nonexistent/am.json"], env(&REQUIRED)))
            .expect_err("must fail");
        assert!(matches!(error, Error::Read { .. }), "{error}");
    }

    #[test]
    fn the_env_file_is_named_on_the_command_line_only() {
        let root = tempfile::tempdir().expect("temporary folder");
        let other = root.path().join("other.env");
        fs::write(&other, "am__port=5001\n").expect("write the other .env");
        let named = other.display().to_string();
        // A .env file, the environment or the am block which names another file names nothing.
        fs::write(root.path().join(".env"), format!("am__port=2001\nenvPath={named}\nam__envPath={named}\n"))
            .expect("write .env");
        let mut process_env = env(&REQUIRED);
        process_env.extend([("envPath".to_owned(), named.clone()), ("am__envPath".to_owned(), named.clone())]);
        let argument_of_the_block = format!("--am.envPath={named}");
        let settings = Settings::load(options(root.path(), &[&argument_of_the_block], process_env.clone()))
            .expect("settings load");
        assert_eq!(settings.env_path.as_deref(), Some(root.path().join(".env").as_path()));
        assert_eq!(settings.am.port, 2001);
        // The command line does.
        let argument = format!("--envPath={named}");
        let settings = Settings::load(options(root.path(), &[&argument], process_env)).expect("settings load");
        assert_eq!(settings.env_path.as_deref(), Some(other.as_path()));
        assert_eq!(settings.am.port, 5001);
    }

    #[test]
    fn missing_required_settings_are_all_reported() {
        let root = tempfile::tempdir().expect("temporary folder");
        let error = Settings::load(options(root.path(), &[], EnvMap::new())).expect_err("must fail");
        let Error::Invalid(problems) = &error else { panic!("unexpected error: {error}") };
        for name in ["passCommunication", "passJWT", "passDBEncryptDecrypt", "redisInternal"] {
            assert!(problems.iter().any(|problem| problem.contains(name)), "{name} missing in {problems:?}");
        }
    }

    #[test]
    fn a_wrong_type_names_the_setting() {
        let root = tempfile::tempdir().expect("temporary folder");
        let mut process_env = env(&REQUIRED);
        process_env.insert("am__port".to_owned(), "not-a-port".to_owned());
        let error = Settings::load(options(root.path(), &[], process_env)).expect_err("must fail");
        assert!(error.to_string().contains("'port'"), "{error}");
    }

    #[test]
    fn sandbox_mode_reaches_the_backend_through_the_docker_host() {
        let root = tempfile::tempdir().expect("temporary folder");
        let mut process_env = env(&REQUIRED);
        process_env.insert("BE_HOST_PORT".to_owned(), "https://example.com".to_owned());
        process_env.insert("uniqueServerId".to_owned(), "server-a".to_owned());
        process_env.insert("uniqueProcessId".to_owned(), "RUN_3".to_owned());
        let mut load = options(root.path(), &[], process_env);
        load.run_mode = RunMode::Sandbox;

        let settings = Settings::load(load).expect("settings load");
        assert_eq!(settings.internal.be_protocol_host_port, "https://example.com");
        assert_eq!(settings.internal.be_protocol_host_port_sandbox, "http://host.docker.internal:48246");
        assert_eq!(settings.internal.be_host, "example.com");
        assert_eq!(settings.identity.unique_server_id, "server-a");
        assert_eq!(settings.identity.unique_process_id, "RUN_3");
    }

    /// The sandboxes an account has on a server are set in its Sandbox settings, not in the settings of the server. A
    /// file or a variable which names a count of the installation (`sandboxCountForAdmin`), with any value, starts a
    /// server all the same : it is left alone.
    #[test]
    fn the_sandbox_count_of_the_installation_is_read_no_more_and_refuses_no_start() {
        let root = tempfile::tempdir().expect("temporary folder");
        for said in ["1", "4", "0", "9", "\"many\""] {
            let mut process_env = env(&REQUIRED);
            process_env.insert("am__sandbox__sandboxCountForAdmin".to_owned(), said.to_owned());
            let settings = Settings::load(options(root.path(), &[], process_env)).expect("settings load");
            assert_eq!(settings.am.sandbox.sandbox_req_timeout, 13_000, "{said}");
        }
        // A file of settings which names it.
        let file = root.path().join("settings.json5");
        fs::write(&file, "{ sandbox: { sandboxCountForAdmin: 7, removeSandboxInactiveSinceMinutes: 0 } }")
            .expect("write settings file");
        let path = format!("--settingsPath={}", file.display());
        let settings = Settings::load(options(root.path(), &[&path], env(&REQUIRED))).expect("settings load");
        // 0 : the idle sandboxes of the accounts stay, as with api_maker_be.
        assert!(settings.am.sandbox.remove_sandbox_inactive_since_minutes.abs() < f64::EPSILON);
        assert!(!serde_json::to_string(&settings.am.sandbox).expect("JSON").contains("sandboxCountForAdmin"));
    }

    #[test]
    fn an_agent_has_the_settings_of_its_server_and_is_a_process_of_its_own() {
        let root = tempfile::tempdir().expect("temporary folder");
        let mut process_env = env(&REQUIRED);
        process_env.insert("am__port".to_owned(), "2001".to_owned());
        process_env.insert("am__sandbox__removeSandboxInactiveSinceMinutes".to_owned(), "7.5".to_owned());
        process_env.insert("uniqueProcessId".to_owned(), "RUN_3".to_owned());
        let server =
            Settings::load(options(root.path(), &["--ACCESS_TOKEN=abcd"], process_env)).expect("settings load");

        let in_sandbox = env(&[("IS_INSIDE_SANDBOX", "true")]);
        let agent = Settings::for_agent(
            server.raw.clone(),
            server.access_token.clone(),
            "server-a",
            "/opt/am/work".into(),
            in_sandbox,
        )
        .expect("the settings of an agent");
        // What the server was started with, whatever file or variable it came from.
        assert_eq!(agent.am.port, 2001);
        assert!((agent.am.sandbox.remove_sandbox_inactive_since_minutes - 7.5).abs() < f64::EPSILON);
        assert_eq!(agent.am.data_store, server.am.data_store);
        assert_eq!(agent.am.pass_db_encrypt_decrypt, "db");
        assert_eq!(agent.access_token, "abcd");
        assert_eq!(agent.internal.be_protocol_host_port, server.internal.be_protocol_host_port);
        // In a sandbox, of the server it was told, under an id of its own : it hears what its server writes.
        assert_eq!(agent.run_mode, RunMode::Sandbox);
        assert_eq!(agent.identity.unique_server_id, "server-a");
        assert_ne!(agent.identity.unique_process_id, server.identity.unique_process_id);
        assert_eq!(agent.env.get("IS_INSIDE_SANDBOX").map(String::as_str), Some("true"));
        assert_eq!(agent.env_path, None);
        // A block which is no settings is refused in words.
        let error =
            Settings::for_agent(serde_json::json!({ "port": "x" }), String::new(), "s", "/".into(), EnvMap::new())
                .expect_err("refused");
        assert!(error.to_string().contains("'port'"), "{error}");
    }

    #[test]
    fn the_admin_panel_is_served_only_when_its_folder_is_named() {
        let root = tempfile::tempdir().expect("temporary folder");
        let settings = Settings::load(options(root.path(), &[], env(&REQUIRED))).expect("settings load");
        assert_eq!(settings.am.admin_panel.folder, "");
        assert_eq!(settings.am.admin_panel.port, 4626);
        let mut process_env = env(&REQUIRED);
        process_env.insert("am__adminPanel__folder".to_owned(), "/root/projects/api_maker/admin-panel".to_owned());
        process_env.insert("am__adminPanel__port".to_owned(), "4700".to_owned());
        let settings = Settings::load(options(root.path(), &[], process_env)).expect("settings load");
        assert_eq!(settings.am.admin_panel.folder, "/root/projects/api_maker/admin-panel");
        assert_eq!(settings.am.admin_panel.port, 4700);
    }

    fn configured(pairs: &[(&str, Value)]) -> Configured {
        Configured { values: pairs.iter().map(|(path, value)| ((*path).to_owned(), value.clone())).collect() }
    }

    #[test]
    fn the_settings_of_the_root_user_are_over_the_file_and_under_the_env_file() {
        let root = tempfile::tempdir().expect("temporary folder");
        fs::write(
            root.path().join("package.json"),
            r#"{ "am": { "port": 1001, "serverName": "from-file", "sandbox": { "sandboxReqTimeout": 9000 }, "logs": { "maxLogsCount": 7 } } }"#,
        )
        .expect("write package.json");
        fs::write(root.path().join(".env"), "am__port=2001\nam__adminPanel__port=4626\n").expect("write .env");
        let mut process_env = env(&REQUIRED);
        process_env.insert("am__compressThreshold".to_owned(), "3".to_owned());
        let layers =
            Arc::new(Layers::read(options(root.path(), &["--am.bodyLimit=5"], process_env)).expect("the layers"));
        let of_root = configured(&[
            ("sandbox.sandboxReqTimeout", serde_json::json!(7000)),
            ("bodyLimit", serde_json::json!(4)),
            ("compressThreshold", serde_json::json!(2)),
            ("refreshTokenValidForS", serde_json::json!(1000)),
            // The settings of each server are not taken from the database. Nor is what the catalog does not know, nor
            // nothing.
            ("port", serde_json::json!(3001)),
            ("serverName", serde_json::json!("from-root")),
            ("dataStore", serde_json::json!("sqlite:elsewhere.db")),
            ("processTitle", serde_json::json!("ignored")),
            ("cron_job_time_zone", Value::Null),
        ]);
        let settings = Settings::assemble(Arc::clone(&layers), Some(of_root.clone())).expect("settings");
        assert_eq!(settings.am.port, 2001);
        assert_eq!(settings.am.server_name, "from-file");
        assert_eq!(settings.am.sandbox.sandbox_req_timeout, 7000, "the root user over the settings file");
        assert_eq!(settings.am.refresh_token_valid_for_s, 1000);
        assert_eq!(settings.am.body_limit, 5, "the command line over everything");
        assert_eq!(settings.am.compress_threshold, 3, "the environment over the root user");
        assert_eq!(settings.am.data_store, "sqlite:data/api_maker.db");
        assert_eq!(settings.am.logs.max_logs_count, 7);
        assert_eq!(settings.am.cron_job_time_zone, "");
        assert_eq!(settings.raw.get("processTitle"), None);
        assert_eq!(settings.configured, of_root);
        assert_eq!(settings.layers.settings_path.as_deref(), Some(root.path().join("package.json").as_path()));

        let origins = settings.origins();
        assert_eq!(origins.of("port"), Origin::EnvFile);
        assert_eq!(origins.of("serverName"), Origin::File);
        assert_eq!(origins.of("sandbox.sandboxReqTimeout"), Origin::Configured);
        assert_eq!(origins.of("logs.maxLogsCount"), Origin::File);
        assert_eq!(origins.of("bodyLimit"), Origin::CommandLine);
        assert_eq!(origins.of("compressThreshold"), Origin::Environment);
        assert_eq!(origins.of("passJWT"), Origin::Environment);
        assert_eq!(origins.of("redisInternal.nodes"), Origin::Environment, "the whole object was set");
        assert_eq!(origins.of("uploadedFileCleaningSchedulerCron"), Origin::Default);
        // A layer which names a setting with its default value is where the value comes from.
        assert_eq!(origins.of("adminPanel.port"), Origin::EnvFile);

        // Other settings of the root user, without reading the files again.
        fs::remove_file(root.path().join("package.json")).expect("removed");
        let changed =
            settings.preview(Some(configured(&[("refreshTokenValidForS", serde_json::json!(60))]))).expect("previewed");
        assert_eq!(changed.am.refresh_token_valid_for_s, 60);
        assert_eq!(changed.am.logs.max_logs_count, 7, "the settings file as it was read");
        assert_eq!(changed.am.sandbox.sandbox_req_timeout, 9000);
        assert_eq!(settings.preview(None).expect("previewed").am.sandbox.sandbox_req_timeout, 9000);
        // Settings which could not be used are refused, in the words of the check.
        let too_short = configured(&[("uploadedFileRemoveOlderThanThisTimeInSeconds", serde_json::json!(10))]);
        let refused = settings.preview(Some(too_short)).expect_err("refused");
        assert!(refused.to_string().contains("uploadedFileRemoveOlderThanThisTimeInSeconds"), "{refused}");
    }

    #[test]
    fn a_server_finds_its_database_before_the_settings_of_the_root_user() {
        let root = tempfile::tempdir().expect("temporary folder");
        let layers = Layers::read(options(root.path(), &[], env(&REQUIRED))).expect("the layers");
        assert_eq!(layers.bootstrap(), Some(("sqlite:data/api_maker.db".to_owned(), "db".to_owned())));
        let layers = Layers::read(options(root.path(), &[], env(&REQUIRED[..1]))).expect("the layers");
        assert_eq!(layers.bootstrap(), None, "without the secret of the encrypted values");
        let layers = Layers::read(options(root.path(), &[], EnvMap::new())).expect("the layers");
        assert_eq!(layers.bootstrap(), None);
    }

    #[test]
    fn the_store_is_data_store_else_the_mongodb_of_the_env_file_else_an_embedded_file() {
        let root = tempfile::tempdir().expect("temporary folder");
        let mongo = "mongodb://user:pass@127.0.0.1:27017/am?replicaSet=rs0";
        let logs = "mongodb://user:pass@127.0.0.1:27017/am_logs?replicaSet=rs0";
        let without_store = &REQUIRED[1..];
        let with = |extra: &[(&str, &str)]| {
            let mut pairs = without_store.to_vec();
            pairs.extend_from_slice(extra);
            Settings::load(options(root.path(), &[], env(&pairs))).expect("settings load")
        };
        // Nothing named : the embedded file, and the logs next to it.
        let settings = with(&[]);
        assert_eq!(settings.am.store_url(), DEFAULT_STORE);
        assert_eq!(settings.am.logs.store_url(), None);
        // The MongoDB of the .env file : the data and the logs there.
        let settings = with(&[("am__mongo_db_connection", mongo), ("am__logs__mongo_db_connection_logs", logs)]);
        assert_eq!(settings.am.store_url(), mongo);
        assert_eq!(settings.am.logs.store_url(), Some(logs));
        // `dataStore` names the store when both are there.
        let settings = with(&[("am__mongo_db_connection", mongo), ("am__dataStore", "sqlite:data/other.db")]);
        assert_eq!(settings.am.store_url(), "sqlite:data/other.db");
        let settings =
            with(&[("am__logs__mongo_db_connection_logs", logs), ("am__logs__dataStore", "sqlite:data/l.db")]);
        assert_eq!(settings.am.logs.store_url(), Some("sqlite:data/l.db"));
        // What a server reads before the settings of the root user follows the same order.
        let layers = Layers::read(options(
            root.path(),
            &[],
            env(&[without_store, &[("am__mongo_db_connection", mongo)]].concat()),
        ))
        .expect("the layers");
        assert_eq!(layers.bootstrap(), Some((mongo.to_owned(), "db".to_owned())));
        let layers = Layers::read(options(root.path(), &[], env(without_store))).expect("the layers");
        assert_eq!(layers.bootstrap(), Some((DEFAULT_STORE.to_owned(), "db".to_owned())));
    }

    #[test]
    fn the_address_of_the_apis_is_named_without_the_prefix_too() {
        // The installer writes BE_HOST_PORT without `am__`. The web sockets are on the same address : an older .env
        // file which names BE_WS_HOST_PORT starts a server all the same, and the name is not read.
        let root = tempfile::tempdir().expect("temporary folder");
        let mut process_env = env(&REQUIRED);
        process_env.insert("BE_HOST_PORT".to_owned(), "https://api.example.com".to_owned());
        process_env.insert("BE_WS_HOST_PORT".to_owned(), "wss://ws.example.com".to_owned());
        process_env.insert("am__cpuCount".to_owned(), "4".to_owned());
        process_env.insert("am__docker__socketPath".to_owned(), "/run/other.sock".to_owned());
        let settings = Settings::load(options(root.path(), &[], process_env)).expect("settings load");
        assert_eq!(settings.am.be_host_port, "https://api.example.com");
        assert_eq!(settings.raw.get("BE_WS_HOST_PORT"), None);
    }

    /// Every setting of the catalog is a setting of the typed block : the value a server runs with is found at its
    /// path.
    #[test]
    fn every_setting_of_the_catalog_is_one_of_the_typed_settings() {
        let root = tempfile::tempdir().expect("temporary folder");
        let settings = Settings::load(options(root.path(), &[], env(&REQUIRED))).expect("settings load");
        let typed = serde_json::to_value(&settings.am).expect("the typed settings");
        for entry in &catalog().settings {
            let parent = entry.path.rsplit_once('.').map_or("", |(parent, _)| parent);
            let found = overrides::get_path(&typed, &entry.path).is_some()
                || (!parent.is_empty() && overrides::get_path(&typed, parent).is_some_and(Value::is_object));
            assert!(found, "{} is not in the typed settings", entry.path);
        }
    }

    #[test]
    fn merge_replaces_values_and_merges_objects() {
        let mut base = serde_json::json!({ "a": 1, "b": { "c": 2, "d": [1, 2] }, "e": "x" });
        merge(&mut base, &serde_json::json!({ "b": { "c": 3, "d": [9] }, "e": { "f": 1 }, "g": null }));
        assert_eq!(base, serde_json::json!({ "a": 1, "b": { "c": 3, "d": [9] }, "e": { "f": 1 }, "g": null }));
    }
}
