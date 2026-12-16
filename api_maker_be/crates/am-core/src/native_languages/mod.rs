//! The languages the native code of the accounts runs with (`runOnNativeProcess`) : the versions each admin installs
//! from the Sandbox Settings, and runs its native code on.
//!
//! The code marked to run outside of its sandbox runs in a runner on the machine of the server
//! ([`am_sandbox::native`]), started with the program of its runtime. That program is the one the PATH of the server
//! finds, unless the admin of the code chose a version installed for it : each admin installs the versions it needs
//! of each language, and says which one its native code runs on (`settings.nativeLanguages` of its admin user :
//! `{ node: { versions: ["24.11.1", "22.21.0"], use: "24.11.1" } }`). An admin who chose nothing runs on the program of
//! the server, as before.
//!
//! - **Where** : `__native_languages_installed` next to the program of the server ([`folder_of`] : the folder of the
//!   installation in the installer's layout, which every version of API Maker shares), one folder per build
//!   (`node/24.11.1-linux-x64`). Nothing is installed anywhere else : the system, its PATH and its other versions of
//!   the languages are left as they are.
//! - **From** : the official builds of each publisher, listed as they are released ([`sources`]) : no version is
//!   written in API Maker. Each file is checked against the checksum its publisher gives, and the program of a build
//!   has to say its version before the build is one ([`store`]).
//! - **Every server** : the admin's list is saved with its admin user, and goes to the repository of the account with
//!   it (`src/admin_user/data.yaml`) ; every server of the installation is told (Redis : at once, or once the
//!   transaction of a pull of git is committed), and installs on its own disk what an admin wants and it does not
//!   have, for its own platform ([`Languages::reconcile`], again every minute). It says where its installs stand on the
//!   Redis of the installation, which the Sandbox Settings read ([`Languages::board`]).
//! - **Shared files, separate lists** : two admins who install the same version share its files, and each one's list is
//!   its own : a version leaves a server once no admin wants it any more and no runner runs on it. Removing a version
//!   from one's list never takes it from another admin.
//! - **The runners** : a runner of an admin's version is started with its program, its folders first on its PATH and
//!   the variables it needs ([`am_sandbox::native::Toolchain`]) ; the admins who chose the same version share it. A
//!   version which is being installed on the server is waited for, within the time of the request.

pub mod catalog;
pub mod sources;
pub mod store;
pub mod unpack;
pub mod version;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock, Weak};
use std::time::{Duration, Instant};

use bson::{Bson, Document, doc};
use futures_util::future::BoxFuture;
use serde::{Deserialize, Serialize};

use crate::app::{App, collection};
use crate::error::Thrown;
use crate::sites::models::Model;
use catalog::Platform;
use sources::{Endpoints, Release};
use store::{Installed, Progress, Store};

/// The folder of the builds, next to the program of the server.
pub const FOLDER: &str = "__native_languages_installed";
/// The variable of the environment which names another folder for the builds.
pub const FOLDER_VARIABLE: &str = "AM_NATIVE_LANGUAGES_FOLDER";
/// The variable of the environment which puts every publisher below one address (the tests of a whole server).
pub const SOURCES_VARIABLE: &str = "AM_NATIVE_LANGUAGES_SOURCES";
/// The channel of Redis the servers are told on that the languages the admins want changed.
pub(crate) const CHANNEL: &str = "AM_NATIVE_LANGUAGES";
/// What a change of the languages an admin wants waits as while a pull of git saves it ([`crate::git::pull::queued`]) :
/// the servers are told once the pull is over.
pub(crate) const CHANGED_IN_PULL: &str = "NATIVE_LANGUAGES_CHANGED";
/// How often every server looks at what the admins want without being told : what it could not hear (Redis was away)
/// is caught up with. A test of this crate looks only when told, so that what it sees was told.
const LOOK_EVERY: Duration = Duration::from_secs(if cfg!(test) { 60 * 60 } else { 60 });
/// Where each server says where its installs stand : `<prefix><server>`.
const BOARD_PREFIX: &str = "AM:important:native-languages:";
/// How long what a server said stays : it says it again every minute, and while it installs.
const BOARD_SECONDS: u64 = 180;
/// Where the releases of a language for a platform are kept : `<prefix><language>:<platform>`.
/// (`v1` : the shape of a release ; another shape is kept under another key, never read as this one.)
const RELEASES_PREFIX: &str = "AM:temp:internal:native-languages-releases-v1:";
/// How long the releases read from a publisher are used before they are read again.
const RELEASES_SECONDS: u64 = 6 * 60 * 60;
/// The most versions of one language an admin keeps installed.
pub const MOST_VERSIONS: usize = 8;
/// How long a failed install waits before it is tried again by itself.
const RETRY_AFTER: Duration = Duration::from_secs(15 * 60);
/// How many installs a server runs at a time.
const INSTALLS_AT_ONCE: usize = 2;
/// How long what was found of the programs of the server is kept.
const SYSTEM_SECONDS: u64 = 10 * 60;

// ───────────────────────────── where ─────────────────────────────

