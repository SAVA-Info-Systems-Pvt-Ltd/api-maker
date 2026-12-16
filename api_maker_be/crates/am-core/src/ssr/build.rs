//! A website as its requests are answered : its routes, its settings and the ones of its pages, its public files,
//! its UI libraries, and the site its engines are made of (`am_ssr::Site`). Made from its files once per version
//! ([`super::State::build`]) ; what is wrong with them is kept with it ([`Build::problems`]), for the panel and for
//! the pages of errors of the preview.

use std::collections::HashMap;
use std::sync::{Arc, OnceLock, Weak};

use bson::oid::ObjectId;
use bson::{Bson, Document};
use serde_json::Value;

use am_ssr::libraries::List;
use am_ssr::routes::Routes;

use super::config::{PageConfig, SiteConfig};
use super::store;
use crate::app::App;
use crate::error::Outcome;

/// The file of the settings of a website.
pub const SITE_CONFIG: &str = "site.config.ts";
/// The file of the UI libraries of a website.
pub const LIBRARIES: &str = "libraries.json";

/// What is wrong with a file of a website.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Problem {
    /// The file.
    pub file: String,
    /// What is wrong.
    pub message: String,
}

/// What a page, a layout, a middleware or an endpoint says of itself.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PageFacts {
    /// What it exports.
    pub exports: Vec<String>,
    /// Its settings, as far as they are values.
    pub config: PageConfig,
}

/// A file of `public/`.
#[derive(Debug)]
pub struct Asset {
    /// Its bytes.
    pub bytes: bytes::Bytes,
    /// Its kind of content.
    pub kind: &'static str,
    /// The start of the hash of its bytes : its `ETag`, and the version `asset()` gives its address.
    pub hash: String,
    /// It, compressed with gzip and with Brotli, made the first time a browser takes them.
    pub gzip: OnceLock<Option<bytes::Bytes>>,
    /// See [`Asset::gzip`].
    pub brotli: OnceLock<Option<bytes::Bytes>>,
}

/// A website as its requests are answered.
#[derive(Debug)]
pub struct Build {
    /// The id of the website.
    pub id: ObjectId,
    /// Its name.
    pub name: String,
    /// The version it was built from.
    pub version: i64,
    /// Its account.
    pub account: ObjectId,
    /// Whether it answers.
    pub active: bool,
    /// Its settings.
    pub config: SiteConfig,
    /// Its routes.
    pub routes: Routes,
    /// What its code says of itself, by file.
    pub pages: HashMap<String, PageFacts>,
    /// Its public files, by their paths in the website (`public/logo.png`).
    pub assets: HashMap<String, Arc<Asset>>,
    /// Its UI libraries.
    pub libraries: List,
    /// What its engines are made of.
    pub site: Arc<am_ssr::Site>,
    /// What is wrong with its files.
    pub problems: Vec<Problem>,
}

impl Build {
    /// The facts of a file of code.
    #[must_use]
    pub fn facts(&self, file: &str) -> Option<&PageFacts> {
        self.pages.get(file)
    }

    /// Whether a file of code exports a name.
    #[must_use]
    pub fn exports(&self, file: &str, name: &str) -> bool {
        self.pages.get(file).is_some_and(|facts| facts.exports.iter().any(|exported| exported == name))
    }
}

/// What the code of a website prints : the console of its account, written on the runtime of the server.
struct SiteConsole {
    app: Weak<App>,
    account: String,
    site: String,
    main: tokio::runtime::Handle,
}

impl am_ssr::Console for SiteConsole {
    fn log(&self, level: &str, text: &str) {
        let Some(app) = self.app.upgrade() else { return };
        let line = format!(
            "[ssr {}] {}{text}\n",
            self.site,
            if level == "info" { String::new() } else { format!("{level} : ") }
        );
        let account = self.account.clone();
        self.main.spawn(async move {
            use am_sandbox::Output as _;
            app.console.printed(&account, &line);
        });
    }
}

/// Builds a website from its document and its files.
///
/// # Errors
///
/// When MongoDB fails.
pub async fn build(app: &Arc<App>, website: &Document, limits: am_ssr::Limits) -> Outcome<Build> {
    let id = website.get_object_id("_id").map_err(|_| crate::error::Thrown::exception("A website without an id."))?;
    let account =
        website.get_object_id("user").map_err(|_| crate::error::Thrown::exception("A website without an account."))?;
    let name = website.get_str("name").unwrap_or_default().to_owned();
    let version = match website.get("version") {
        Some(Bson::Int64(version)) => *version,
        Some(Bson::Int32(version)) => i64::from(*version),
        _ => 0,
    };
    let files = store::files_of(app, id, None).await?;
    Ok(of_files(app, website, id, account, name, version, &files, limits))
}

