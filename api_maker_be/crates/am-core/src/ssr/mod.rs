//! The SSR websites of the accounts (`notes/ssr.md`) : websites written in TSX, rendered by this server at
//! `/ssr/<apiPath>/<website>/<path>` (the path of the account, as its APIs have it, then the name of the website).
//!
//! - [`store`] : the websites and their files in API Maker's own database, compiled when they are saved.
//! - [`build`] : a website as its requests are answered, made once per version.
//! - [`serve`] : a request, from its address to its answer.
//! - [`config`], [`rules`] : what the settings of a website and of its pages say, and what `ctx.db` may reach.
//! - [`session`], [`visitor`] : the cookies of a website, and who its visitor is.
//! - [`host`] : what the server does for the calls of a page.
//! - [`cache`], [`security`] : the kept answers of the pages, and what a page tells the browser.
//! - [`routes`] : the routes of the admin panel ; [`templates`] : the websites a new one starts from ;
//!   [`libraries`] : the UI libraries a website adds ; [`git`] : the files of the websites in the repository of
//!   their account ; [`history`] : the versions git has of a file, a folder or a website, and one put back ;
//!   [`images`] : the images of a website made smaller.

pub mod build;
pub mod cache;
pub mod config;
pub mod git;
pub mod history;
pub mod host;
pub mod images;
pub mod libraries;
pub mod routes;
pub mod rules;
pub mod security;
pub mod serve;
pub mod session;
pub mod store;
pub mod templates;
pub mod visitor;

#[cfg(test)]
pub(crate) mod kept_tests;
#[cfg(test)]
pub(crate) mod tests;
#[cfg(test)]
mod visitor_tests;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use bson::Document;
use bson::oid::ObjectId;
use parking_lot::Mutex;

use crate::app::App;
use crate::error::Outcome;

pub use serve::{Address, Request, Response, route, serve};

/// What this process keeps of the websites : the threads which render them, the websites as they are built, and the
/// kept answers of their pages.
#[derive(Debug)]
pub struct State {
    pool: OnceLock<am_ssr::Pool>,
    builds: Mutex<HashMap<ObjectId, (Arc<build::Build>, Instant)>>,
    /// One build of a website at a time : the requests which arrive meanwhile wait for it.
    building: Mutex<HashMap<ObjectId, Arc<tokio::sync::Mutex<()>>>>,
    /// The kept answers of the pages.
    pub pages: Arc<cache::Pages>,
    cache_on: bool,
    /// The visitors nobody can look up right now.
    away: visitor::Away,
    /// The other servers could not be told of kept pages which went here.
    is_untold: AtomicBool,
}

impl State {
    /// The state of a process with these settings.
    #[must_use]
    pub fn new(settings: &am_settings::Settings) -> Self {
        let megabytes = settings.am.ssr.cache_mb as usize;
        Self {
            pool: OnceLock::new(),
            builds: Mutex::default(),
            building: Mutex::default(),
            pages: Arc::new(cache::Pages::new(megabytes << 20)),
            cache_on: megabytes > 0,
            away: visitor::Away::default(),
            is_untold: AtomicBool::new(false),
        }
    }

    /// Whether answers of pages are kept.
    #[must_use]
    pub fn pages_enabled(&self) -> bool {
        self.cache_on
    }

    /// Drops the kept pages of a website with one of these tags, on every server (`ctx.revalidate`) : who opens one
    /// afterwards, wherever, reads what is there now. Returns how many went here.
    pub async fn drop_pages(&self, app: &App, website: &str, tags: &[String]) -> usize {
        let dropped = self.pages.revalidate(website, tags);
        // (While this server does not hear the others, they do not hear it either : nobody waits to find that out.)
        if !tags.is_empty() && app.events.has_node() {
            let is_told = app.meta.cache().is_enabled() && app.events.pages_dropped(Some(website), tags).await;
            if !is_told {
                self.is_untold.store(true, Ordering::Release);
            }
        }
        dropped
    }

    /// Tells the other servers to drop every kept page, when they could not be told before which ones.
    pub async fn tell_untold(&self, app: &App) {
        if self.is_untold.swap(false, Ordering::AcqRel) {
            let is_told = app.meta.cache().is_enabled() && app.events.pages_dropped(None, &[]).await;
            if !is_told {
                self.is_untold.store(true, Ordering::Release);
            }
        }
    }