/// The folder of the builds of this server : the one [`FOLDER_VARIABLE`] names (in the `.env` file or the environment
/// of the process), else [`FOLDER`] in the folder every version of API Maker shares : the folder of the installation in
/// the installer's layout (`releases/<version>` next to a `current` link : a folder next to the program would go with
/// its version), the folder the server runs in for the package of npm (its folder in `node_modules` goes with each
/// update), the folder of the program otherwise.
#[must_use]
pub fn folder_of(settings: &am_settings::Settings) -> PathBuf {
    if let Some(named) = settings.env.get(FOLDER_VARIABLE).map(|named| named.trim()).filter(|named| !named.is_empty()) {
        return PathBuf::from(named);
    }
    let app_root = &settings.app_root;
    let program = std::env::current_exe().ok().map(|program| std::fs::canonicalize(&program).unwrap_or(program));
    let Some(program) = program else { return app_root.join(FOLDER) };
    if let Ok(crate::self_update::Installed::Releases(layout)) = crate::self_update::installed_of(&program) {
        return layout.app_root.join(FOLDER);
    }
    folder_beside(&program, app_root)
}

/// [`folder_of`] for a program which is not in the installer's layout.
fn folder_beside(program: &Path, app_root: &Path) -> PathBuf {
    let Some(folder) = program.parent() else { return app_root.join(FOLDER) };
    if folder.components().any(|part| part.as_os_str() == "node_modules") {
        return app_root.join(FOLDER);
    }
    // A test of cargo runs from `target/<profile>/deps` : its builds go with the folder of its profile.
    if folder.file_name().is_some_and(|name| name == "deps")
        && folder.parent().is_some_and(|profile| profile.join(".fingerprint").is_dir())
    {
        return folder.parent().map_or_else(|| folder.join(FOLDER), |profile| profile.join(FOLDER));
    }
    folder.join(FOLDER)
}

/// The publishers : the official ones, or all of them below the address [`SOURCES_VARIABLE`] names.
#[must_use]
pub fn endpoints_of(settings: &am_settings::Settings) -> Endpoints {
    match settings.env.get(SOURCES_VARIABLE).map(|base| base.trim()).filter(|base| !base.is_empty()) {
        Some(base) => Endpoints::below(base),
        None => Endpoints::default(),
    }
}

// ───────────────────────────── what the admins chose ─────────────────────────────

/// What an admin chose for one language.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Chosen {
    /// The versions installed for it, in its order.
    pub versions: Vec<String>,
    /// The version its native code runs on : empty for the program of the server.
    pub using: String,
}

