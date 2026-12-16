//! Project mode : the items of an account are the files of a folder (`api_maker/src` of an app, design section 3, "The
//! files are the truth"). The engine is the local client of its own folder : no git, no web socket, no sync token.
//!
//! - **At start** the folder is read into the account ([`Files::load`]) : each part (`src/<part>/`) is saved with the
//!   reader of the local client ([`crate::git::local::save_folders`]), the parts in the order a pull saves them. An
//!   item of a part the folder has, which the folder has no folder for, is deleted : the files are the truth.
//! - **Then the folder is watched** ([`Files::watch`]) : every second its files are compared with what was last seen
//!   (size, time, then a digest of what changed). The folders of the items which changed are saved, the ones which
//!   went are deleted, as a local client sends them. A file still being written (changed in the last moment) waits
//!   for the next look.
//! - **A save in the admin panel is written back** ([`written_back`]) : the files of the item as the server writes them
//!   for a local client ([`crate::git::files::files_of_item`]), its folder exactly (a file the folder has no more is
//!   removed) ; after a removal or a rename, every part again ([`crate::git::local_client_data`]).
//!
//! What the engine wrote or read is remembered by its digest : a file the engine wrote is not read back as a change.
//! Only `src/` is written, never a path which leaves it.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use bson::{Bson, Document, doc};
use parking_lot::{Mutex, RwLock};
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};

use crate::app::App;
use crate::git::kinds::{REPO, SRC, SyncType};

/// How often the folder is looked at.
const EVERY: Duration = Duration::from_secs(1);
/// A file changed more recently than this may still be being written : it waits for the next look.
const SETTLING: Duration = Duration::from_millis(300);
/// The most files of a folder which are read (a folder of packages put in `src/` by mistake is not read whole).
const MOST_FILES: usize = 20_000;
/// The parts, in the order they are saved : what others refer to first (instances, schemas, groups), the code they
/// share, then the items, then the settings and hooks of what is there by then.
pub const ORDER: [SyncType; 23] = [
    SyncType::Instances,
    SyncType::Schemas,
    SyncType::Groups,
    SyncType::AuthProviders,
    SyncType::UtilityClasses,
    SyncType::CustomApis,
    SyncType::Events,
    SyncType::EventsWs,
    SyncType::Schedulers,
    SyncType::ProcessInitializers,
    SyncType::DbMigrations,
    SyncType::InstanceApiSettings,
    SyncType::SystemApiSettings,
    SyncType::InstanceHooks,
    SyncType::DatabaseHooks,
    SyncType::CollectionHooks,
    SyncType::InstanceApiHooks,
    SyncType::SystemApiHooks,
    SyncType::TestCases,
    SyncType::ApiTestingStates,
    SyncType::LogProfiles,
    SyncType::ApiUsers,
    SyncType::AdminUser,
];

/// What is known of a file : its size, its time, the digest of its bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Seen {
    len: u64,
    modified: Option<SystemTime>,
    digest: [u8; 32],
}

