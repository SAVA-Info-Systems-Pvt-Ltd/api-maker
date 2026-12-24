//! Project mode : the items of an account are the files of a folder (`api_maker/src` of an app, design section 3, "The
//! files are the truth"). The engine is the local client of its own folder : no git, no web socket, no sync token.
//!
//! - **At start** the folder is read into the account ([`Files::load`]), part by part (`src/<part>/`) in the order a
//!   pull saves them. An item whose files say what the account holds is left as it is : a start which finds the items
//!   as they were writes nothing. The others are saved where they are ([`crate::git::local::save_project_folders`]) :
//!   every process of an app shares the store, and an item deleted to be made again would be missing for the others
//!   for a moment. An item of a part the folder has, which the folder has no folder for, is deleted : the files are the
//!   truth. A part in the folder of the name a repository written before gave it (`src/Groups`) is moved to its folder
//!   of today (`src/groups`) first : the engine compares and writes back the items there.
//! - **Then the folder is watched** ([`Files::watch`]) : every second its files are compared with what was last seen
//!   (size, time, then a digest of what changed). The folders of the items which changed are saved where they are,
//!   the ones which went are deleted, as a local client sends them. A file still being written (changed in the last
//!   moment) waits for the next look.
//! - **A save in the admin panel is written back** ([`written_back`]) : the files of the item as the server writes them
//!   for a local client ([`crate::git::files::files_of_item`]), its folder exactly (a file the folder has no more is
//!   removed) ; after a removal or a rename, every part again ([`crate::git::local_client_data`]).
//!
//! What the engine wrote or read is remembered by its digest : a file the engine wrote is not read back as a change.
//! Only `src/` is written, never a path which leaves it.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use bson::{Bson, Document, doc};
use parking_lot::{Mutex, RwLock};
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};