/// What an admin chose, by language : `settings.nativeLanguages` of its admin user. What is no language, and what is
/// no version, is left out.
#[must_use]
pub fn chosen_of(user: &Document) -> BTreeMap<String, Chosen> {
    let Some(languages) =
        user.get_document("settings").ok().and_then(|settings| settings.get_document("nativeLanguages").ok())
    else {
        return BTreeMap::new();
    };
    let mut chosen = BTreeMap::new();
    for (id, of) in languages {
        let (Some(_), Some(of)) = (catalog::get(id), of.as_document()) else { continue };
        let mut versions: Vec<String> = of
            .get_array("versions")
            .map(|list| {
                list.iter()
                    .filter_map(Bson::as_str)
                    .map(str::trim)
                    .filter(|version| version::is_valid(version))
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        versions.dedup();
        let using = of.get_str("use").map(str::trim).unwrap_or_default();
        let using = if version::is_valid(using) { using.to_owned() } else { String::new() };
        chosen.insert(id.clone(), Chosen { versions, using });
    }
    chosen
}

/// Why what a save sends as `settings.nativeLanguages` can not be saved, in the words of a person. `None` : it can.
#[must_use]
pub fn refusal(sent: &Bson) -> Option<String> {
    let languages =
        match sent {
            Bson::Null | Bson::Undefined => return None,
            Bson::Document(languages) => languages,
            _ => return Some(
                "'nativeLanguages' is an object : the versions of each language, and the one its native code runs on."
                    .to_owned(),
            ),
        };
    for (id, of) in languages {
        let Some(language) = catalog::get(id) else {
            let known: Vec<&str> = catalog::LANGUAGES.iter().map(|language| language.id).collect();
            return Some(format!("'{id}' is no language of the native code. The languages are {}.", known.join(", ")));
        };
        let Some(of) = of.as_document() else {
            return Some(format!("'nativeLanguages.{id}' is an object : {{ versions: [...], use: '...' }}."));
        };
        let versions = match of.get("versions") {
            None | Some(Bson::Null) => Vec::new(),
            Some(Bson::Array(versions)) => versions.clone(),
            Some(_) => {
                return Some(format!("'nativeLanguages.{id}.versions' is a list of versions of {}.", language.name));
            }
        };
        if versions.len() > MOST_VERSIONS {
            return Some(format!(
                "At most {MOST_VERSIONS} versions of {} are installed for an account.",
                language.name
            ));
        }
        let mut seen = BTreeSet::new();
        for version in &versions {
            let Some(version) = version.as_str().map(str::trim) else {
                return Some(format!("'nativeLanguages.{id}.versions' is a list of texts."));
            };
            if !version::is_valid(version) || version::is_prerelease(version) {
                return Some(format!("'{version}' is no released version of {}.", language.name));
            }
            if !version::at_least(version, language.oldest) {
                return Some(format!(
                    "{} {version} is too old : the native code runs on {} {} and later.",
                    language.name, language.name, language.oldest
                ));
            }
            if !seen.insert(version) {
                return Some(format!("{} {version} is listed twice.", language.name));
            }
        }
        match of.get("use") {
            None | Some(Bson::Null) => {}
            Some(Bson::String(using)) if using.trim().is_empty() || seen.contains(using.trim()) => {}
            Some(Bson::String(using)) => {
                return Some(format!(
                    "The native code of {} runs on a version installed for it : install {} {} first.",
                    language.name,
                    language.name,
                    using.trim()
                ));
            }
            Some(_) => return Some(format!("'nativeLanguages.{id}.use' is a version of {}.", language.name)),
        }
    }
    None
}

/// What a save sends as `settings.nativeLanguages` : in the settings, or as a path.
#[must_use]
pub fn sent_in(person: &Document) -> Option<Bson> {
    if let Some(sent) = person.get("settings.nativeLanguages") {
        return Some(sent.clone());
    }
    person.get_document("settings").ok().and_then(|settings| settings.get("nativeLanguages")).cloned()
}

/// Tells every server that the languages an admin wants changed, when a save changed them : each installs what it
/// lacks, and lets go of what nobody wants any more.
pub async fn after_save(app: &App, old: Option<&Document>, id: &Bson) {
    let Some(text) = id_text(id) else { return };
    let Ok(object) = bson::oid::ObjectId::parse_str(&text) else { return };
    let Ok(Some(now)) = app.find_one(collection::USERS, doc! { "_id": object }).await else { return };
    let before = old.map(chosen_of).unwrap_or_default();
    if before != chosen_of(&now) {
        changed(app, &text).await;
    }
}

/// Tells every server that an admin who had chosen languages was removed : what nobody else wants leaves them.
pub async fn after_remove(app: &App, person: &Document) {
    if chosen_of(person).is_empty() {
        return;
    }
    if let Some(text) = person.get("_id").and_then(id_text) {
        changed(app, &text).await;
    }
}

/// An id as a text : the hexadecimal of an `ObjectId`.
fn id_text(id: &Bson) -> Option<String> {
    id.as_str().map(str::to_owned).or_else(|| id.as_object_id().map(|id| id.to_hex()))
}

/// Tells every server that the languages an admin wants changed. A pull of git saves in a transaction, which the other
/// servers can not read before it is committed : the change waits for the end of the pull ([`crate::git::pull`]).
async fn changed(app: &App, admin: &str) {
    let message = serde_json::json!({ "kind": "changed", "adminId": admin });
    if crate::db::session().is_some() && crate::git::pull::queued(CHANGED_IN_PULL, &message) {
        return;
    }
    tell(app, &message).await;
}

/// Says something to every server.
pub(crate) async fn tell(app: &App, message: &serde_json::Value) {
    app.events.publish(CHANNEL, &message.to_string()).await;
}

// ───────────────────────────── the service ─────────────────────────────

/// An install going on on this server, or one which failed.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Job {
    /// The language.
    pub id: String,
    /// The version.
    pub version: String,
    /// `installing`, `failed`.
    pub state: String,
    /// Where an install stands.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress: Option<Progress>,
    /// Why it failed.
    #[serde(default)]
    pub error: String,
    /// When it started, or failed, in milliseconds since 1970.
    pub at: i64,
}

/// A program of a language the PATH of the server finds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    /// The language.
    pub id: String,
    /// What it says of its version : `v22.17.0`.
    pub said: String,
    /// Where it is.
    pub program: String,
}

/// What a server says of the languages on it, for the Sandbox Settings.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Board {
    /// The server.
    pub server: String,
    /// The platform it installs builds for, empty when there is none.
    pub platform: String,
    /// The folder of its builds.
    pub folder: String,
    /// What is free on the disk of that folder, in MB.
    #[serde(default)]
    pub free_mb: u64,
    /// The builds installed.
    pub installed: Vec<Installed>,
    /// The installs going on, and the ones which failed.
    pub jobs: Vec<Job>,
    /// The programs of the languages its PATH finds.
    pub system: Vec<Found>,
    /// When it said it.
    pub updated_at: i64,
}

/// The installs going on, by `language@version`, and what waits for each.
struct Running {
    job: Job,
    done: tokio::sync::watch::Sender<Option<Result<(), String>>>,
}

/// The languages of the native code on this server.
pub struct Languages {
    store: Store,
    endpoints: Endpoints,
    platform: Option<Platform>,
    jobs: parking_lot::Mutex<HashMap<String, Running>>,
    turns: Arc<tokio::sync::Semaphore>,
    reconciling: tokio::sync::Mutex<()>,
    system: parking_lot::Mutex<Option<(Instant, Vec<Found>)>>,
    /// When the board was written last, while an install goes on.
    boarded: parking_lot::Mutex<Option<Instant>>,
    /// One board is written at a time, with what is true when it is its turn : a look which began earlier (the programs
    /// of the server take seconds to say their versions) never writes over what a later one said.
    boarding: tokio::sync::Mutex<()>,
    /// Asks the loop of [`start`] for another look in a moment : a version no admin wants waits for its runners.
    soon: tokio::sync::Notify,
    app: OnceLock<Weak<App>>,
}