/// The digest of bytes.
fn digest_of(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

/// What the last load and the changes since said, for the panel.
#[derive(Debug, Clone, Default)]
pub struct Report {
    /// When the folder was read at start, in milliseconds.
    pub loaded_at: i64,
    /// The items saved, by part.
    pub saved: BTreeMap<String, usize>,
    /// The items deleted at start, by part.
    pub deleted: BTreeMap<String, usize>,
    /// What could not be saved, in words.
    pub errors: Vec<String>,
    /// The changes of the folder since, the last first (at most 50).
    pub changes: Vec<Value>,
    /// Whether the folder is watched.
    pub watching: bool,
}

impl Report {
    /// The report as the panel reads it.
    #[must_use]
    pub fn shown(&self) -> Value {
        json!({
            "loadedAt": self.loaded_at,
            "saved": self.saved,
            "deleted": self.deleted,
            "errors": self.errors,
            "changes": self.changes,
            "watching": self.watching,
        })
    }

    fn changed(&mut self, what: Value) {
        self.changes.insert(0, what);
        self.changes.truncate(50);
    }
}

/// The folder of a project and the account its items are saved into.
#[derive(Debug)]
pub struct Files {
    /// The project folder (`api_maker/`) : its `src/` holds the items.
    pub folder: PathBuf,
    /// What is known of each file of `src/`, by its path from the folder (`src/groups/anon/anon.yaml`).
    known: Mutex<BTreeMap<String, Seen>>,
    /// What the load and the changes since said.
    report: RwLock<Report>,
    /// Held while the folder is read or written : a look of the watcher never sees half of a write-back.
    busy: tokio::sync::Mutex<()>,
}

impl Files {
    /// The files of a project folder.
    #[must_use]
    pub fn new(folder: &Path) -> Self {
        Self {
            folder: folder.to_path_buf(),
            known: Mutex::new(BTreeMap::new()),
            report: RwLock::new(Report::default()),
            busy: tokio::sync::Mutex::new(()),
        }
    }

    /// What the load and the changes since said.
    #[must_use]
    pub fn report(&self) -> Report {
        self.report.read().clone()
    }

    /// The files of `src/` as they are now : their paths from the folder, with what is known of each.
    fn scan(&self) -> BTreeMap<String, (PathBuf, u64, Option<SystemTime>)> {
        let mut found = BTreeMap::new();
        let root = self.folder.join(SRC);
        let mut waiting = vec![root];
        while let Some(folder) = waiting.pop() {
            let Ok(entries) = std::fs::read_dir(&folder) else { continue };
            for entry in entries.filter_map(Result::ok) {
                let path = entry.path();
                let Ok(kind) = entry.file_type() else { continue };
                let name = entry.file_name().to_string_lossy().into_owned();
                // What tools leave beside the files : never items.
                if name.starts_with('.') || name == "node_modules" {
                    continue;
                }
                if kind.is_dir() {
                    waiting.push(path);
                } else if kind.is_file() {
                    let Some(relative) = relative_of(&self.folder, &path) else { continue };
                    let metadata = entry.metadata().ok();
                    found.insert(
                        relative,
                        (
                            path,
                            metadata.as_ref().map_or(0, std::fs::Metadata::len),
                            metadata.and_then(|metadata| metadata.modified().ok()),
                        ),
                    );
                    if found.len() >= MOST_FILES {
                        return found;
                    }
                }
            }
        }
        found
    }

    /// Reads `src/` into the account `user` (of the admin `admin`), part by part, and deletes the items of the parts the
    /// folder has which it has no folder for.
    pub async fn load(&self, app: &Arc<App>, user: &Arc<Document>, admin: &Arc<Document>) -> Report {
        let _busy = self.busy.lock().await;
        let scanned = self.scan();
        let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        {
            let mut known = self.known.lock();
            known.clear();
            for (relative, (path, len, modified)) in &scanned {
                let Ok(bytes) = std::fs::read(path) else { continue };
                known.insert(relative.clone(), Seen { len: *len, modified: *modified, digest: digest_of(&bytes) });
                files.insert(relative.clone(), bytes);
            }
        }
        let mut report = Report { loaded_at: chrono::Utc::now().timestamp_millis(), ..Report::default() };
        let by_part = by_part(&files);
        let mut renewed: BTreeSet<SyncType> = BTreeSet::new();
        for kind in ORDER {
            let Some(items) = by_part.get(&kind) else { continue };
            let sent = sent_files(&files, items);
            let applied = save(app, user, kind, sent).await;
            report.errors.extend(errors_of(applied.message.as_ref()));
            report.saved.insert(kind.folder().to_owned(), items.len());
            if applied.everything {
                renewed.insert(kind);
            }
            self.guids_back(app, user, admin, &applied.saved).await;
        }
        // The items of the parts the folder has, which it has no folder for : the files are the truth.
        match crate::git::rendered(app, user, admin, &ORDER.into_iter().collect()).await {
            Ok(rendered) => {
                for (kind, gone) in gone_items(&by_part, &rendered) {
                    let deleted = delete(app, user, kind, &gone).await;
                    report.errors.extend(errors_of(deleted.message.as_ref()));
                    report.deleted.insert(kind.folder().to_owned(), gone.len());
                }
            }
            Err(error) => report.errors.push(format!(
                "the items of the account could not be compared with the folder : {}",
                crate::system::indexes::said(&error)
            )),
        }
        drop(_busy);
        // An item which got a guid of its own (a new item has none) is written back with it.
        if !renewed.is_empty() {
            self.write_everything(app, user, admin, Some(&renewed)).await;
        }
        *self.report.write() = report.clone();
        report
    }

    /// One look at the folder : the folders of the items which changed are saved, the ones which went are deleted.
    /// Gives what changed, in words.
    pub async fn look(&self, app: &Arc<App>, user: &Arc<Document>, admin: &Arc<Document>) -> Vec<Value> {
        let _busy = self.busy.lock().await;
        let scanned = self.scan();
        let now = SystemTime::now();
        let mut changed: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        let mut gone: BTreeSet<String> = BTreeSet::new();
        {
            let mut known = self.known.lock();
            for (relative, (path, len, modified)) in &scanned {
                let before = known.get(relative).copied();
                if before.is_some_and(|seen| seen.len == *len && seen.modified == *modified) {
                    continue;
                }
                // Still being written : the next look.
                if modified.and_then(|modified| now.duration_since(modified).ok()).is_some_and(|age| age < SETTLING) {
                    continue;
                }
                let Ok(bytes) = std::fs::read(path) else { continue };
                let digest = digest_of(&bytes);
                known.insert(relative.clone(), Seen { len: *len, modified: *modified, digest });
                if before.is_some_and(|seen| seen.digest == digest) {
                    continue;
                }
                changed.insert(relative.clone(), bytes);
            }
            let went: Vec<String> = known.keys().filter(|relative| !scanned.contains_key(*relative)).cloned().collect();
            for relative in went {
                known.remove(&relative);
                gone.insert(relative);
            }
        }
        if changed.is_empty() && gone.is_empty() {
            return Vec::new();
        }
        let mut said = Vec::new();
        // The items whose files changed are sent whole : every file of their folders as they are now.
        let current: BTreeMap<String, Vec<u8>> = {
            let touched = item_folders(changed.keys().chain(gone.iter()));
            scanned
                .iter()
                .filter(|(relative, _)| touched.iter().any(|folder| in_folder(relative, folder)))
                .filter_map(|(relative, (path, _, _))| std::fs::read(path).ok().map(|bytes| (relative.clone(), bytes)))
                .collect()
        };
        let present = by_part(&current);
        for kind in ORDER {
            if let Some(items) = present.get(&kind) {
                let applied = save(app, user, kind, sent_files(&current, items)).await;
                let errors = errors_of(applied.message.as_ref());
                self.guids_back(app, user, admin, &applied.saved).await;
                said.push(json!({
                    "at": chrono::Utc::now().timestamp_millis(), "part": kind.folder(), "saved": items.iter().collect::<Vec<_>>(),
                    "errors": errors,
                }));
            }
        }
        // The folders of items which have no file left : the items are deleted.
        let mut went_items: BTreeMap<SyncType, BTreeSet<String>> = BTreeMap::new();
        for folder in item_folders(gone.iter()) {
            if current.keys().any(|relative| in_folder(relative, &folder)) {
                continue;
            }
            if let Some(kind) = part_of(&folder) {
                went_items.entry(kind).or_default().insert(folder);
            }
        }
        for (kind, folders) in went_items {
            let applied = delete(app, user, kind, &folders).await;
            said.push(json!({
                "at": chrono::Utc::now().timestamp_millis(), "part": kind.folder(), "deleted": folders.iter().collect::<Vec<_>>(),
                "errors": errors_of(applied.message.as_ref()),
            }));
        }
        let mut report = self.report.write();
        for what in &said {
            report.changed(what.clone());
        }
        said
    }

    /// Watches the folder until the server stops : a look every second ([`Files::look`]).
    pub fn watch(self: &Arc<Self>, app: &Arc<App>, user: Arc<Document>, admin: Arc<Document>) {
        let (files, app) = (Arc::clone(self), Arc::clone(app));
        self.report.write().watching = true;
        tokio::spawn(async move {
            let mut every = tokio::time::interval(EVERY);
            every.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                every.tick().await;
                for what in files.look(&app, &user, &admin).await {
                    tracing::info!(change = %what, "project : a change of api_maker/src was saved");
                }
            }
        });
    }

    /// Writes files of the account into `src/` : `rendered` are the files as the server writes them for a local client
    /// (`/repo/src/…`). Each folder of an item they hold is written exactly : a file the folder has no more is
    /// removed. With `parts`, every item folder of those parts which `rendered` has not is removed too.
    pub async fn write(&self, rendered: &Document, parts: Option<&BTreeSet<SyncType>>) -> usize {
        let _busy = self.busy.lock().await;
        self.write_locked(rendered, parts)
    }

    /// [`Files::write`], for who holds the folder already.
    fn write_locked(&self, rendered: &Document, parts: Option<&BTreeSet<SyncType>>) -> usize {
        let mut wanted: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        for (path, file) in rendered {
            let Some(relative) = path.strip_prefix(&format!("{REPO}/")) else { continue };
            if !is_safe(relative) {
                continue;
            }
            let content = match file {
                Bson::Document(file) => file.get_str("content").unwrap_or_default().to_owned(),
                _ => continue,
            };
            wanted.insert(relative.to_owned(), am_value::base64::decode_like_node(&content));
        }
        let folders = item_folders(wanted.keys());
        let scanned = self.scan();
        let mut written = 0;
        let mut known = self.known.lock();
        for (relative, bytes) in &wanted {
            let digest = digest_of(bytes);
            if known.get(relative).is_some_and(|seen| seen.digest == digest) && scanned.contains_key(relative) {
                continue;
            }
            let path = self.folder.join(relative);
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if std::fs::write(&path, bytes).is_ok() {
                written += 1;
                let metadata = std::fs::metadata(&path).ok();
                known.insert(
                    relative.clone(),
                    Seen {
                        len: metadata.as_ref().map_or(0, std::fs::Metadata::len),
                        modified: metadata.and_then(|metadata| metadata.modified().ok()),
                        digest,
                    },
                );
            }
        }
        // A file of a written folder which the item has no more, and with `parts`, the folders of items gone.
        let gone_folders: BTreeSet<String> = parts
            .map(|parts| {
                item_folders(scanned.keys())
                    .into_iter()
                    .filter(|folder| part_of(folder).is_some_and(|kind| parts.contains(&kind)))
                    .filter(|folder| !folders.contains(folder))
                    .collect()
            })
            .unwrap_or_default();
        for relative in scanned.keys() {
            let in_written = folders.iter().any(|folder| in_folder(relative, folder)) && !wanted.contains_key(relative);
            let in_gone = gone_folders.iter().any(|folder| in_folder(relative, folder));
            if (in_written || in_gone) && std::fs::remove_file(self.folder.join(relative)).is_ok() {
                known.remove(relative);
                written += 1;
            }
        }
        drop(known);
        for folder in gone_folders {
            let _ = std::fs::remove_dir_all(self.folder.join(&folder));
        }
        written
    }

    /// The items a save from the folder made or changed, written back when their files on the disk have no guid yet :
    /// a new item gets one when it is saved, and its next save must find it by it. An item which has its guid is left
    /// as the person wrote it.
    async fn guids_back(
        &self,
        app: &Arc<App>,
        user: &Arc<Document>,
        admin: &Arc<Document>,
        saved: &[(Option<crate::sites::models::Model>, Bson)],
    ) -> usize {
        let mut written = 0;
        for (model, id) in saved {
            let Some(model) = model else { continue };
            let Some(rendered) = crate::git::files::files_of_item(app, *model, user, admin, id).await else { continue };
            // The files of the items of the folder only : what is written for an item may hold its whole part, and
            // an item the account has and the folder has not is never written here (the reading deletes it from the
            // account, for a part the folder has).
            let of_the_folder = |path: &str| {
                path.strip_prefix(&format!("{REPO}/"))
                    .and_then(item_folder)
                    .is_some_and(|folder| self.folder.join(&folder).is_dir())
            };
            let rendered: Document = rendered.into_iter().filter(|(path, _)| of_the_folder(path)).collect();
            let lacks_guid = rendered.keys().filter(|path| path.ends_with(crate::git::kinds::YAML)).any(|path| {
                let Some(relative) = path.strip_prefix(&format!("{REPO}/")) else { return false };
                let Ok(on_disk) = std::fs::read_to_string(self.folder.join(relative)) else { return false };
                !on_disk.lines().any(|line| line.trim_start().starts_with("guid:"))
            });
            if lacks_guid {
                written += self.write_locked(&rendered, None);
            }
        }
        written
    }

    /// Writes every item of the account again, or the ones of `parts` ([`Files::write`]).
    pub async fn write_everything(
        &self,
        app: &Arc<App>,
        user: &Arc<Document>,
        admin: &Arc<Document>,
        parts: Option<&BTreeSet<SyncType>>,
    ) -> usize {
        // The account is read once the folder is free : a write-back asked while the folder was being read (the saves
        // of the reading itself) writes the account as the reading left it, never an item it removed.
        let _busy = self.busy.lock().await;
        let rendered = match crate::git::rendered(app, user, admin, &ORDER.into_iter().collect()).await {
            Ok(rendered) => rendered,
            Err(error) => {
                tracing::warn!(
                    "project : the items of the account were not written to the folder : {}",
                    crate::system::indexes::said(&error)
                );
                return 0;
            }
        };
        let every: BTreeSet<SyncType> = ORDER.into_iter().collect();
        let parts = parts.unwrap_or(&every);
        let only: Document = rendered
            .into_iter()
            .filter(|(path, _)| {
                path.strip_prefix(&format!("{REPO}/")).and_then(part_of).is_some_and(|kind| parts.contains(&kind))
            })
            .collect();
        self.write_locked(&only, Some(parts))
    }
}

