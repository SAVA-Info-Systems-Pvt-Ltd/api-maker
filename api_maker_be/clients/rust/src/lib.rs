//! Run your app's project on the API Maker engine of its `api_maker/` folder, inside the app's own process.
//!
//! ```ignore
//! let url = std::env::var("SUPABASE_URL").unwrap();
//! if let Some(engine) = api_maker_client::engine(&url, &api_maker_client::Options::default())? {
//!     let notes = engine.fetch("GET", "/rest/v1/notes?select=*", &[("apikey", &key)], b"");
//! }
//! # Ok::<(), api_maker_client::Error>(())
//! ```
//!
//! For a local URL, the engine of `./api_maker` runs inside this process ([`Engine`]) : every request goes to it through
//! the library of the engine (`libam_engine`), never over HTTP. A URL of another machine is reached by the app's own
//! client, and `API_MAKER=off` is plain Supabase. The rules are the ones of every client of API Maker (`clients/spec`).
//!
//! [`G`] is `g` of the code of API Maker in the app : `g.sys.db`, `g.sys.system`, `g.sys.cache`, with their types (the
//! module [`am`]), each call made by the engine for the project (see the module `g`).

// The library of `g`, written from types.ts : its lints are not the client's.
#[allow(clippy::doc_lazy_continuation, clippy::needless_update)]
#[rustfmt::skip]
pub mod am;
mod g;
mod library;
pub mod names;

pub use g::{EngineInfo, G, GOptions, Logger};
pub use library::{
    Answer, Engine, EngineOptions, Piece, close_all, library_file, library_loaded, library_path, read_answer,
    write_head,
};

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
    /// The ports of the project open too, when its engine runs in this process (its APIs for browsers, the admin
    /// panel) : one process of a machine may.
    pub listen: bool,
}

/// Why the engine could not be reached.
#[derive(Debug)]
pub enum Error {
    /// No program of the engine is found.
    NotFound,
    /// The engine did not start, or answered no description : what it said.
    Attach(String),
    /// The engine of the folder can not run in this process : why (its library, its folder).
    Engine(String),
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
            Self::Engine(said) => formatter.write_str(said),
        }
    }
}

impl std::error::Error for Error {}

/// What an engine which runs as a process of its own says of itself (`.run/engine.json`) : `api`, `panel`, `keys`,
/// `pid`… [`attach`] gives it, for an app which wants the engine apart (its admin panel, its port). The app's own client
/// does not use it : it runs the engine in its process ([`Engine`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Description(pub Value);

impl Description {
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
pub fn describe(printed: &str) -> Result<Description, Error> {
    let start = printed.find('{').ok_or_else(|| Error::Attach(format!("no description : {}", printed.trim())))?;
    let mut values = serde_json::Deserializer::from_str(&printed[start..]).into_iter::<Value>();
    match values.next() {
        Some(Ok(value)) if value.is_object() => Ok(Description(value)),
        _ => Err(Error::Attach(format!("the description is no JSON : {}", printed.trim()))),
    }
}

/// The running engine of a folder, else one started : what its `.run/engine.json` says.
///
/// # Errors
///
/// When no engine program is found, or it fails.
pub fn attach(folder: &Path) -> Result<Description, Error> {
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

/// Where the app's Supabase client goes : the api_maker folder whose engine runs in this process (a local URL, or
/// `engine` `local`), or `None` when it goes to the URL (a URL of another machine, `remote`, `off`, `API_MAKER=off`, no
/// api_maker folder).
#[must_use]
pub fn local_folder(supabase_url: &str, options: &Options) -> Option<PathBuf> {
    let mut mode = options.engine.clone().unwrap_or_else(|| "auto".to_owned());
    if std::env::var("API_MAKER").is_ok_and(|said| said == "off") {
        "off".clone_into(&mut mode);
    }
    if mode == "off" || mode == "remote" {
        return None;
    }
    let cwd = std::env::current_dir().ok()?;
    let folder = project_folder(options.project.as_deref(), &cwd)?;
    (mode != "auto" || is_local(supabase_url)).then_some(folder)
}

/// The engine of the folder in this process, when the app's Supabase client is its ([`local_folder`]) : `None` when the
/// client goes to the URL.
///
/// # Errors
///
/// [`Error::Engine`] : its library is not found, or the folder is no project.
pub fn engine(supabase_url: &str, options: &Options) -> Result<Option<std::sync::Arc<Engine>>, Error> {
    let Some(folder) = local_folder(supabase_url, options) else { return Ok(None) };
    Engine::open(&folder, EngineOptions { listen: options.listen, log: None }).map(Some)
}