impl std::fmt::Debug for Languages {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Languages")
            .field("folder", &self.store.root())
            .field("platform", &self.platform)
            .finish_non_exhaustive()
    }
}

impl Languages {
    /// The languages installed in `folder`, from these publishers.
    #[must_use]
    pub fn new(folder: PathBuf, endpoints: Endpoints) -> Self {
        Self::for_platform(folder, endpoints, Platform::this())
    }

    /// [`Languages::new`] for a platform : the tests install for another one than theirs.
    #[must_use]
    pub fn for_platform(folder: PathBuf, endpoints: Endpoints, platform: Option<Platform>) -> Self {
        Self {
            store: Store::new(folder),
            endpoints,
            platform,
            jobs: parking_lot::Mutex::default(),
            turns: Arc::new(tokio::sync::Semaphore::new(INSTALLS_AT_ONCE)),
            reconciling: tokio::sync::Mutex::new(()),
            system: parking_lot::Mutex::default(),
            boarded: parking_lot::Mutex::default(),
            boarding: tokio::sync::Mutex::new(()),
            soon: tokio::sync::Notify::new(),
            app: OnceLock::new(),
        }
    }

    /// The state of the process the languages work with : set once, after it is made.
    pub fn attach(&self, app: &Arc<App>) {
        let _ = self.app.set(Arc::downgrade(app));
    }

    fn app(&self) -> Option<Arc<App>> {
        self.app.get().and_then(Weak::upgrade)
    }

    /// The builds of this server.
    #[must_use]
    pub fn store(&self) -> &Store {
        &self.store
    }

    /// The platform this server installs builds for.
    #[must_use]
    pub fn platform(&self) -> Option<Platform> {
        self.platform
    }

    /// The publishers.
    #[must_use]
    pub fn endpoints(&self) -> &Endpoints {
        &self.endpoints
    }

    /// The releases of a language for this server's platform, the newest first : the ones read from its publisher
    /// within [`RELEASES_SECONDS`], read again when `refresh`. When the publisher can not be reached, the ones read
    /// before, however old.
    ///
    /// # Errors
    ///
    /// A language API Maker does not know, a platform without builds, a publisher which could not be reached when
    /// nothing was read from it before.
    pub async fn releases(&self, app: &App, id: &str, refresh: bool) -> Result<Vec<Release>, String> {
        let Some(platform) = self.platform else {
            return Err("No language publishes builds for the system and the processor of this server.".to_owned());
        };
        let key = format!("{RELEASES_PREFIX}{id}:{platform}");
        let kept: Option<(i64, Vec<Release>)> = crate::kv::get(app, &key)
            .await
            .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
            .and_then(|value| {
                let at = value.get("at")?.as_i64()?;
                let list = serde_json::from_value(value.get("releases")?.clone()).ok()?;
                Some((at, list))
            });
        let fresh =
            |at: i64| crate::instance::now_millis() - at < i64::try_from(RELEASES_SECONDS * 1000).unwrap_or(i64::MAX);
        if let Some((at, list)) = &kept
            && !refresh
            && fresh(*at)
        {
            return Ok(list.clone());
        }
        match sources::releases(&self.endpoints, id, platform).await {
            Ok(list) => {
                let kept = serde_json::json!({ "at": crate::instance::now_millis(), "releases": list });
                // Kept for a day : a publisher which can not be reached later is answered with what it said.
                crate::kv::set(app, &key, &kept.to_string(), 24 * 60 * 60).await;
                Ok(list)
            }
            Err(error) => match kept {
                Some((_, list)) => {
                    tracing::warn!(language = id, %error, "the releases of a language could not be read again : the ones read before are used");
                    Ok(list)
                }
                None => Err(error),
            },
        }
    }

    // ───── installs ─────

    /// The install of a version going on, or the one which failed lately.
    fn job_of(&self, id: &str, version: &str) -> Option<Job> {
        self.jobs.lock().get(&format!("{id}@{version}")).map(|running| running.job.clone())
    }