/// A path of a file below a folder, from it, with `/` : `None` for what is not below it.
fn relative_of(folder: &Path, path: &Path) -> Option<String> {
    let inside = path.strip_prefix(folder).ok()?;
    let parts: Vec<String> = inside.components().map(|part| part.as_os_str().to_string_lossy().into_owned()).collect();
    Some(parts.join("/"))
}

/// Whether a path from the folder stays in `src/` : no part empty, `.` or `..`, no backslash or control character.
#[must_use]
pub fn is_safe(relative: &str) -> bool {
    let Some(inside) = relative.strip_prefix(&format!("{SRC}/")) else { return false };
    !inside.is_empty()
        && inside.split('/').all(|part| {
            !part.is_empty() && part != "." && part != ".." && !part.chars().any(|c| c == '\\' || c.is_control())
        })
}

/// The part of a path from the folder (`src/groups/anon/anon.yaml` : the groups), when it is one the engine saves.
fn part_of(relative: &str) -> Option<SyncType> {
    let inside = relative.strip_prefix(&format!("{SRC}/"))?;
    let folder = inside.split('/').next()?;
    SyncType::of_folder(folder).filter(|kind| ORDER.contains(kind))
}

/// The folder of the item of a path : `src/<part>/<item>`, or `src/<part>` for a part whose files are its own
/// (`src/admin_user/data.yaml`).
fn item_folder(relative: &str) -> Option<String> {
    let kind = part_of(relative)?;
    let inside = relative
        .strip_prefix(&format!("{SRC}/{}/", kind.folder()))
        .or_else(|| relative.strip_prefix(&format!("{SRC}/{}/", kind.name())))?;
    let mut steps = inside.split('/');
    let first = steps.next()?;
    let base = relative[..relative.len() - inside.len()].trim_end_matches('/').to_owned();
    if kind == SyncType::AdminUser || steps.next().is_none() {
        return Some(base);
    }
    Some(format!("{base}/{first}"))
}