    /// The threads which render : started the first time a page is asked for.
    pub fn pool(&self, app: &App) -> &am_ssr::Pool {
        self.pool.get_or_init(|| {
            let ssr = &app.settings.am.ssr;
            let defaults = am_ssr::Settings::default();
            am_ssr::Pool::new(am_ssr::Settings {
                threads: if ssr.threads == 0 { defaults.threads } else { ssr.threads as usize },
                engines: (ssr.engines_per_thread as usize).max(1),
                ..defaults
            })
        })
    }

    /// What a render may take, by the settings of the installation.
    #[must_use]
    pub fn limits(app: &App) -> am_ssr::Limits {
        let ssr = &app.settings.am.ssr;
        am_ssr::Limits {
            memory: (ssr.memory_mb.max(8) as usize) << 20,
            cpu: Duration::from_millis(u64::from(ssr.cpu_ms.max(10))),
            wall: Duration::from_millis(u64::from(ssr.timeout_ms.max(100))),
            ..am_ssr::Limits::default()
        }
    }

    /// A website as its requests are answered : the one built for its version, else built now.
    ///
    /// # Errors
    ///
    /// When MongoDB fails.
    pub async fn build(&self, app: &Arc<App>, website: &Document) -> Outcome<Arc<build::Build>> {
        let id =
            website.get_object_id("_id").map_err(|_| crate::error::Thrown::exception("A website without an id."))?;
        let version = version_of(website);
        if let Some(kept) = self.kept(id, version) {
            return Ok(kept);
        }
        let lock = Arc::clone(self.building.lock().entry(id).or_default());
        let _building = lock.lock().await;
        if let Some(kept) = self.kept(id, version) {
            return Ok(kept);
        }
        let started = Instant::now();
        let built = Arc::new(build::build(app, website, Self::limits(app)).await?);
        tracing::debug!(site = %built.name, version, took = ?started.elapsed(), problems = built.problems.len(), "a website was built");
        let mut builds = self.builds.lock();
        if let Some((old, _)) = builds.insert(id, (Arc::clone(&built), Instant::now()))
            && old.version != version
        {
            self.pages.forget_site(&id.to_hex());
        }
        // Websites nothing asked for in a while go.
        builds.retain(|_, (_, used)| used.elapsed() < Duration::from_secs(3_600));
        Ok(built)
    }

    fn kept(&self, id: ObjectId, version: i64) -> Option<Arc<build::Build>> {
        let mut builds = self.builds.lock();
        let (built, used) = builds.get_mut(&id)?;
        if built.version != version {
            return None;
        }
        *used = Instant::now();
        Some(Arc::clone(built))
    }

    /// Forgets a website : it was removed or renamed.
    pub fn forget(&self, app: &App, id: ObjectId) {
        self.builds.lock().remove(&id);
        self.pages.forget_site(&id.to_hex());
        if let Some(pool) = self.pool.get() {
            pool.forget(&id.to_hex());
        }
        let _ = app;
    }

    /// What the websites take in this process, for the panel.
    #[must_use]
    pub fn stats(&self) -> serde_json::Value {
        let (pages, bytes) = self.pages.usage();
        let pool = self.pool.get().map(am_ssr::Pool::stats).unwrap_or_default();
        serde_json::json!({
            "websites": self.builds.lock().len(),
            "pagesKept": pages,
            "pagesKeptBytes": bytes,
            "engines": pool,
        })
    }
}

/// A value as JSON writes it (`JSON.stringify` : an id is its text, a date its ISO text), as `serde_json` holds it.
#[must_use]
pub(crate) fn json_of(value: &bson::Bson) -> serde_json::Value {
    match value {
        bson::Bson::Undefined => serde_json::Value::Null,
        value => serde_json::from_str(&am_value::json::to_string(value)).unwrap_or(serde_json::Value::Null),
    }
}

/// The version of a website.
#[must_use]
pub fn version_of(website: &Document) -> i64 {
    match website.get("version") {
        Some(bson::Bson::Int64(version)) => *version,
        Some(bson::Bson::Int32(version)) => i64::from(*version),
        Some(bson::Bson::Double(version)) => {
            #[expect(clippy::cast_possible_truncation, reason = "a count")]
            let version = *version as i64;
            version
        }
        _ => 0,
    }
}