    /// Installs a version of a language on this server in the background, unless it is being installed : gives what
    /// tells when it is done.
    fn start_install(
        self: &Arc<Self>,
        id: &str,
        version: &str,
    ) -> tokio::sync::watch::Receiver<Option<Result<(), String>>> {
        let key = format!("{id}@{version}");
        let mut jobs = self.jobs.lock();
        if let Some(running) = jobs.get(&key).filter(|running| running.job.state == "installing") {
            return running.done.subscribe();
        }
        let (done, waiting) = tokio::sync::watch::channel(None);
        let job = Job {
            id: id.to_owned(),
            version: version.to_owned(),
            state: "installing".to_owned(),
            progress: None,
            error: String::new(),
            at: crate::instance::now_millis(),
        };
        jobs.insert(key.clone(), Running { job, done });
        drop(jobs);
        let languages = Arc::clone(self);
        let (id, version) = (id.to_owned(), version.to_owned());
        tokio::spawn(async move {
            let ended = languages.install(&id, &version).await;
            match &ended {
                Ok(build) => {
                    tracing::info!(language = %id, %version, folder = %build.home.display(), "a language of the native code was installed on this server");
                }
                Err(error) => {
                    tracing::warn!(language = %id, %version, %error, "a language of the native code could not be installed on this server");
                }
            }
            let said = ended.map(|_| ());
            {
                let mut jobs = languages.jobs.lock();
                if let Some(running) = jobs.get_mut(&key) {
                    running.done.send_replace(Some(said.clone()));
                    match &said {
                        Ok(()) => {
                            jobs.remove(&key);
                        }
                        Err(error) => {
                            running.job.state = "failed".to_owned();
                            running.job.error.clone_from(error);
                            running.job.progress = None;
                            running.job.at = crate::instance::now_millis();
                        }
                    }
                }
            }
            if let Some(app) = languages.app() {
                languages.board(&app).await;
            }
        });
        waiting
    }

    /// Installs a version : its release read from its publisher, completed, then installed.
    async fn install(self: &Arc<Self>, id: &str, version: &str) -> Result<Installed, String> {
        let platform = self.platform.ok_or_else(|| "this server's system has no builds of the languages".to_owned())?;
        let label = sources::label(id, version);
        let _turn = self.turns.acquire().await.map_err(|error| error.to_string())?;
        let app = self.app();
        let listed = match &app {
            Some(app) => {
                let mut listed = self.releases(app, id, false).await?;
                if !listed.iter().any(|release| release.version == version) {
                    listed = self.releases(app, id, true).await?;
                }
                listed
            }
            None => sources::releases(&self.endpoints, id, platform).await?,
        };
        let Some(release) = listed.into_iter().find(|release| release.version == version) else {
            return Err(format!("{label} is not published for {platform} (or is older than the supported versions)"));
        };
        let release = sources::resolve(&self.endpoints, release).await?;
        let languages = Arc::downgrade(self);
        let key = format!("{id}@{version}");
        let report: store::Report = Arc::new(move |progress: Progress| {
            let Some(languages) = languages.upgrade() else { return };
            if let Some(running) = languages.jobs.lock().get_mut(&key) {
                running.job.progress = Some(progress);
            }
            // The board says it once a second at most.
            let due = {
                let mut boarded = languages.boarded.lock();
                let due = boarded.is_none_or(|at| at.elapsed() >= Duration::from_secs(1));
                if due {
                    *boarded = Some(Instant::now());
                }
                due
            };
            if due && let Some(app) = languages.app() {
                let languages = Arc::clone(&languages);
                tokio::spawn(async move { languages.board(&app).await });
            }
        });
        self.store.install(&release, platform, report).await
    }

    /// The toolchain of a version installed on this server, installed first when it is not : waited for at most
    /// `patience`.
    async fn ready(
        self: &Arc<Self>,
        id: &str,
        version: &str,
        patience: Duration,
    ) -> Result<am_sandbox::native::Toolchain, String> {
        let label = sources::label(id, version);
        let Some(platform) = self.platform else {
            return Err(format!(
                "{label} can not be installed : no language publishes builds for the system of this server"
            ));
        };
        if let Some(build) = self.store.get(id, version, platform) {
            return Ok(toolchain_of(&build, platform));
        }
        if let Some(job) = self.job_of(id, version).filter(|job| job.state == "failed") {
            let age = crate::instance::now_millis() - job.at;
            if age < i64::try_from(RETRY_AFTER.as_millis()).unwrap_or(i64::MAX) {
                return Err(format!("{label} could not be installed on this server : {}", job.error));
            }
        }
        let mut waiting = self.start_install(id, version);
        let waited = tokio::time::timeout(patience, waiting.wait_for(Option::is_some)).await;
        match waited {
            Ok(Ok(said)) => match said.clone() {
                Some(Ok(())) => self
                    .store
                    .get(id, version, platform)
                    .map(|build| toolchain_of(&build, platform))
                    .ok_or_else(|| format!("{label} was installed and is gone")),
                Some(Err(error)) => Err(format!("{label} could not be installed on this server : {error}")),
                None => Err(format!("{label} is being installed on this server")),
            },
            Ok(Err(_)) => Err(format!("{label} is being installed on this server")),
            Err(_) => {
                let stands = self
                    .job_of(id, version)
                    .and_then(|job| job.progress)
                    .filter(|progress| progress.total > 0)
                    .map(|progress| format!(" ({} %)", progress.done.saturating_mul(100) / progress.total.max(1)))
                    .unwrap_or_default();
                Err(format!("{label} is being installed on this server{stands} : try again in a moment"))
            }
        }
    }