/// The folders of the items of some paths.
fn item_folders<'a>(paths: impl Iterator<Item = &'a String>) -> BTreeSet<String> {
    paths.filter_map(|relative| item_folder(relative)).collect()
}

/// Whether a path is in a folder.
fn in_folder(relative: &str, folder: &str) -> bool {
    relative == folder || relative.strip_prefix(folder).is_some_and(|rest| rest.starts_with('/'))
}

/// The item folders of each part of some files.
fn by_part(files: &BTreeMap<String, Vec<u8>>) -> BTreeMap<SyncType, BTreeSet<String>> {
    let mut parts: BTreeMap<SyncType, BTreeSet<String>> = BTreeMap::new();
    for relative in files.keys() {
        if let (Some(kind), Some(folder)) = (part_of(relative), item_folder(relative)) {
            parts.entry(kind).or_default().insert(folder);
        }
    }
    parts
}

/// The files of some item folders as a local client sends them : `/repo/src/…` → `{ encoding, content }`.
fn sent_files(files: &BTreeMap<String, Vec<u8>>, folders: &BTreeSet<String>) -> Document {
    let mut sent = Document::new();
    for (relative, bytes) in files {
        if folders.iter().any(|folder| in_folder(relative, folder)) {
            sent.insert(
                format!("{REPO}/{relative}"),
                doc! { "encoding": "base64", "content": am_value::base64::encode(bytes) },
            );
        }
    }
    sent
}