/// [`build`] of the files read already.
#[expect(clippy::too_many_arguments, reason = "the parts of a website, read by its caller")]
pub(crate) fn of_files(
    app: &Arc<App>,
    website: &Document,
    id: ObjectId,
    account: ObjectId,
    name: String,
    version: i64,
    files: &[Document],
    limits: am_ssr::Limits,
) -> Build {
    let mut problems = Vec::new();
    let paths: Vec<&str> = files.iter().filter_map(|file| file.get_str("path").ok()).collect();
    let routes = Routes::of(paths.iter().copied());
    problems.extend(
        routes
            .problems()
            .iter()
            .map(|problem| Problem { file: problem.file.clone(), message: problem.message.clone() }),
    );

    let mut pages = HashMap::new();
    let mut modules = Vec::new();
    let mut assets = HashMap::new();
    let mut site_config: Option<Value> = None;
    let mut libraries = List::default();
    let mut imports_types = false;
    for file in files {
        let Ok(path) = file.get_str("path") else { continue };
        if let Ok(error) = file.get_str("error") {
            problems.push(Problem { file: path.to_owned(), message: error.to_owned() });
        }
        if path.starts_with(am_ssr::routes::PUBLIC) {
            let bytes = store::content_of(file);
            let hash = file.get_str("hash").map_or_else(|_| am_crypto::hash::sha256_hex(&bytes), str::to_owned);
            assets.insert(
                path.to_owned(),
                Arc::new(Asset {
                    kind: am_ssr::mime::of(path),
                    hash: hash.chars().take(16).collect(),
                    bytes: bytes::Bytes::from(bytes),
                    gzip: OnceLock::new(),
                    brotli: OnceLock::new(),
                }),
            );
            continue;
        }
        if path == LIBRARIES {
            match List::parse(&String::from_utf8_lossy(&store::content_of(file))) {
                Ok(list) => libraries = list,
                Err(said) => problems.push(Problem { file: path.to_owned(), message: said }),
            }
            continue;
        }
        if path.ends_with(".json") {
            let text = String::from_utf8_lossy(&store::content_of(file)).into_owned();
            match serde_json::from_str::<Value>(&text) {
                Ok(_) => modules.push(am_ssr::Module {
                    path: path.to_owned(),
                    source: am_ssr::Source::Json(text),
                    map: None,
                }),
                Err(error) => problems.push(Problem { file: path.to_owned(), message: format!("No JSON : {error}") }),
            }
            continue;
        }
        let Ok(compiled) = file.get_document("compiled") else { continue };
        let texts = |key: &str| -> Vec<String> {
            compiled
                .get_array(key)
                .map(|items| items.iter().filter_map(Bson::as_str).map(str::to_owned).collect())
                .unwrap_or_default()
        };
        let json = |key: &str| -> Option<Value> {
            compiled.get(key).filter(|value| !matches!(value, Bson::Null | Bson::Undefined)).map(super::json_of)
        };
        if path == SITE_CONFIG {
            site_config = json("default");
            for dynamic in texts("defaultDynamic") {
                problems.push(Problem {
                    file: path.to_owned(),
                    message: format!(
                        "`{dynamic}` is code : the settings of a website are values, read when it is saved."
                    ),
                });
            }
            continue;
        }
        let imports = texts("imports");
        imports_types |= imports.iter().any(|module| module == "types");
        let config = match PageConfig::of(json("config").as_ref(), &texts("dynamic")) {
            Ok(config) => config,
            Err(said) => {
                problems.push(Problem {
                    file: path.to_owned(),
                    message: format!("config : {said} The file is closed to everyone until it is right."),
                });
                // Closed : a page whose settings can not be read is opened to nobody, whatever they meant.
                PageConfig {
                    access: Some(super::config::Access::Nobody),
                    ..PageConfig::of(None, &[]).unwrap_or_default()
                }
            }
        };
        pages.insert(path.to_owned(), PageFacts { exports: texts("exports"), config });
        modules.push(am_ssr::Module {
            path: path.to_owned(),
            source: am_ssr::Source::Code(compiled.get_str("code").unwrap_or_default().to_owned()),
            map: compiled.get_str("map").ok().map(str::to_owned),
        });
    }
    if imports_types {
        modules.push(am_ssr::Module {
            path: "#types".to_owned(),
            source: am_ssr::Source::Code(am_sandbox::TYPES_JS.to_owned()),
            map: None,
        });
    }
    let (config, said) = SiteConfig::of(site_config.as_ref());
    problems.extend(said.into_iter().map(|message| Problem { file: SITE_CONFIG.to_owned(), message }));
    for route in routes.all() {
        if route.kind == am_ssr::routes::Kind::Page
            && !pages.get(&route.file).is_some_and(|facts| facts.exports.iter().any(|name| name == "default"))
            && !problems.iter().any(|problem| problem.file == route.file)
        {
            problems.push(Problem {
                file: route.file.clone(),
                message: "A page exports its component : `export default function Page() { … }`.".to_owned(),
            });
        }
    }

    let limits = am_ssr::Limits {
        memory: config.memory_mb.map_or(limits.memory, |megabytes| (megabytes as usize) << 20),
        cpu: config.cpu_ms.map_or(limits.cpu, |millis| std::time::Duration::from_millis(u64::from(millis))),
        wall: config.timeout_ms.map_or(limits.wall, |millis| std::time::Duration::from_millis(u64::from(millis))),
        calls: limits.calls,
    };
    let asset_hashes: serde_json::Map<String, Value> = assets
        .iter()
        .filter_map(|(path, asset)| {
            path.strip_prefix(am_ssr::routes::PUBLIC)
                .map(|url| (format!("/{url}"), Value::String(asset.hash[..8.min(asset.hash.len())].to_owned())))
        })
        .collect();
    let boot = serde_json::json!({
        "site": {
            "name": name,
            "title": config.title.clone().or_else(|| website.get_str("title").ok().map(str::to_owned)),
            "titleTemplate": config.title_template,
            "description": config.description,
            "loginPath": config.login_path,
            "noIndex": config.no_index,
            "lang": config.lang,
        },
        "assets": asset_hashes,
    });
    let console = Arc::new(SiteConsole {
        app: Arc::downgrade(app),
        account: account.to_hex(),
        site: name.clone(),
        main: tokio::runtime::Handle::current(),
    });
    let site = Arc::new(am_ssr::Site::new(
        id.to_hex(),
        u64::try_from(version).unwrap_or(0),
        name.clone(),
        modules,
        boot.to_string(),
        limits,
        console,
    ));
    Build {
        id,
        name,
        version,
        account,
        active: website.get_bool("active").unwrap_or(true),
        config,
        routes,
        pages,
        assets,
        libraries,
        site,
        problems,
    }
}