use am_value::js::value::{is_truthy, to_text};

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
    /// The items of the folder read into the account, by part : saved, or found as the account has them.
    pub saved: BTreeMap<String, usize>,
    /// Of them, the items which were written into the account at start (new, or changed since), by part.
    pub written: BTreeMap<String, usize>,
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
            "written": self.written,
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

    /// The parts the folder has under the names a repository written before gave them (`src/Groups`,
    /// `src/Custom APIs`), moved to the folders of today (`src/groups`, `src/custom_apis`) : the engine compares and
    /// writes back the items in the folders of today, and an item has one folder. When the folder of today is there too,
    /// the item folders of the one of before go into it, but one it has already : that one stays where it is, and is
    /// said. With `now`, a folder a file of which changed in the last moment waits (it may still be being copied).
    /// Gives what could not be moved, and the parts which still have a folder of before.
    fn to_folders_of_today(&self, now: Option<SystemTime>) -> (Vec<String>, BTreeSet<SyncType>) {
        let src = self.folder.join(SRC);
        let parts = names_in(&src);
        let mut said = Vec::new();
        let mut left = BTreeSet::new();
        for kind in ORDER {
            let (before, today) = (kind.name(), kind.folder());
            if before == today || parts.get(before) != Some(&true) {
                continue;
            }
            let both = parts.get(today) == Some(&true);
            let moves: Vec<(String, String)> = if both {
                names_in(&src.join(before))
                    .into_keys()
                    .map(|item| (format!("{before}/{item}"), format!("{today}/{item}")))
                    .collect()
            } else {
                // Where the names of files do not tell cases apart, `Groups` and `groups` are one folder : it is renamed.
                vec![(before.to_owned(), today.to_owned())]
            };
            for (from, to) in moves {
                let settling = now.is_some_and(|now| {
                    newest_in(&src.join(&from))
                        .and_then(|newest| now.duration_since(newest).ok())
                        .is_some_and(|age| age < SETTLING)
                });
                if settling {
                    left.insert(kind);
                    continue;
                }
                if both && src.join(&to).exists() {
                    said.push(format!(
                        "`{SRC}/{from}` stays where it is : `{SRC}/{to}` is there already. Move it, or remove one of them."
                    ));
                    left.insert(kind);
                    continue;
                }
                match std::fs::rename(src.join(&from), src.join(&to)) {
                    Ok(()) => self.moved(&format!("{SRC}/{from}"), &format!("{SRC}/{to}")),
                    // Moved by another process of the app meanwhile.
                    Err(_) if !src.join(&from).exists() => {}
                    Err(error) => {
                        said.push(format!("`{SRC}/{from}` could not be moved to `{SRC}/{to}` : {error}"));
                        left.insert(kind);
                    }
                }
            }
            // The folder of before goes once its items went : what tools leave beside the files may keep it.
            if both {
                let _ = std::fs::remove_dir(src.join(before));
            }
        }
        (said, left)
    }

    /// What is known of the files of a folder which was moved, known by their paths of now : a move is no change.
    fn moved(&self, from: &str, to: &str) {
        let inside = format!("{from}/");
        let mut known = self.known.lock();
        if let Some(seen) = known.remove(from) {
            known.insert(to.to_owned(), seen);
        }
        let paths: Vec<String> = known
            .range(inside.clone()..)
            .take_while(|(path, _)| path.starts_with(&inside))
            .map(|(path, _)| path.clone())
            .collect();
        for path in paths {
            if let Some(seen) = known.remove(&path) {
                known.insert(format!("{to}/{}", &path[inside.len()..]), seen);
            }
        }
    }

    /// The items saved from folders of other names than the ones the engine writes for them (a name changed in a YAML, a
    /// folder named otherwise), moved to theirs : the folder is renamed, and its files are written as the server writes
    /// them (what the item has no more goes). Else the folder of such an item would be missing, and the next start would
    /// delete it. When the folder of that name is another one, the item stays where it is.
    async fn to_their_folders(
        &self,
        app: &Arc<App>,
        user: &Arc<Document>,
        admin: &Arc<Document>,
        kind: SyncType,
        done: &crate::git::local::ProjectSave,
    ) {
        let Ok(writer) = crate::git::written(app, user, admin, &BTreeSet::from([kind])).await else { return };
        let folder_of: HashMap<String, String> =
            rows_of(&writer.status).into_iter().map(|(folder, id)| (to_text(&id), folder)).collect();
        for from in &done.saved {
            let Some(to) = done.rows.get(from).and_then(|id| folder_of.get(id)) else { continue };
            if to == from {
                continue;
            }
            let (old, new) = (self.folder.join(from), self.folder.join(to));
            if !new.exists() {
                if std::fs::rename(&old, &new).is_err() {
                    continue;
                }
                self.moved(from, to);
            } else if !same_file(&old, &new) {
                continue;
            }
            // Where the names of files do not tell cases apart, `Admins` is the folder `admins` : written in place, it
            // takes the name wanted ([`Files::fit_cases`]).
            let inside = format!("{REPO}/{to}/");
            let files: Document = writer
                .fs
                .walked()
                .into_iter()
                .filter(|(path, _)| path.starts_with(&inside))
                .map(|(path, bytes)| {
                    (path.clone(), Bson::Document(doc! { "content": am_value::base64::encode(bytes) }))
                })
                .collect();
            self.write_locked(&files, None);
        }
    }

    /// Each path of the disk (`there`, from the folder) which differs from a wanted one by its case only, and is the same
    /// folder or file (where the names of files do not tell cases apart), renamed to the wanted one. Gives whether one
    /// was renamed.
    fn fit_cases(&self, wanted: &BTreeSet<String>, there: &BTreeSet<String>) -> bool {
        let by_case: HashMap<String, &String> = there.iter().map(|path| (path.to_lowercase(), path)).collect();
        let mut renamed = false;
        for path in wanted.iter().filter(|path| !there.contains(*path)) {
            let Some(other) = by_case.get(&path.to_lowercase()) else { continue };
            let (from, to) = (self.folder.join(other.as_str()), self.folder.join(path));
            if same_file(&from, &to) && std::fs::rename(&from, &to).is_ok() {
                self.moved(other, path);
                renamed = true;
            }
        }
        renamed
    }

    /// Reads `src/` into the account `user` (of the admin `admin`), part by part, and deletes the items of the parts the
    /// folder has which it has no folder for. An item whose files say what the account holds is not written. A part in
    /// the folder of the name a repository written before gave it is moved to its folder of today first.
    pub async fn load(&self, app: &Arc<App>, user: &Arc<Document>, admin: &Arc<Document>) -> Report {
        let _busy = self.busy.lock().await;
        let (unmoved, left) = self.to_folders_of_today(None);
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
        let mut report =
            Report { loaded_at: chrono::Utc::now().timestamp_millis(), errors: unmoved, ..Report::default() };
        let by_part = by_part(&files);
        let saved = self.save_folders(app, user, admin, &files, &by_part).await;
        for (kind, items) in &by_part {
            report.saved.insert(kind.folder().to_owned(), items.len());
        }
        for (kind, folders) in &saved.written {
            report.written.insert(kind.folder().to_owned(), folders.len());
        }
        report.errors.extend(saved.errors.iter().map(|(_, error)| error.clone()));
        // The items of the parts the folder has, which it has no folder for : the files are the truth. When nothing was
        // written, the account and the folder are as they were read before. Else both are read again : an item may have
        // moved to its folder ([`Files::to_their_folders`]), and the row a folder was saved into is there.
        let compared = if saved.written.is_empty() {
            Ok((by_part.clone(), saved.account.values().flatten().cloned().collect(), BTreeMap::new()))
        } else {
            crate::git::written(app, user, admin, &ORDER.into_iter().collect()).await.map(|writer| {
                let account = folders_of_rendered(writer.fs.walked().into_iter().map(|(path, _)| path));
                (folders_by_part(self.scan().keys()), account, rows_of(&writer.status))
            })
        };
        match compared {
            Ok((on_disk, account, rows)) => {
                // A part which still has a folder of before is not compared : the items of either are its items.
                for (kind, gone) in gone_of(&on_disk, &account).into_iter().filter(|(kind, _)| !left.contains(kind)) {
                    let gone: BTreeSet<String> = gone
                        .into_iter()
                        .filter(|folder| !rows.get(folder).is_some_and(|id| saved.rows.contains(&to_text(id))))
                        .collect();
                    if gone.is_empty() {
                        continue;
                    }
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
        // An item which was renamed, or got a guid of its own (a new item has none), is written back with it.
        if !saved.renewed.is_empty() {
            self.write_everything(app, user, admin, Some(&saved.renewed)).await;
        }
        *self.report.write() = report.clone();
        report
    }

    /// Saves item folders into the account, part by part in [`ORDER`] : `files` holds every file of the folders to save
    /// (paths from the folder), `on_disk` every item folder of the disk, by part. An item whose files say what the
    /// account holds ([`as_written`]) is left as it is. The others are saved where their items are
    /// ([`crate::git::local::save_project_folders`]) : nothing is deleted to be made again.
    async fn save_folders(
        &self,
        app: &Arc<App>,
        user: &Arc<Document>,
        admin: &Arc<Document>,
        files: &BTreeMap<String, Vec<u8>>,
        on_disk: &BTreeMap<SyncType, BTreeSet<String>>,
    ) -> Saved {
        let mut saved = Saved::default();
        let mut parts = by_part(files);
        for kind in ORDER {
            let Some(folders) = parts.remove(&kind) else { continue };
            // The part as the account has it now : the files of each of its items, and the row each was written from.
            let (account, rows, before) = match crate::git::written(app, user, admin, &BTreeSet::from([kind])).await {
                Ok(writer) => {
                    let account: BTreeMap<String, Vec<u8>> = writer
                        .fs
                        .walked()
                        .into_iter()
                        .filter_map(|(path, bytes)| {
                            Some((path.strip_prefix(&format!("{REPO}/"))?.to_owned(), bytes.clone()))
                        })
                        .collect();
                    saved.account.insert(kind, item_folders(account.keys()));
                    (account, rows_of(&writer.status), writer.fs)
                }
                // Every item of the part is saved then, found by its guid.
                Err(error) => {
                    tracing::warn!(
                        "project : {} could not be read from the account, each of its items is saved : {}",
                        kind.folder(),
                        crate::system::indexes::said(&error)
                    );
                    (BTreeMap::new(), BTreeMap::new(), crate::git::memfs::MemFs::new())
                }
            };
            let changed: BTreeSet<String> =
                folders.into_iter().filter(|folder| !as_written(files, &account, folder)).collect();
            if changed.is_empty() {
                continue;
            }
            // The rows of the other item folders of the part on the disk are theirs.
            let taken: HashSet<String> = on_disk
                .get(&kind)
                .into_iter()
                .flatten()
                .filter(|folder| !changed.contains(*folder))
                .filter_map(|folder| rows.get(folder))
                .map(to_text)
                .collect();
            let rows: HashMap<String, Bson> =
                rows.into_iter().map(|(folder, id)| (format!("{REPO}/{folder}"), id)).collect();
            let sent = sent_files(files, &changed);
            let done = crate::git::local::save_project_folders(app, user, kind, &sent, before, &rows, &taken).await;
            saved.errors.extend(errors_of(done.applied.message.as_ref()).into_iter().map(|error| (kind, error)));
            if done.applied.everything {
                saved.renewed.insert(kind);
            }
            if !done.saved.is_empty() {
                self.to_their_folders(app, user, admin, kind, &done).await;
            }
            self.guids_back(app, user, admin, &done.applied.saved).await;
            saved.rows.extend(done.rows.into_values());
            saved.written.insert(kind, changed);
        }
        saved
    }

    /// One look at the folder : the folders of the items which changed are saved, the ones which went are deleted.
    /// Gives what changed, in words.
    pub async fn look(&self, app: &Arc<App>, user: &Arc<Document>, admin: &Arc<Document>) -> Vec<Value> {
        let _busy = self.busy.lock().await;
        // What can not be moved is said once, by the next start, not at every look.
        let _ = self.to_folders_of_today(Some(SystemTime::now()));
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
        // Every item folder on the disk : the rows of the ones which did not change are theirs.
        let saved = self.save_folders(app, user, admin, &current, &folders_by_part(scanned.keys())).await;
        for kind in ORDER {
            let written = saved.written.get(&kind);
            let errors: Vec<&String> =
                saved.errors.iter().filter(|(of, _)| *of == kind).map(|(_, error)| error).collect();
            if written.is_some() || !errors.is_empty() {
                said.push(json!({
                    "at": chrono::Utc::now().timestamp_millis(), "part": kind.folder(),
                    "saved": written.into_iter().flatten().collect::<Vec<_>>(), "errors": errors,
                }));
            }
        }
        // The folders of items which have no file left : the items are deleted.
        let mut went_items: BTreeMap<SyncType, BTreeSet<String>> = BTreeMap::new();
        for folder in item_folders(gone.iter()) {
            if current.keys().any(|relative| in_folder(relative, &folder)) || in_other_folder(&folder, &scanned) {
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
        // Where the names of files do not tell cases apart, a folder or a file whose name differs from a wanted one by
        // its case only is that one : it takes the name wanted (the folders first), and nothing written is then removed
        // as another one.
        let mut scanned = self.scan();
        if self.fit_cases(&folders, &item_folders(scanned.keys())) {
            scanned = self.scan();
        }
        if self.fit_cases(&wanted.keys().cloned().collect(), &scanned.keys().cloned().collect()) {
            scanned = self.scan();
        }
        let wanted_by_case: HashMap<String, &String> = wanted.keys().map(|path| (path.to_lowercase(), path)).collect();
        let written_by_case: HashMap<String, &String> =
            folders.iter().map(|path| (path.to_lowercase(), path)).collect();
        let is_one_of = |relative: &String, by_case: &HashMap<String, &String>| {
            by_case.get(&relative.to_lowercase()).is_some_and(|wanted| {
                *wanted != relative && same_file(&self.folder.join(relative), &self.folder.join(wanted))
            })
        };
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
        // Only in the folders of today of the parts : one of before left beside them is the person's to move, and where
        // the names of files do not tell cases apart, `src/Groups/x` is the folder `src/groups/x` just written.
        let gone_folders: BTreeSet<String> = parts
            .map(|parts| {
                item_folders(scanned.keys())
                    .into_iter()
                    .filter(|folder| {
                        part_of(folder).is_some_and(|kind| {
                            parts.contains(&kind) && in_folder(folder, &format!("{SRC}/{}", kind.folder()))
                        })
                    })
                    .filter(|folder| !folders.contains(folder))
                    .collect()
            })
            .unwrap_or_default();
        for relative in scanned.keys() {
            let in_written = folders.iter().any(|folder| in_folder(relative, folder)) && !wanted.contains_key(relative);
            let in_gone = gone_folders.iter().any(|folder| in_folder(relative, folder));
            // Still a wanted file under another case (it could not take the name wanted) : that file.
            if (in_written || in_gone)
                && !is_one_of(relative, &wanted_by_case)
                && std::fs::remove_file(self.folder.join(relative)).is_ok()
            {
                known.remove(relative);
                written += 1;
            }
        }
        drop(known);
        for folder in gone_folders.iter().filter(|folder| !is_one_of(folder, &written_by_case)) {
            let _ = std::fs::remove_dir_all(self.folder.join(folder));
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

/// The entries of a folder by their names, each with whether it is a folder : not what tools leave beside the files.
fn names_in(folder: &Path) -> BTreeMap<String, bool> {
    let Ok(entries) = std::fs::read_dir(folder) else { return BTreeMap::new() };
    entries
        .filter_map(Result::ok)
        .map(|entry| {
            let is_folder = entry.file_type().is_ok_and(|kind| kind.is_dir());
            (entry.file_name().to_string_lossy().into_owned(), is_folder)
        })
        .filter(|(name, _)| !name.starts_with('.') && name != "node_modules")
        .collect()
}

/// When the file of a folder which changed last changed (what tools leave beside the files aside).
fn newest_in(folder: &Path) -> Option<SystemTime> {
    let mut newest = None;
    let mut waiting = vec![folder.to_path_buf()];
    while let Some(folder) = waiting.pop() {
        for (name, is_folder) in names_in(&folder) {
            let path = folder.join(name);
            if is_folder {
                waiting.push(path);
            } else {
                newest = newest.max(std::fs::metadata(&path).and_then(|metadata| metadata.modified()).ok());
            }
        }
    }
    newest
}

/// Whether the item of an item folder (`src/<part>/<item>`) has a folder of the other name of its part on the disk too
/// (`scanned` : the files) : one of before left beside the one of today, or the other way round. Its item is there.
fn in_other_folder<T>(folder: &str, scanned: &BTreeMap<String, T>) -> bool {
    let steps: Vec<&str> = folder.split('/').collect();
    let (Some(kind), [_, part, item]) = (part_of(folder), steps.as_slice()) else { return false };
    let other = if *part == kind.folder() { kind.name() } else { kind.folder() };
    let inside = format!("{SRC}/{other}/{item}/");
    other != *part && scanned.range(inside.clone()..).next().is_some_and(|(relative, _)| relative.starts_with(&inside))
}

/// Whether two paths are one file or folder : where the names of files do not tell cases apart, `admins` is `Admins`.
fn same_file(one: &Path, other: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        matches!(
            (std::fs::metadata(one), std::fs::metadata(other)),
            (Ok(one), Ok(other)) if one.dev() == other.dev() && one.ino() == other.ino()
        )
    }
    #[cfg(not(unix))]
    {
        one.exists() && other.exists() && one.to_string_lossy().to_lowercase() == other.to_string_lossy().to_lowercase()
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
    folders_by_part(files.keys())
}

/// The item folders of each part of some paths.
fn folders_by_part<'a>(paths: impl Iterator<Item = &'a String>) -> BTreeMap<SyncType, BTreeSet<String>> {
    let mut parts: BTreeMap<SyncType, BTreeSet<String>> = BTreeMap::new();
    for relative in paths {
        if let (Some(kind), Some(folder)) = (part_of(relative), item_folder(relative)) {
            parts.entry(kind).or_default().insert(folder);
        }
    }
    parts
}

/// What a save of item folders did ([`Files::save_folders`]).
#[derive(Debug, Default)]
struct Saved {
    /// The item folders whose items were written (new, or changed since the account had them), by part.
    written: BTreeMap<SyncType, BTreeSet<String>>,
    /// What could not be saved, in words, with its part.
    errors: Vec<(SyncType, String)>,
    /// The parts written to the folder again : an item was renamed, or got a guid of its own.
    renewed: BTreeSet<SyncType>,
    /// The item folders of the account before the saves, by part, for the parts which were read.
    account: BTreeMap<SyncType, BTreeSet<String>>,
    /// The rows the saved folders were saved into, or found to be when their save failed, as texts : they are there.
    rows: BTreeSet<String>,
}

/// Whether the files of an item folder say what the account's item is written as (`account` : its files as the server
/// writes them, paths from the folder) : the same files, each one the same bytes, or a YAML which reads the same
/// (another order of its keys, comments, quotes). The dates of a row are the database's : a YAML is read without them,
/// as the reader reads it.
fn as_written(files: &BTreeMap<String, Vec<u8>>, account: &BTreeMap<String, Vec<u8>>, folder: &str) -> bool {
    let inside = format!("{folder}/");
    let (mine, written) = (files_in(files, &inside), files_in(account, &inside));
    mine.len() == written.len()
        && mine.iter().zip(&written).all(|((path, bytes), (other, theirs))| {
            path == other && (bytes == theirs || (path.ends_with(crate::git::kinds::YAML) && same_yaml(bytes, theirs)))
        })
}

/// The files whose paths begin with `inside`, in the order of their paths.
fn files_in<'a>(all: &'a BTreeMap<String, Vec<u8>>, inside: &str) -> Vec<(&'a String, &'a Vec<u8>)> {
    all.range(inside.to_owned()..).take_while(|(relative, _)| relative.starts_with(inside)).collect()
}

/// Whether two YAML texts say the same values, without the dates of a row.
fn same_yaml(mine: &[u8], theirs: &[u8]) -> bool {
    let read = |bytes: &[u8]| match am_value::yaml_parse::parse(&String::from_utf8_lossy(bytes)) {
        Ok(Bson::Document(mut item)) => {
            item.remove("createdAt");
            item.remove("updatedAt");
            Some(Bson::Document(item))
        }
        Ok(other) => Some(other),
        Err(_) => None,
    };
    matches!((read(mine), read(theirs)), (Some(mine), Some(theirs)) if mine == theirs)
}

/// The row each item folder of the account was written from (`itemObjectIdMain` of its files), by the folder (paths
/// from the folder).
pub(crate) fn rows_of(status: &HashMap<String, Document>) -> BTreeMap<String, Bson> {
    let mut rows = BTreeMap::new();
    for (path, status) in status {
        let Some(folder) = path.strip_prefix(&format!("{REPO}/")).and_then(item_folder) else { continue };
        if let Some(id) = status.get("itemObjectIdMain").filter(|id| is_truthy(id)) {
            rows.insert(folder, crate::git::write::lean(id.clone()));
        }
    }
    rows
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

/// The item folders of files the server writes for a local client (`/repo/src/…`), paths from the folder.
fn folders_of_rendered<'a>(paths: impl Iterator<Item = &'a String>) -> BTreeSet<String> {
    let paths: Vec<String> =
        paths.filter_map(|path| path.strip_prefix(&format!("{REPO}/")).map(str::to_owned)).collect();
    item_folders(paths.iter())
}

/// The item folders of the parts the folder has, which the account has (`account` : its item folders) and the folder
/// has not.
fn gone_of(
    on_disk: &BTreeMap<SyncType, BTreeSet<String>>,
    account: &BTreeSet<String>,
) -> BTreeMap<SyncType, BTreeSet<String>> {
    let mut gone: BTreeMap<SyncType, BTreeSet<String>> = BTreeMap::new();
    for folder in account {
        let Some(kind) = part_of(folder) else { continue };
        // A part the folder does not have is left as the account has it ; the account itself is never deleted.
        let Some(present) = on_disk.get(&kind) else { continue };
        if kind == SyncType::AdminUser || present.contains(folder) {
            continue;
        }
        gone.entry(kind).or_default().insert(folder.clone());
    }
    gone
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