/// The item folders of the parts the folder has, which the account has and the folder has not.
fn gone_items(
    on_disk: &BTreeMap<SyncType, BTreeSet<String>>,
    rendered: &Document,
) -> BTreeMap<SyncType, BTreeSet<String>> {
    let mut gone: BTreeMap<SyncType, BTreeSet<String>> = BTreeMap::new();
    let account = item_folders(
        rendered
            .keys()
            .filter_map(|path| path.strip_prefix(&format!("{REPO}/")).map(str::to_owned))
            .collect::<Vec<_>>()
            .iter(),
    );
    for folder in account {
        let Some(kind) = part_of(&folder) else { continue };
        // A part the folder does not have is left as the account has it ; the account itself is never deleted.
        let Some(present) = on_disk.get(&kind) else { continue };
        if kind == SyncType::AdminUser || present.contains(&folder) {
            continue;
        }
        gone.entry(kind).or_default().insert(folder);
    }
    gone
}

/// Saves the item folders of a part as the local client sends them.
async fn save(app: &Arc<App>, user: &Arc<Document>, kind: SyncType, files: Document) -> crate::git::local::Applied {
    let asked = doc! { "category": kind.folder(), "folderChangedOnLocalSystem": files };
    crate::git::local::save_folders(app, user, &asked).await
}

