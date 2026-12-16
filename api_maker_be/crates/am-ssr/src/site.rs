//! What the engine needs of a website, and what a render gives back.

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use futures_util::future::BoxFuture;

use crate::sourcemap;

/// A website as its engine runs it : the JavaScript of its files, built by the server from what was saved.
pub struct Site {
    /// What the website is known by : the id of its document. The engines of a thread are kept by it.
    pub id: String,
    /// Changes with every save of the website : an engine of another version is made anew.
    pub version: u64,
    /// The name of the website (`/ssr/<apiPath>/<name>`).
    pub name: String,
    /// The modules : every file which is code, compiled, and every JSON file.
    pub modules: Vec<Module>,
    /// What the runtime is told of the website (`__amBoot`) : JSON of its name, title, settings and the hashes of its
    /// public files.
    pub boot: String,
    /// What a render may take.
    pub limits: Limits,
    /// Where what the code of the website prints goes (`console.log`) : the console of its account.
    pub console: Arc<dyn Console>,
    /// The source maps, read when a stack is first mapped.
    maps: OnceLock<HashMap<String, sourcemap::Map>>,
}

impl std::fmt::Debug for Site {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Site")
            .field("id", &self.id)
            .field("version", &self.version)
            .field("name", &self.name)
            .field("modules", &self.modules.len())
            .finish_non_exhaustive()
    }
}

impl Site {
    /// A website with these modules.
    #[must_use]
    pub fn new(
        id: String,
        version: u64,
        name: String,
        modules: Vec<Module>,
        boot: String,
        limits: Limits,
        console: Arc<dyn Console>,
    ) -> Self {
        Self { id, version, name, modules, boot, limits, console, maps: OnceLock::new() }
    }

    /// The source map of a module, by its path.
    pub(crate) fn map_of(&self, path: &str) -> Option<&sourcemap::Map> {
        self.maps
            .get_or_init(|| {
                self.modules
                    .iter()
                    .filter_map(|module| {
                        module.map.as_deref().map(|map| (module.path.clone(), sourcemap::Map::read(map)))
                    })
                    .collect()
            })
            .get(path)
    }
}

/// A module of a website.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Module {
    /// Its path in the website : `pages/index.tsx`. A module the runtime gives by a name of its own (`types`) has
    /// the path `#types`.
    pub path: String,
    /// What it is : compiled JavaScript (a CommonJS module, its JSX compiled to templates), or JSON.
    pub source: Source,
    /// The source map of compiled code.
    pub map: Option<String>,
}

/// The text of a module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// CommonJS JavaScript.
    Code(String),
    /// A JSON value : the module is that value.
    Json(String),
}

/// What a render may take.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// The memory of the engine of the website on one thread.
    pub memory: usize,
    /// The time the code of one render may run, waits for the server not counted.
    pub cpu: Duration,
    /// The time one render may take in all, waits for the server counted.
    pub wall: Duration,
    /// The most calls of the server one render may make.
    pub calls: u32,
}

impl Default for Limits {
    fn default() -> Self {
        Self { memory: 64 << 20, cpu: Duration::from_millis(2_000), wall: Duration::from_secs(30), calls: 1_000 }
    }
}

/// Where what the code of a website prints goes.
pub trait Console: Send + Sync {
    /// A line the code printed, at a level (`info`, `warn`, `error`, `debug`).
    fn log(&self, level: &str, text: &str);
}

/// A console which keeps nothing.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoConsole;

impl Console for NoConsole {
    fn log(&self, _level: &str, _text: &str) {}
}

/// What the code of a render asks of the server : the server answers it, on its own runtime.
pub trait Host: Send + Sync {
    /// Answers a call : `operation` names it (`db.query`, `auth.login`), `args` is the JSON of the list of its
    /// arguments. The JSON of what it gives (empty for nothing), or the JSON of the error it is refused with :
    /// `{ "status": 403, "message": "…", "errors": [...] }`.
    fn call(&self, operation: String, args: String) -> BoxFuture<'static, Result<String, String>>;
}

/// What a render gave : what the answer is, and its body.
#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Meta {
    /// The HTTP status.
    pub status: u16,
    /// What the body is : `html`, `json`, `text`, `empty`, `redirect`.
    #[serde(rename = "type")]
    pub kind: String,
    /// Where a redirect goes.
    #[serde(default)]
    pub location: Option<String>,
    /// The redirect may go to another host : the code said so (`ctx.redirect(url, 302, { external: true })`).
    #[serde(default)]
    pub external: bool,
    /// The headers the code set, in their order.
    #[serde(default)]
    pub headers: Vec<(String, String)>,
    /// The cookies the code set : `{ name, value, maxAge, path, ... }`.
    #[serde(default)]
    pub cookies: Vec<serde_json::Value>,
    /// What goes into the head of the page : the title, the description, the meta of the page.
    #[serde(default)]
    pub head: String,
    /// The messages the code keeps for the next page of the visitor.
    #[serde(default)]
    pub flash: Vec<serde_json::Value>,
    /// The error the render failed with, when it did : its message and its stack, written as the places of the
    /// files of the website.
    #[serde(default)]
    pub error: Option<Failed>,
    /// The render read what differs from one visitor to the next : its cookies, its headers, its address, its
    /// language or its CSRF token. Its answer is not kept for every visitor.
    #[serde(default)]
    pub personal: bool,
}

/// An error of the code of a render.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct Failed {
    /// What it says.
    pub message: String,
    /// Where it was thrown.
    #[serde(default)]
    pub stack: String,
}

/// What a render gave.
#[derive(Debug, Clone, PartialEq)]
pub struct Rendered {
    /// What the answer is.
    pub meta: Meta,
    /// The body, its markers not written yet ([`crate::html::fill`]).
    pub body: String,
    /// The time the code of the render ran.
    pub ran: Duration,
}

/// Why a render gave nothing.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Failure {
    /// The engine of the website could not be made : a module which does not load.
    #[error("the website could not be loaded : {0}")]
    Engine(String),
    /// The code of the render ran longer than it may.
    #[error("the page ran longer than {0:?}")]
    TooLong(Duration),
    /// The render waited longer than it may in all.
    #[error("the page took longer than {0:?}")]
    TimedOut(Duration),
    /// The engine had no more memory.
    #[error("the page took more memory than the website has")]
    OutOfMemory,
    /// The runtime itself failed : what it threw.
    #[error("the page failed : {0}")]
    Crashed(String),
    /// The engines are going away.
    #[error("the engines of the websites are stopping")]
    Stopped,
}
