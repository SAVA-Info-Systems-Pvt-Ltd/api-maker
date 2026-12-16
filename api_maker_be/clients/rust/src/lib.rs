//! Keep your Supabase client of Rust, and run your project on the API Maker engine of your app's `api_maker/` folder.
//!
//! ```ignore
//! let url = api_maker_client::engine_url(&std::env::var("SUPABASE_URL").unwrap(), &api_maker_client::Options::default())?;
//! let rest = postgrest::Postgrest::new(format!("{url}/rest/v1")).insert_header("apikey", std::env::var("SUPABASE_ANON_KEY").unwrap());
//! # Ok::<(), api_maker_client::Error>(())
//! ```
//!
//! For a local URL, the engine of `./api_maker` is attached first (started when it does not run) and its address is
//! given back ; `API_MAKER=off` gives the URL as it is. The rules are the ones of every adapter of API Maker
//! (`clients/spec`). The crate needs only `serde_json` : it goes with `postgrest`, `supabase-rs` or any client.

pub mod names;

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

/// Where the engine comes from, when the defaults do not fit.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Options {
    /// `auto` (the default : the engine of the folder for a local URL), `local` (always), `remote` (the URL only),
    /// `off` (plain Supabase).
    pub engine: Option<String>,
    /// The `api_maker` folder (default `./api_maker`, or `API_MAKER_PROJECT`).
    pub project: Option<String>,
}

/// Why the engine could not be reached.
#[derive(Debug)]
pub enum Error {
    /// No program of the engine is found.
    NotFound,
    /// The engine did not start, or answered no description : what it said.
    Attach(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotFound => write!(
                formatter,
                "the API Maker engine is not found : set AM_ENGINE_PATH to an api_maker_be program, or install the engine package (npm install {})",
                names::ENGINE_PACKAGE
            ),
            Self::Attach(said) => write!(formatter, "the engine could not be attached : {said}"),
        }
    }
}

impl std::error::Error for Error {}

/// What a running engine says of itself (`.run/engine.json`) : `api`, `panel`, `keys`, `pid`…
#[derive(Debug, Clone, PartialEq)]
pub struct Engine(pub Value);

impl Engine {
    /// Where its APIs answer.
    #[must_use]
    pub fn api(&self) -> Option<&str> {
        self.0.get("api").and_then(Value::as_str)
    }

    /// One of the keys of the project (`anon`, `service_role`, `publishable`, `secret`).
    #[must_use]
    pub fn key(&self, name: &str) -> Option<&str> {
        self.0.get("keys").and_then(|keys| keys.get(name)).and_then(Value::as_str)
    }
}

/// Whether a URL is one of this machine, where an engine next to the app answers.
#[must_use]
pub fn is_local(url: &str) -> bool {
    let Some((_, rest)) = url.split_once("://") else { return false };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = authority.rsplit_once('@').map_or(authority, |(_, host)| host);
    let host = if let Some(inside) = host.strip_prefix('[') {
        inside.split(']').next().unwrap_or_default()
    } else {
        host.split(':').next().unwrap_or_default()
    };
    matches!(host, "127.0.0.1" | "localhost" | "::1")
}

/// The `api_maker` folder of the app : the one named, else `API_MAKER_PROJECT`, else `./api_maker`, from `cwd`. `None`
/// when it holds no `config.toml`.
#[must_use]
pub fn project_folder(named: Option<&str>, cwd: &Path) -> Option<PathBuf> {
    let from_env = std::env::var("API_MAKER_PROJECT").ok().filter(|name| !name.is_empty());
    let named = named.map(str::to_owned).or(from_env).unwrap_or_else(|| "api_maker".to_owned());
    let folder = cwd.join(named);
    folder.join("config.toml").is_file().then(|| std::fs::canonicalize(&folder).unwrap_or(folder))
}

/// How the engine's commands are run : `AM_ENGINE_PATH`, else `api_maker_be` on the `PATH` (both take
/// `project <verb>`), else the npm launcher (`npx --no-install api-maker <verb>`).
///
/// # Errors
///
/// [`Error::NotFound`] when there is none of them.
pub fn engine_command() -> Result<Vec<String>, Error> {
    if let Some(named) = std::env::var("AM_ENGINE_PATH").ok().filter(|named| !named.is_empty()) {
        return Ok(vec![named, "project".to_owned()]);
    }
    let on_path = |name: &str| {
        std::env::var_os("PATH").and_then(|paths| {
            std::env::split_paths(&paths).map(|folder| folder.join(name)).find(|candidate| candidate.is_file())
        })
    };
    let suffix = if cfg!(windows) { ".exe" } else { "" };
    if let Some(program) = on_path(&format!("api_maker_be{suffix}")) {
        return Ok(vec![program.to_string_lossy().into_owned(), "project".to_owned()]);
    }
    let npx = if cfg!(windows) { "npx.cmd" } else { "npx" };
    if let Some(program) = on_path(npx) {
        return Ok(vec![program.to_string_lossy().into_owned(), "--no-install".to_owned(), "api-maker".to_owned()]);
    }
    Err(Error::NotFound)
}

/// Reads the description an engine printed : lines may come first, the JSON object starts at the first `{`.
///
/// # Errors
///
/// [`Error::Attach`] when there is no JSON object.
pub fn describe(printed: &str) -> Result<Engine, Error> {
    let start = printed.find('{').ok_or_else(|| Error::Attach(format!("no description : {}", printed.trim())))?;
    let mut values = serde_json::Deserializer::from_str(&printed[start..]).into_iter::<Value>();
    match values.next() {
        Some(Ok(value)) if value.is_object() => Ok(Engine(value)),
        _ => Err(Error::Attach(format!("the description is no JSON : {}", printed.trim()))),
    }
}

/// The running engine of a folder, else one started : what its `.run/engine.json` says.
///
/// # Errors
///
/// When no engine program is found, or it fails.
pub fn attach(folder: &Path) -> Result<Engine, Error> {
    let command = engine_command()?;
    let output = Command::new(&command[0])
        .args(&command[1..])
        .args(["attach", "--json", &format!("--dir={}", folder.display())])
        .output()
        .map_err(|error| Error::Attach(error.to_string()))?;
    if !output.status.success() {
        return Err(Error::Attach(String::from_utf8_lossy(&output.stderr).trim().to_owned()));
    }
    describe(&String::from_utf8_lossy(&output.stdout))
}

/// The URL a Supabase client of the app is given : the engine of the folder's address when the mode and the URL say
/// so (attached, started when it does not run), the URL as it is otherwise.
///
/// # Errors
///
/// When the engine had to be attached and could not be.
pub fn engine_url(supabase_url: &str, options: &Options) -> Result<String, Error> {
    let mut mode = options.engine.clone().unwrap_or_else(|| "auto".to_owned());
    if std::env::var("API_MAKER").is_ok_and(|said| said == "off") {
        "off".clone_into(&mut mode);
    }
    if mode == "off" || mode == "remote" {
        return Ok(supabase_url.to_owned());
    }
    let cwd = std::env::current_dir().map_err(|error| Error::Attach(error.to_string()))?;
    let Some(folder) = project_folder(options.project.as_deref(), &cwd) else { return Ok(supabase_url.to_owned()) };
    if mode == "auto" && !is_local(supabase_url) {
        return Ok(supabase_url.to_owned());
    }
    let engine = attach(&folder)?;
    Ok(engine.api().map_or_else(|| supabase_url.to_owned(), str::to_owned))
}