/// Deletes the items of some folders of a part, as the local client asks it.
async fn delete(
    app: &Arc<App>,
    user: &Arc<Document>,
    kind: SyncType,
    folders: &BTreeSet<String>,
) -> crate::git::local::Applied {
    let deleted: Vec<Bson> = folders.iter().map(|folder| Bson::String(format!("{REPO}/{folder}"))).collect();
    let asked = doc! { "category": kind.folder(), "deletedFolders": deleted };
    crate::git::local::delete_folders(app, user, &asked).await
}

/// The errors a message of the local client says, in words.
fn errors_of(message: Option<&Document>) -> Vec<String> {
    message
        .and_then(|message| message.get_array("errors").ok())
        .into_iter()
        .flatten()
        .filter_map(|error| error.as_document().and_then(|error| error.get_str("message").ok()).map(str::to_owned))
        .collect()
}

/// The account of a path, made when there is none : an admin without a password anyone knows (the panel is opened
/// with a one-time link), with what every new account gets but the sample data (its items are the files of the app).
/// Waits while the server makes the users it comes with and their defaults (so that nothing of them is saved while
/// the folder is read), and for the first admin of the installation, for at most a minute.
///
/// # Errors
///
/// When the account can not be read or made.
pub async fn ensure_account(app: &Arc<App>, api_path: &str, name: &str) -> Result<Arc<Document>, String> {
    let said = |error: crate::error::Thrown| crate::system::indexes::said(&error);
    app.supabase.wait_for_users(crate::startup::DEFAULT_USERS_LOCK_HOLD).await;
    for _ in 0..60 {
        if let Some(found) = app.account_of_path(api_path).await.map_err(said)? {
            return Ok(found);
        }
        let people = app.meta.database().collection::<Document>(crate::app::collection::USERS);
        let any_admin = people.find_one(doc! { "userType": "ADMIN" }).await.map_err(|error| error.to_string())?;
        if any_admin.is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    if let Some(found) = app.account_of_path(api_path).await.map_err(said)? {
        return Ok(found);
    }
    make_account(app, api_path, name).await?;
    app.meta.cache().invalidate_all();
    app.account_of_path(api_path).await.map_err(said)?.ok_or_else(|| format!("the account {api_path} was not made"))
}

/// Makes the admin account of a path, as the first admin of an installation is made.
async fn make_account(app: &Arc<App>, api_path: &str, name: &str) -> Result<(), String> {
    use crate::sites::generic;
    use crate::sites::models::Model;
    // Nobody knows it : the panel is opened with a one-time link.
    let password = format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple());
    let encrypted = app.encrypt_for_database(&password).map_err(|error| error.to_string())?;
    let mut user = Bson::Document(doc! {
        "email": format!("{api_path}@project.local"),
        "name": name,
        "password": encrypted,
        "userType": "ADMIN",
        "apiPath": api_path,
        "active": true,
    });
    crate::sites::hooks::common::guid_if_missing(&mut user);
    let stored = generic::new_document(Model::Users, &user).map_err(|thrown| format!("{thrown:?}"))?;
    let people = app.meta.database().collection::<Document>(crate::app::collection::USERS);
    people.insert_one(&stored).await.map_err(|error| error.to_string())?;
    generic::written(app, Model::Users).await;
    let person = am_models::model(crate::app::collection::USERS)
        .map_or_else(|| stored.clone(), |model| am_models::json_of(&model, &stored));
    // No sample data : the account's items are the files of the app.
    if let Err(thrown) = crate::sites::hooks::users_created(app, &person, false).await {
        tracing::warn!(?thrown, "project : the defaults of the account {api_path} could not be made");
    }
    if let Err(error) = crate::sites::hooks::default_secrets(app).await {
        tracing::warn!(%error, "project : the default secret of the account {api_path} could not be made");
    }
    tracing::info!("project : the account {api_path} was made");
    Ok(())
}

/// After a save or a removal in the admin panel of the account of the project : its files written back into the
/// folder (`everything` : a removal or a rename, every part again ; else the folder of the item).
pub async fn written_back(
    app: &Arc<App>,
    files: &Files,
    model: crate::sites::models::Model,
    user: &Arc<Document>,
    admin: &Arc<Document>,
    id: Option<&Bson>,
    everything: bool,
) {
    let written = match (everything, id) {
        (false, Some(id)) => {
            // The item is read once the folder is free, as [`Files::write_everything`] reads the account.
            let _busy = files.busy.lock().await;
            match crate::git::files::files_of_item(app, model, user, admin, id).await {
                Some(rendered) => files.write_locked(&rendered, None),
                None => 0,
            }
        }
        _ => files.write_everything(app, user, admin, None).await,
    };
    if written > 0 {
        files.report.write().changed(json!({
            "at": chrono::Utc::now().timestamp_millis(), "written": written, "from": "panel",
            "part": crate::git::kind_of(model).map(SyncType::folder),
        }));
    }
}

#[cfg(test)]
#[path = "project_files_tests.rs"]
mod tests;