    /// Makes this server have what the admins want, for its platform : what one wants and the server lacks is
    /// installed, what none wants any more and no runner runs on leaves. Then says where it stands.
    pub async fn reconcile(self: &Arc<Self>, app: &Arc<App>) {
        let _one = self.reconciling.lock().await;
        let Some(platform) = self.platform else {
            self.board(app).await;
            return;
        };
        // Every admin, active or not : the list of an admin who is back is still there. Read from the database itself :
        // what this server keeps of the people hears of a save on another channel of Redis than the one this look was
        // asked on, maybe after it. A read which fails changes nothing.
        let (admins, chosen) = (doc! { "userType": "ADMIN" }, Bson::String("settings.nativeLanguages".to_owned()));
        let read = crate::sites::generic::find(app, Model::Users, &admins, Some(&chosen), None, None, None);
        let users = match read.await {
            Ok(users) => users,
            Err(error) => {
                tracing::warn!(
                    ?error,
                    "the languages the admins want could not be read : nothing is installed or removed"
                );
                return;
            }
        };
        let mut wanted: BTreeSet<(String, String)> = BTreeSet::new();
        for user in &users {
            for (id, chosen) in chosen_of(user) {
                let Some(language) = catalog::get(&id) else { continue };
                for version in chosen.versions.iter().chain(std::iter::once(&chosen.using)) {
                    if version::is_valid(version) && version::at_least(version, language.oldest) {
                        wanted.insert((id.clone(), version.clone()));
                    }
                }
            }
        }
        let installed = self.store.list(platform);
        for (id, version) in &wanted {
            if installed.iter().any(|build| build.id == *id && build.version == *version) {
                continue;
            }
            match self.job_of(id, version) {
                Some(job) if job.state == "installing" => continue,
                Some(job)
                    if crate::instance::now_millis() - job.at
                        < i64::try_from(RETRY_AFTER.as_millis()).unwrap_or(i64::MAX) =>
                {
                    continue;
                }
                _ => {}
            }
            let _ = self.start_install(id, version);
        }
        let in_use = app.sandboxes.native().toolchains_in_use();
        let mut waits = false;
        for build in installed {
            if wanted.contains(&(build.id.clone(), build.version.clone())) {
                continue;
            }
            let key = toolchain_key(&build.id, &build.version);
            let used = in_use.iter().any(|toolchain| toolchain.split('+').any(|part| part == key));
            if used {
                // Its runners end once their runs are over : a look in a moment removes it.
                for toolchain in in_use.iter().filter(|toolchain| toolchain.split('+').any(|part| part == key)) {
                    app.sandboxes.native().end_toolchain(toolchain);
                }
                waits = true;
                continue;
            }
            match self.store.remove(&build.id, &build.version, platform).await {
                Ok(_) => {
                    tracing::info!(language = %build.id, version = %build.version, "a language no admin wants any more left this server");
                }
                Err(error) => {
                    tracing::warn!(language = %build.id, version = %build.version, %error, "a language no admin wants could not be removed");
                }
            }
        }
        // A failure of a version nobody wants any more is forgotten.
        self.jobs.lock().retain(|_, running| {
            running.job.state == "installing" || wanted.contains(&(running.job.id.clone(), running.job.version.clone()))
        });
        self.board(app).await;
        if waits {
            // The loop of [`start`] looks again in a moment.
            self.soon.notify_one();
        }
    }

    /// Forgets the failure of an install, so that the next look tries it again.
    pub fn forget_failure(&self, id: &str, version: &str) {
        let key = format!("{id}@{version}");
        let mut jobs = self.jobs.lock();
        if jobs.get(&key).is_some_and(|running| running.job.state == "failed") {
            jobs.remove(&key);
        }
    }

    // ───── what the server says ─────

    /// The programs of the languages the PATH of this server finds, and what each says of its version : looked for
    /// once every [`SYSTEM_SECONDS`].
    pub async fn system(&self) -> Vec<Found> {
        if let Some((at, found)) = self.system.lock().as_ref()
            && at.elapsed() < Duration::from_secs(SYSTEM_SECONDS)
        {
            return found.clone();
        }
        let mut found = Vec::new();
        for language in catalog::LANGUAGES {
            let Some(program) = on_path(language.program) else { continue };
            let mut command = tokio::process::Command::new(&program);
            command.arg("--version").stdin(std::process::Stdio::null()).kill_on_drop(true);
            let Ok(Ok(output)) = tokio::time::timeout(Duration::from_secs(8), command.output()).await else { continue };
            if !output.status.success() {
                continue;
            }
            let mut said = String::from_utf8_lossy(&output.stdout).into_owned();
            said.push('\n');
            said.push_str(&String::from_utf8_lossy(&output.stderr));
            let first = said.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or_default().to_owned();
            found.push(Found { id: language.id.to_owned(), said: first, program: program.display().to_string() });
        }
        *self.system.lock() = Some((Instant::now(), found.clone()));
        found
    }

    /// What this server says of its languages.
    pub async fn board_of_this_server(&self, app: &App) -> Board {
        let installed = self.platform.map(|platform| self.store.list(platform)).unwrap_or_default();
        let jobs: Vec<Job> = self.jobs.lock().values().map(|running| running.job.clone()).collect();
        let folder = self.store.root().to_path_buf();
        let free_mb = {
            let mut probe = folder.clone();
            while !probe.exists() {
                if !probe.pop() {
                    break;
                }
            }
            tokio::task::spawn_blocking(move || crate::machine::disk_mb(&probe).map_or(0, |(_, free)| free))
                .await
                .unwrap_or(0)
        };
        Board {
            server: app.server.id.clone(),
            platform: self.platform.map(|platform| platform.to_string()).unwrap_or_default(),
            folder: folder.display().to_string(),
            free_mb,
            installed,
            jobs,
            system: self.system().await,
            updated_at: crate::instance::now_millis(),
        }
    }

    /// Writes what this server says of its languages on the Redis of the installation.
    pub async fn board(&self, app: &App) {
        let _turn = self.boarding.lock().await;
        let board = self.board_of_this_server(app).await;
        let Ok(text) = serde_json::to_string(&board) else { return };
        crate::kv::set(app, &format!("{BOARD_PREFIX}{}", app.server.id), &text, BOARD_SECONDS).await;
    }

    /// What every server which is there says of its languages, this one as it is now.
    pub async fn boards(&self, app: &App) -> Vec<Board> {
        let mut ids = crate::servers::live_ids(app).await;
        ids.retain(|id| *id != app.server.id);
        let keys: Vec<String> = ids.iter().map(|id| format!("{BOARD_PREFIX}{id}")).collect();
        let mut boards = vec![self.board_of_this_server(app).await];
        for text in crate::kv::values(app, &keys).await.into_iter().flatten() {
            if let Ok(board) = serde_json::from_str::<Board>(&text) {
                boards.push(board);
            }
        }
        boards
    }
}

/// A value as the admin panel is answered with it.
fn bson_of<T: Serialize>(value: &T) -> Bson {
    am_value::json5::from_json(serde_json::to_value(value).unwrap_or(serde_json::Value::Null))
}

/// What tells the runners of a build apart : `node 24.11.1`.
#[must_use]
pub fn toolchain_key(id: &str, version: &str) -> String {
    format!("{id} {version}")
}

/// A build as the runners of the native code are started with it : its folders first on their PATH, its variables.
#[must_use]
pub fn toolchain_of(build: &Installed, platform: Platform) -> am_sandbox::native::Toolchain {
    let layout = catalog::layout(&build.id, platform);
    let at = |relative: &str| if relative.is_empty() { build.home.clone() } else { build.home.join(relative) };
    am_sandbox::native::Toolchain {
        key: toolchain_key(&build.id, &build.version),
        label: build.label(),
        paths: layout.bins.iter().map(|bin| at(bin)).collect(),
    }
}

/// The program of a name on the PATH of this process.
fn on_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    let extensions: &[&str] = if cfg!(windows) { &[".exe", ".cmd", ".bat"] } else { &[""] };
    std::env::split_paths(&path).find_map(|folder| {
        extensions.iter().map(|extension| folder.join(format!("{name}{extension}"))).find(|file| file.is_file())
    })
}

impl am_sandbox::native::Toolchains for Languages {
    fn of<'a>(
        &'a self,
        account: &'a str,
        runtime: &'a str,
        patience: Duration,
    ) -> BoxFuture<'a, Result<Option<am_sandbox::native::Toolchain>, am_sandbox::Error>> {
        Box::pin(async move {
            let Some(app) = self.app() else { return Ok(None) };
            let Ok(id) = bson::oid::ObjectId::parse_str(account) else { return Ok(None) };
            let Ok(Some(user)) = app.find_one(collection::USERS, doc! { "_id": id }).await else { return Ok(None) };
            let chosen = chosen_of(&user);
            let Some(using) = chosen.get(runtime).map(|chosen| chosen.using.clone()).filter(|using| !using.is_empty())
            else {
                return Ok(None);
            };
            let toolchain = app.native_languages.ready(runtime, &using, patience).await.map_err(|said| {
                am_sandbox::Error::Start(format!(
                    "{said}. Its native code runs on it as the Sandbox Settings of the account say : install it again there, or choose another version."
                ))
            })?;
            Ok(Some(toolchain))
        })
    }
}

/// Starts the languages of the native code of this server : what the admins want is installed now and looked at again
/// every minute and whenever a server says that it changed ; what was left half done is removed first.
pub fn start(app: &Arc<App>) {
    if app.agent.is_some() {
        return;
    }
    let languages = Arc::clone(&app.native_languages);
    let store_root = languages.store.root().to_path_buf();
    tokio::task::spawn_blocking(move || Store::new(store_root).tidy());
    let state = Arc::downgrade(app);
    crate::background::forever("the languages of the native code", move || {
        let (state, soon) = (state.clone(), Arc::clone(&languages));
        async move {
            use futures_util::StreamExt as _;
            let mut every = tokio::time::interval(LOOK_EVERY);
            every.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                let Some(app) = state.upgrade() else { return };
                let subscribed = app.events.subscribe(&[CHANNEL]).await;
                drop(app);
                let Some(mut messages) = subscribed else {
                    // Without Redis, the look of every minute.
                    every.tick().await;
                    let Some(app) = state.upgrade() else { return };
                    Arc::clone(&app.native_languages).reconcile(&app).await;
                    continue;
                };
                loop {
                    tokio::select! {
                        _ = every.tick() => {
                            let Some(app) = state.upgrade() else { return };
                            Arc::clone(&app.native_languages).reconcile(&app).await;
                        }
                        () = soon.soon.notified() => {
                            let state = state.clone();
                            tokio::spawn(async move {
                                tokio::time::sleep(Duration::from_secs(5)).await;
                                if let Some(app) = state.upgrade() {
                                    Arc::clone(&app.native_languages).reconcile(&app).await;
                                }
                            });
                        }
                        message = messages.next() => {
                            let Some(message) = message else { break };
                            let Some(app) = state.upgrade() else { return };
                            let text: String = message.get_payload().unwrap_or_default();
                            let said: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
                            if said.get("kind").and_then(serde_json::Value::as_str) == Some("retry") {
                                let at = |name: &str| said.get(name).and_then(serde_json::Value::as_str).unwrap_or_default().to_owned();
                                app.native_languages.forget_failure(&at("id"), &at("version"));
                            }
                            let languages = Arc::clone(&app.native_languages);
                            tokio::spawn(async move { languages.reconcile(&app).await });
                        }
                    }
                }
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
        }
    });
}

// ───────────────────────────── the pages ─────────────────────────────

/// `GET /api/sites/sandbox/native-languages` : the languages, what the admin chose, and where every server stands.
///
/// # Errors
///
/// What the database throws.
pub async fn overview(app: &Arc<App>, user: &Document) -> Result<Document, Thrown> {
    let platform = app.native_languages.platform;
    let languages: Vec<Bson> = catalog::LANGUAGES
        .iter()
        .map(|language| {
            let entry = doc! {
                "id": language.id,
                "name": language.name,
                "family": language.family.name(),
                "what": language.what,
                "program": language.program,
                "oldest": language.oldest,
                "recommended": language.recommended,
                "from": language.from,
                "homepage": language.homepage,
                "packages": language.packages,
            };
            Bson::Document(entry)
        })
        .collect();
    let chosen: Document = chosen_of(user)
        .into_iter()
        .map(|(id, chosen)| (id, Bson::Document(doc! { "versions": chosen.versions, "use": chosen.using })))
        .collect();
    let boards = app.native_languages.boards(app).await;
    let ids: Vec<String> = boards.iter().map(|board| board.server.clone()).collect();
    let described = crate::servers::described(app, &ids).await;
    let mut servers = Document::new();
    for board in boards {
        let name = described.get(&board.server).map_or_else(
            || if board.server == app.server.id { app.server.name.clone() } else { board.server.clone() },
            |server| server.name.clone(),
        );
        let mut document = bson_of(&board).as_document().cloned().unwrap_or_default();
        document.insert("name", name);
        servers.insert(board.server, document);
    }
    Ok(doc! {
        "server": &app.server.id,
        "platform": platform.map(|platform| platform.to_string()).unwrap_or_default(),
        "folder": app.native_languages.store.root().display().to_string(),
        "languages": languages,
        "chosen": chosen,
        "servers": servers,
        "mostVersions": i64::try_from(MOST_VERSIONS).unwrap_or(8),
    })
}

/// `GET /api/sites/sandbox/native-languages/releases?language=&refresh=` : the releases of a language for this
/// server's platform, the newest first.
///
/// # Errors
///
/// A language API Maker does not know, a publisher which could not be reached.
pub async fn releases_page(app: &Arc<App>, id: &str, refresh: bool) -> Result<Document, Thrown> {
    let Some(language) = catalog::get(id) else {
        return Err(Thrown::bad_request(format!("'{id}' is no language of the native code.")));
    };
    let platform = app.native_languages.platform;
    let releases = app.native_languages.releases(app, id, refresh).await.map_err(|error| {
        Thrown::bad_request(format!("The releases of {} could not be read : {error}", language.name))
    })?;
    let listed = bson_of(&releases);
    Ok(doc! {
        "language": id,
        "platform": platform.map(|platform| platform.to_string()).unwrap_or_default(),
        "releases": listed,
    })
}

/// `POST /api/sites/sandbox/native-languages/retry` `{ language, version }` : every server forgets that the install of
/// a version failed, and tries it again.
///
/// # Errors
///
/// A language API Maker does not know, or a version which is none.
pub async fn retry(app: &Arc<App>, id: &str, version: &str) -> Result<Document, Thrown> {
    if catalog::get(id).is_none() || !version::is_valid(version) {
        return Err(Thrown::bad_request(format!("'{id}' '{version}' is no version of a language of the native code.")));
    }
    app.native_languages.forget_failure(id, version);
    tell(app, &serde_json::json!({ "kind": "retry", "id": id, "version": version })).await;
    let languages = Arc::clone(&app.native_languages);
    let state = Arc::clone(app);
    tokio::spawn(async move { languages.reconcile(&state).await });
    Ok(doc! { "language": id, "version": version })
}

#[cfg(test)]
mod live_tests;
#[cfg(test)]
mod tests;
