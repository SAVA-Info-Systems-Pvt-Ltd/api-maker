//! The history of one item in git, and an older version of it put back (`GitHistoryUtils`).
//!
//! The branch is cloned deeper than for the status (50 commits unless asked, at most 1000), the commits which
//! changed the folder of the item are found as `git.log` of isomorphic-git finds them, and the files of the folder
//! are read in each. The version in the database is written by the very writer a commit uses, so the two can be
//! compared file by file.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use bson::{Bson, Document, doc};

use am_git::{Commit, Kind, Oid, Repo};
use am_value::js::value::{is_truthy, to_number, to_text, trim};

use super::kinds::{REPO, SRC, SyncType, VERSIONS};
use super::memfs::{MemFs, basename, join};
use super::write::{Writer, lean, lean_document};
use crate::app::App;
use crate::error::Thrown;
use crate::sites::models::Model;

/// The commits cloned when none are asked for (`defaultDepth`).
const DEFAULT_DEPTH: i64 = 50;
/// The most commits cloned (`maxDepth`).
const MAX_DEPTH: i64 = 1000;
/// A file bigger than this is not sent (`maxFileSize`).
pub(crate) const MAX_FILE_SIZE: usize = 512 * 1024;
/// Once the contents add up to this, older versions are sent without them (`maxTotalContentSize`).
pub(crate) const MAX_TOTAL_CONTENT: usize = 12 * 1024 * 1024;
/// The mode of a submodule in a tree : no file of the folder.
pub(crate) const SUBMODULE_MODE: &str = "160000";
/// The most objects followed from a tag down to its tree.
const MOST_PEELED: usize = 16;

/// What is known of a kind of item (`IGitHistoryConfig`).
#[derive(Debug, Clone, Copy)]
pub struct Config {
    /// The part.
    pub kind: SyncType,
    /// The model of its rows.
    pub model: Model,
    /// It is one folder, not a folder per item (the user).
    pub single_folder: bool,
}

/// `getConfig` : the kinds whose items have a history.
///
/// # Errors
///
/// `The git history is not available for '<kind>'.` for the others.
pub fn config_of(kind_name: &Bson) -> Result<Config, Thrown> {
    let kind = kind_name.as_str().and_then(SyncType::of_name).filter(|kind| {
        !matches!(
            kind,
            SyncType::AutoIncrements
                | SyncType::AmTypes
                | SyncType::DbInterfaces
                | SyncType::EditorConfigFile
                | SyncType::GitIgnoreFile
                | SyncType::TsConfig
                | SyncType::PackageJson
                | SyncType::LocalClient
                | SyncType::LocalClientConfigSample
                | SyncType::AgentsMd
                | SyncType::AgentsSkills
                | SyncType::ClaudeSkills
        )
    });
    let Some((kind, model)) = kind.and_then(|kind| super::model_of(kind).map(|model| (kind, model))) else {
        return Err(Thrown::Errors(vec![doc! {
            "code": 400,
            "message": format!("The git history is not available for '{}'.", to_text(kind_name)),
            "action": "Add a case for it in \"GitHistoryUtils.getConfig\" to enable it.",
        }]));
    };
    Ok(Config { kind, model, single_folder: kind == SyncType::AdminUser })
}

fn bad_request(message: &str) -> Thrown {
    Thrown::Errors(vec![doc! { "code": 400, "message": message }])
}

/// `getItem` : the row of the item, by its id or by its guid, of the user (the user itself for the user), read
/// from the database.
async fn item_of(app: &App, user: &Document, config: Config, id: &Bson, guid: &Bson) -> Result<Document, Thrown> {
    if !is_truthy(id) && !is_truthy(guid) {
        return Err(bad_request("Please provide the id or the guid of the item."));
    }
    let mut filter = if is_truthy(id) {
        doc! { "_id": id.clone() }
    } else {
        doc! { "guid": guid.clone() }
    };
    if config.model != Model::Users {
        filter.insert("user", user.get("_id").cloned().unwrap_or(Bson::Undefined));
    }
    let mut filter = crate::sites::generic::cast_filter(config.model, &filter)?;
    if config.model == Model::Users {
        // The user of a repository is the user itself : the id or the guid of another one names nothing here.
        filter = doc! { "$and": [filter, { "_id": user.get("_id").cloned().unwrap_or(Bson::Null) }] };
    }
    let documents = crate::sites::generic::documents(app, config.model).await;
    let found = documents.find_one(filter).await.map_err(crate::engine::mongo::exception)?;
    let Some(found) = found else {
        let by = if is_truthy(id) { format!("id '{}'", to_text(id)) } else { format!("guid '{}'", to_text(guid)) };
        return Err(Thrown::Errors(vec![doc! {
            "code": 400,
            "message": format!("Can not find '{}' with {by}.", config.kind.name()),
            "action": "Please save it first, the history is available only for a saved item.",
        }]));
    };
    Ok(lean_document(found))
}

/// `getDepth`
pub(crate) fn depth_of(depth: &Bson) -> i64 {
    let asked = to_number(depth).floor();
    if asked.is_nan() || asked < 1.0 {
        return DEFAULT_DEPTH;
    }
    if asked >= 1000.0 {
        return MAX_DEPTH;
    }
    #[expect(clippy::cast_possible_truncation, reason = "between 1 and the most commits")]
    let asked = asked as i64;
    asked
}

/// A writer of the files of the user into a tree.
fn writer_of<'a>(app: &'a Arc<App>, fs: MemFs, user: &Document, admin: &Document) -> Writer<'a> {
    Writer {
        app,
        fs,
        status: HashMap::new(),
        user: lean_document(user.clone()),
        admin: lean_document(admin.clone()),
        old_admin_user: None,
    }
}

/// The administrator of the user (`getAdminUserOfUser`).
async fn admin_of(app: &Arc<App>, user: &Document) -> Result<Document, Thrown> {
    let admin = crate::sites::hooks::local_client::admin_of(app, &Arc::new(user.clone())).await?;
    Ok(admin.map(|admin| Document::clone(&admin)).unwrap_or_default())
}

/// The folder of an item in the repository (`getFolderNameOfItem`), and the name of its YAML file when it is not the
/// name of the folder (`getFolderAndYamlNameOfDBRow`).
struct Folder {
    /// The name of the folder of the item, empty for a kind of one folder.
    name: String,
    /// `src/<kind>/<name>`
    path: String,
    /// The folders a row of hooks is in today, one per hook ([`super::hooks`]) : its files are named
    /// `<folder>/<file>` when there are more than one. Empty for the other items, which are `path`.
    hooks: Vec<String>,
    /// The folders the item had in the commits of a repository written before the folders were named as they are
    /// today (`src/Custom APIs/<name>`, the folder of the row of a hook), when they are other ones : the history of
    /// the item goes on there.
    before: Vec<String>,
    /// A hook asked alone : its files in the folder of its row, in the commits written before it had a folder of
    /// its own.
    hook: Option<HookInRow>,
    /// The name of the YAML file of the row, when it is not the name of the folder.
    yaml: Option<String>,
}

/// A hook asked alone ([`Folder::hook`]).
struct HookInRow {
    /// Its id.
    id: String,
    /// Its list : its files were in `pre-hooks` or `post-hooks` of the folder of its row.
    list: super::hooks::List,
    /// The names its files had there : its name as it is, and as a folder takes it.
    stems: Vec<String>,
    /// The name of its folder today, which names its files.
    folder: String,
}

impl HookInRow {
    /// The name a file of the folder of the row of the hook has in the folder of the hook today : `pre-hooks/Check
    /// it.ts` is `Check_it.ts`; a file of another hook, or of the row, is none.
    fn file_of_today(&self, path: &str) -> Option<String> {
        let inside = path.strip_prefix(&format!("{}/", self.list.folder()))?;
        // `<name>.<extension>`.
        if inside.contains('/') {
            return None;
        }
        let at = inside.rfind('.').filter(|at| *at > 0)?;
        let (stem, extension) = (&inside[..at], &inside[at..]);
        self.stems.iter().any(|name| name == stem).then(|| format!("{}{extension}", self.folder))
    }
}

impl Folder {
    /// The folders the item is in today.
    fn today(&self) -> Vec<&str> {
        if self.hooks.is_empty() { vec![self.path.as_str()] } else { self.hooks.iter().map(String::as_str).collect() }
    }
}

async fn folder_of(
    app: &Arc<App>,
    user: &Document,
    config: Config,
    item: &Document,
    hook_id: &Bson,
) -> Result<Folder, Thrown> {
    let writer = writer_of(app, MemFs::new(), user, &Document::new());
    let (named, yaml) = writer.name_and_yaml_name(config.model, &mut item.clone()).await?;
    if super::hooks::is_model(config.model) {
        return hook_folders(&writer, config, item, &named, hook_id).await;
    }
    let (named, name) = if config.single_folder {
        (String::new(), String::new())
    } else {
        (named.clone(), super::kinds::folder_name(&named))
    };
    let in_kind = |kind: &str, name: &str| if name.is_empty() { join(&[SRC, kind]) } else { join(&[SRC, kind, name]) };
    let path = in_kind(config.kind.folder(), &name);
    let before = Some(in_kind(config.kind.name(), &named)).filter(|before| *before != path).into_iter().collect();
    Ok(Folder { name, path, hooks: Vec::new(), before, hook: None, yaml })
}

/// The folders of a row of hooks : one per hook today, or the one of the hook asked (`hook_id`); before, the folder
/// of the row (its name or its guid, `named`, and its place as it was named before July 2026, `<instance> --
/// <database> -- <table>`), in the folder of its part of today and of before.
async fn hook_folders(
    writer: &Writer<'_>,
    config: Config,
    item: &Document,
    named: &str,
    hook_id: &Bson,
) -> Result<Folder, Thrown> {
    use super::hooks;
    let rows =
        writer.rows(config.model, &doc! { "user": writer.user.get("_id").cloned().unwrap_or(Bson::Null) }).await?;
    let names = hooks::folders(config.model, &rows);
    let id = hooks::id_of(item);
    let at = rows.iter().position(|row| hooks::id_of(row) == id);
    let mut placed: Vec<&hooks::Placed> = at.map(|at| names.of_row(at).collect()).unwrap_or_default();
    let place: Vec<String> = hooks::place_keys(config.model)
        .iter()
        .filter_map(|key| item.get(*key).filter(|value| is_truthy(value)).map(to_text))
        .collect();
    let mut before: Vec<String> = Vec::new();
    for old in [named.to_owned(), place.join(" -- ")] {
        for part in [config.kind.folder(), config.kind.name()] {
            for name in [old.clone(), super::kinds::folder_name(&old)] {
                let path = join(&[SRC, part, &name]);
                if !old.is_empty() && !before.contains(&path) {
                    before.push(path);
                }
            }
        }
    }
    let mut hook = None;
    let wanted = to_text(hook_id);
    if is_truthy(hook_id) && !wanted.is_empty() {
        placed.retain(|placed| placed.hook_id == wanted);
        let Some(one) = placed.first() else {
            return Err(bad_request(&format!("Can not find the hook '{wanted}' in '{}'.", config.kind.name())));
        };
        let of_list = hooks::hooks_of(&rows[one.row], one.list);
        let raw = of_list.get(one.position).and_then(|hook| hook.get("name")).map(to_text).unwrap_or_default();
        let mut stems = vec![raw.clone()];
        if super::kinds::folder_name(&raw) != raw {
            stems.push(super::kinds::folder_name(&raw));
        }
        hook = Some(HookInRow { id: wanted, list: one.list, stems, folder: one.folder.clone() });
    }
    let today: Vec<String> = placed.iter().map(|placed| join(&[SRC, config.kind.folder(), &placed.folder])).collect();
    let name = match &hook {
        Some(hook) => hook.folder.clone(),
        None => place.join(" -- "),
    };
    // A row without hooks has no folder today : its history is the one of the folder it had.
    let path = today.first().cloned().unwrap_or_else(|| before.first().cloned().unwrap_or_default());
    before.retain(|old| !today.contains(old));
    Ok(Folder { name, path, hooks: today, before, hook, yaml: None })
}

/// The commits which changed the folders of an item, newest first : the ones of its folders of today, then the ones
/// of the folders it had before.
fn commits_of(repo: &Repo, folder: &Folder) -> Vec<(Oid, Commit)> {
    let mut paths = folder.today();
    paths.extend(folder.before.iter().map(String::as_str));
    let mut commits = commits_of_folder(repo, paths[0]);
    if paths.len() > 1 {
        for path in &paths[1..] {
            for (oid, commit) in commits_of_folder(repo, path) {
                if !commits.iter().any(|(known, _)| *known == oid) {
                    commits.push((oid, commit));
                }
            }
        }
        commits.sort_by_key(|(_, commit)| std::cmp::Reverse(commit.author.timestamp));
    }
    commits
}

/// The tree of the folder of an item in a commit : of its folder of today, else of the first folder it had before
/// which the commit has.
fn tree_in(repo: &Repo, oid: &str, folder: &Folder) -> Option<Oid> {
    folder_tree(repo, oid, &folder.path)
        .or_else(|| folder.before.iter().find_map(|before| folder_tree(repo, oid, before)))
}

/// `getContentsOfCommit` : the text of every file of the folder of an item in a commit, by its path in the folder,
/// wherever the commit has the folder; nothing when it is not there. A row of hooks in folders of its hooks : the
/// files of each by `<folder>/<file>` when they are more than one. A hook asked alone, in a commit which had it in the
/// folder of its row : its files there, as its folder names them today.
fn contents_in(repo: &Repo, oid: &str, folder: &Folder) -> Contents {
    let mut out = Vec::new();
    if folder.hooks.is_empty() {
        if let Some(tree) = tree_in(repo, oid, folder) {
            read_tree(repo, &tree, "", &mut out);
        }
        return out;
    }
    let today = folder.today();
    for path in &today {
        if let Some(tree) = folder_tree(repo, oid, path) {
            read_tree(repo, &tree, if today.len() > 1 { basename(path) } else { "" }, &mut out);
        }
    }
    if !out.is_empty() {
        return out;
    }
    let Some(tree) = folder.before.iter().find_map(|before| folder_tree(repo, oid, before)) else { return out };
    let mut of_row = Vec::new();
    read_tree(repo, &tree, "", &mut of_row);
    match &folder.hook {
        Some(hook) => {
            out.extend(
                of_row.into_iter().filter_map(|(path, text)| hook.file_of_today(&path).map(|path| (path, text))),
            );
        }
        None => out.extend(of_row),
    }
    out
}

/// `readFolderOfWorkingTree` of the folders the item is in today ([`contents_in`] of the tree of the working
/// folder).
fn read_today(fs: &MemFs, folder: &Folder) -> Contents {
    let today = folder.today();
    let mut out = Vec::new();
    for path in &today {
        let prefix = if folder.hooks.len() > 1 { basename(path).to_owned() } else { String::new() };
        walk(fs, &join(&[REPO, path]), &prefix, &mut out);
    }
    out
}

/// The name of the item the page shows : the name of its folder, the name of its kind for a kind of one folder.
fn name_of(config: Config, folder: &Folder) -> String {
    if folder.name.is_empty() { config.kind.name().to_owned() } else { folder.name.clone() }
}

/// `getItemGitHistory` : every version of the item in git, newest first, with the version in the database.
///
/// # Errors
///
/// An item which is not there, a kind without history, what the clone throws.
pub async fn history(
    app: &Arc<App>,
    user: &Document,
    kind: &Bson,
    id: &Bson,
    guid: &Bson,
    depth: &Bson,
    hook_id: &Bson,
) -> Result<Document, Thrown> {
    let config = config_of(kind)?;
    let item = item_of(app, user, config, id, guid).await?;
    let folder = folder_of(app, user, config, &item, hook_id).await?;
    let configured = user.get("gitUrlWithCredentials").is_some_and(is_truthy);
    let mut history = doc! {
        "gitSyncType": kind.clone(),
        "itemId": item.get("_id").cloned().unwrap_or(Bson::Undefined),
        "isGitConfigured": configured,
        "branch": user.get("gitBranch").cloned().map_or(Bson::Undefined, lean),
        "name": name_of(config, &folder),
        "folderPath": folder.path.as_str(),
        "files": [],
        "currentContents": {},
        "depth": depth_of(depth),
        "commitsScanned": 0,
        "isHistoryComplete": true,
        // Nothing to compare against until the history is read.
        "hasUncommittedChanges": true,
        "versions": [],
    };
    if configured {
        fill(app, user, config, &folder, &item, &mut history).await?;
    }
    Ok(history)
}

/// `fillHistory`
async fn fill(
    app: &Arc<App>,
    user: &Document,
    config: Config,
    folder: &Folder,
    item: &Document,
    history: &mut Document,
) -> Result<(), Thrown> {
    let admin = admin_of(app, user).await?;
    let depth = u32::try_from(depth_of(history.get("depth").unwrap_or(&Bson::Undefined))).unwrap_or(1);
    let url = super::clone::url_of(user, &app.settings.am.pass_db_encrypt_decrypt);
    let branch = user.get("gitBranch").and_then(Bson::as_str).filter(|branch| !branch.is_empty());
    let mut started = Instant::now();
    let cloned = super::clone::clone(url.as_deref(), branch, false, depth).await?;
    let repo = &cloned.repo;
    // `.git/shallow` is there when the clone stopped at the depth : older commits are still on the remote.
    history.insert("isHistoryComplete", repo.shallow.is_empty());
    let scanned =
        log(repo, None, false).map_err(|_| Thrown::exception("The commits of the branch could not be read."))?.len();
    history.insert("commitsScanned", i64::try_from(scanned).unwrap_or(i64::MAX));
    let commits = commits_of(repo, folder);
    let folder_of_today = folder.path.as_str();
    tracing::info!(
        "[GIT_HISTORY] : [{}ms] : {} version(s) of '{folder_of_today}' found in {scanned} commit(s).",
        started.elapsed().as_millis(),
        commits.len()
    );

    // The version of the database, written by the very writer the push uses into the emptied folder : a file the
    // branch still has but the database no longer makes shows up as removed.
    started = Instant::now();
    let mut fs = cloned.fs.clone();
    for path in folder.today() {
        fs.remove_all(&join(&[REPO, path]));
    }
    let mut writer = writer_of(app, fs, user, &admin);
    let mut find = doc! { "_id": item.get("_id").cloned().unwrap_or(Bson::Undefined) };
    if config.model != Model::Users {
        find.insert("user", lean(user.get("_id").cloned().unwrap_or(Bson::Undefined)));
    }
    writer.write_kind(config.kind, Some(find)).await?;
    let current = by_logical_path(&read_today(&writer.fs, folder));
    tracing::info!(
        "[GIT_HISTORY] : [{}ms] : The database version is written as {} file(s).",
        started.elapsed().as_millis(),
        current.len()
    );

    started = Instant::now();
    let mut total = size_of(&current);
    let mut versions: Vec<Document> = Vec::with_capacity(commits.len());
    // The newest version : its files, whether the item was deleted in it, whether its contents were left out.
    let mut latest: Option<(Contents, bool, bool)> = None;
    for (oid, commit) in &commits {
        let hex = oid.to_hex();
        let mut version = doc! {
            "oid": hex.as_str(),
            "shortOid": &hex[..7],
            "message": trim(&commit.message),
            "authorName": commit.author.name.as_str(),
            "authorEmail": commit.author.email.as_str(),
            "timestamp": commit.author.timestamp,
            // isomorphic-git counts the minutes west of UTC, as `Date.getTimezoneOffset` does.
            "timezoneOffset": -commit.author.offset_minutes,
            "parents": commit.parents.iter().map(|parent| Bson::String(parent.to_hex())).collect::<Vec<_>>(),
            "contents": {},
        };
        if total >= MAX_TOTAL_CONTENT {
            // One answer carries everything : the oldest versions are listed without their contents.
            version.insert("isContentOmitted", true);
            version.insert("isDeleted", false);
            latest.get_or_insert_with(|| (Vec::new(), false, true));
            versions.push(version);
            continue;
        }
        let contents = by_logical_path(&contents_in(repo, &hex, folder));
        let deleted = contents.is_empty();
        total += size_of(&contents);
        version.insert("contents", contents_document(&contents));
        version.insert("isDeleted", deleted);
        latest.get_or_insert((contents, deleted, false));
        versions.push(version);
    }
    tracing::info!(
        "[GIT_HISTORY] : [{}ms] : Contents of {} version(s) are read.",
        started.elapsed().as_millis(),
        versions.len()
    );

    history.insert("currentContents", contents_document(&current));
    history.insert("files", files_of(&current, &versions));
    // The clone is fresh : the newest version is what the branch has now.
    let uncommitted = match &latest {
        None => true,
        Some((contents, deleted, omitted)) => *deleted || *omitted || !same_contents(contents, &current),
    };
    history.insert("versions", versions);
    history.insert("hasUncommittedChanges", uncommitted);
    Ok(())
}

/// The files of a folder by their paths in it, in the order of the keys of the object of the Node.js backend.
pub(crate) type Contents = Vec<(String, String)>;

/// Why `git.log` stopped.
#[derive(Debug)]
enum LogError {
    /// The path is not there at the tip (`NotFoundError`).
    NotFound,
    /// Anything else : a commit which is not there, a part of the path which is a file.
    Other,
}

/// `git.log` of isomorphic-git (`_log`) : the commits from the tip back, the newest first by the time they were
/// committed. With `path`, only the commits which changed what the path is : the one before a change is kept, the
/// walk stops where the path is not there any more (`force` goes on).
fn log(repo: &Repo, path: Option<&str>, force: bool) -> Result<Vec<(Oid, Commit)>, LogError> {
    let head = repo.head.ok_or(LogError::NotFound)?;
    let mut commits: Vec<(Oid, Commit)> = Vec::new();
    let mut tips: Vec<(Oid, Commit)> = vec![(head, repo.commit(&head).map_err(|_| LogError::NotFound)?)];
    let mut last_file: Option<Oid> = None;
    let mut last_commit: Option<(Oid, Commit)> = None;
    let mut is_ok = false;
    while let Some((oid, commit)) = tips.pop() {
        if let Some(path) = path {
            match resolve_path(repo, &commit.tree, path)? {
                Some(found) => {
                    if let Some(last) = last_commit.take_if(|_| last_file != Some(found)) {
                        commits.push(last);
                    }
                    last_file = Some(found);
                    last_commit = Some((oid, commit.clone()));
                    is_ok = true;
                }
                None => {
                    if is_ok && last_file.is_some() {
                        if let Some(last) = last_commit.clone() {
                            commits.push(last);
                        }
                        if !force {
                            break;
                        }
                    }
                    if !force {
                        return Err(LogError::NotFound);
                    }
                    last_commit = Some((oid, commit.clone()));
                    is_ok = false;
                }
            }
        } else {
            commits.push((oid, commit.clone()));
        }
        if !repo.shallow.contains(&oid) {
            for parent in &commit.parents {
                let read = repo.commit(parent).map_err(|_| LogError::Other)?;
                if !tips.iter().any(|(known, _)| known == parent) {
                    tips.push((*parent, read));
                }
            }
        }
        if tips.is_empty() && is_ok && path.is_some() {
            commits.push((oid, commit));
        }
        // The oldest first : the newest is taken next.
        tips.sort_by_key(|(_, commit)| commit.committer.timestamp);
    }
    Ok(commits)
}

/// `getCommitsOfFolder` : the commits which changed the folder, newest first. The walk which stops where the folder
/// is not there comes first; `force` goes on past it, for a folder already gone from the tip.
pub(crate) fn commits_of_folder(repo: &Repo, folder: &str) -> Vec<(Oid, Commit)> {
    log(repo, Some(folder), false).or_else(|_| log(repo, Some(folder), true)).unwrap_or_else(|error| {
        tracing::info!("[GIT_HISTORY] : History of '{folder}' could not be read. {error:?}");
        Vec::new()
    })
}

/// The entries of a tree, `None` when the object is not there.
fn tree_entries(repo: &Repo, oid: &Oid) -> Option<Result<Vec<am_git::TreeEntry>, LogError>> {
    let object = repo.object(oid)?;
    if object.kind != Kind::Tree {
        return Some(Err(LogError::Other));
    }
    Some(am_git::object::parse_tree(&object.data).map_err(|_| LogError::Other))
}

/// `resolveFilepath` : the id of what a path is in a tree, `None` when it is not there.
fn resolve_path(repo: &Repo, tree: &Oid, path: &str) -> Result<Option<Oid>, LogError> {
    let mut at = *tree;
    let parts: Vec<&str> = path.split('/').collect();
    for (index, part) in parts.iter().enumerate() {
        let Some(entries) = tree_entries(repo, &at) else { return Ok(None) };
        let Some(entry) = entries?.into_iter().find(|entry| entry.name == *part) else { return Ok(None) };
        if index + 1 == parts.len() {
            return Ok(Some(entry.oid));
        }
        at = entry.oid;
    }
    Ok(None)
}

/// `resolveTree` : the tree of an object, a commit and an annotated tag peeled down to it.
fn tree_of_object(repo: &Repo, oid: &Oid) -> Option<Oid> {
    let mut at = *oid;
    // A tag of a tag of a commit is peeled in three steps : a chain of tags without an end is not followed.
    for _ in 0..MOST_PEELED {
        let object = repo.object(&at)?;
        at = match object.kind {
            Kind::Tree => return Some(at),
            Kind::Commit => Commit::parse(&object.data).ok()?.tree,
            Kind::Tag => {
                let text = String::from_utf8_lossy(&object.data);
                Oid::parse(text.lines().find_map(|line| line.strip_prefix("object "))?)?
            }
            Kind::Blob => return None,
        };
    }
    None
}

/// What a path is in a commit (a file or a folder) : the id of its object, `None` when the commit has nothing there.
/// The history of the files of an SSR website reads them so (`crate::ssr::history`).
pub(crate) fn object_at(repo: &Repo, oid: &str, path: &str) -> Option<Oid> {
    let root = tree_of_object(repo, &Oid::parse(oid)?)?;
    resolve_path(repo, &root, path).ok()?
}

/// `readTree({ oid, filepath })` : the tree of a folder in a commit, `None` when the folder is not there.
fn folder_tree(repo: &Repo, oid: &str, folder: &str) -> Option<Oid> {
    let root = tree_of_object(repo, &Oid::parse(oid)?)?;
    let found = resolve_path(repo, &root, folder).ok()??;
    tree_of_object(repo, &found)
}

/// `readTreeContents` : the files of a tree by their paths, the folders walked into as deep as files are kept
/// ([`am_git::MOST_FOLDERS`]).
fn read_tree(repo: &Repo, tree: &Oid, prefix: &str, out: &mut Contents) {
    read_tree_at(repo, tree, prefix, 0, out);
}

fn read_tree_at(repo: &Repo, tree: &Oid, prefix: &str, depth: usize, out: &mut Contents) {
    let Ok(entries) = repo.tree(tree) else { return };
    for entry in entries {
        let path = if prefix.is_empty() { entry.name.clone() } else { format!("{prefix}/{}", entry.name) };
        if entry.is_tree() {
            if depth < am_git::MOST_FOLDERS {
                read_tree_at(repo, &entry.oid, &path, depth + 1, out);
            }
        } else if entry.mode != SUBMODULE_MODE
            && let Ok(blob) = repo.blob(&entry.oid)
        {
            out.push((path, text_or_placeholder(blob)));
        }
    }
}

/// The text of a file, or what says it is too big to be sent.
fn text_or_placeholder(bytes: &[u8]) -> String {
    if bytes.len() > MAX_FILE_SIZE {
        #[expect(clippy::cast_precision_loss, reason = "the size of a file")]
        let kilobytes = (bytes.len() as f64 / 1024.0).round();
        return format!("// This file is {kilobytes} KB, which is too large to show here.");
    }
    String::from_utf8_lossy(bytes).into_owned()
}

/// `readFolderOfWorkingTree` : the files of a folder of the tree, by their paths in the folder.
#[cfg(test)]
fn read_folder(fs: &MemFs, folder: &str) -> Contents {
    let mut out = Vec::new();
    walk(fs, &join(&[REPO, folder]), "", &mut out);
    out
}

fn walk(fs: &MemFs, full: &str, relative: &str, out: &mut Contents) {
    for entry in fs.read_dir(full) {
        let path = if relative.is_empty() { entry.name.clone() } else { format!("{relative}/{}", entry.name) };
        let child = join(&[full, &entry.name]);
        if entry.is_folder {
            walk(fs, &child, &path, out);
        } else {
            out.push((path, fs.read(&child).map(text_or_placeholder).unwrap_or_default()));
        }
    }
}

/// `isInsideVersionsFolder` : a path in a `versions` folder, at any depth of the item.
fn in_versions(path: &str) -> bool {
    let parts: Vec<&str> = path.split('/').collect();
    parts[..parts.len() - 1].contains(&VERSIONS)
}

/// `getLogicalPath` : `versions/1.0.0/Hello.ts` is `Hello.ts`, the layout of old commits read as the one of today.
fn logical_path(path: &str) -> String {
    let mut parts: Vec<&str> = path.split('/').collect();
    let Some(at) = parts[..parts.len() - 1].iter().position(|part| *part == VERSIONS) else {
        return path.to_owned();
    };
    parts.drain(at..(at + 2).min(parts.len()));
    parts.join("/")
}

/// `getContentsByLogicalPath` : the files by their logical paths. The ones outside a versions folder take the
/// logical names, then the versions newest first; a second copy of a file keeps its own path.
fn by_logical_path(contents: &[(String, String)]) -> Contents {
    let mut order: Vec<usize> = (0..contents.len()).collect();
    order.sort_by(|left, right| {
        let (a, b) = (&contents[*left].0, &contents[*right].0);
        match (in_versions(a), in_versions(b)) {
            (false, true) => Ordering::Less,
            (true, false) => Ordering::Greater,
            _ => am_value::js::locale::compare(b, a, true),
        }
    });
    let mut out: Contents = Vec::with_capacity(contents.len());
    // Where each key is in `out`.
    let mut place_of: crate::FastMap<String, usize> = crate::FastMap::default();
    for at in order {
        let (path, text) = &contents[at];
        let logical = logical_path(path);
        let taken = logical != *path && place_of.contains_key(&logical);
        let key = if taken { path.clone() } else { logical };
        match place_of.get(&key) {
            Some(place) => out[*place].1.clone_from(text),
            None => {
                place_of.insert(key.clone(), out.len());
                out.push((key, text.clone()));
            }
        }
    }
    // The keys of an object : the ones which are array indexes first, ascending.
    let (mut indexes, others): (Contents, Contents) =
        out.into_iter().partition(|(key, _)| am_value::json::array_index(key).is_some());
    indexes.sort_by_key(|(key, _)| am_value::json::array_index(key));
    indexes.into_iter().chain(others).collect()
}

pub(crate) fn contents_document(contents: &[(String, String)]) -> Document {
    contents.iter().map(|(path, text)| (path.clone(), Bson::String(text.clone()))).collect()
}

/// `getSizeOfContents` : the length of the texts in JavaScript.
pub(crate) fn size_of(contents: &[(String, String)]) -> usize {
    contents.iter().map(|(_, text)| text.encode_utf16().count()).sum()
}

/// `isSameContents` : the same files with the same lines, the whitespace at their ends left out.
pub(crate) fn same_contents(left: &[(String, String)], right: &[(String, String)]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    // The first file of each path, as a search from the start finds it.
    let mut of_path: crate::FastMap<&str, &str> = crate::FastMap::default();
    for (path, text) in right.iter().rev() {
        of_path.insert(path, text);
    }
    left.iter().all(|(path, text)| {
        of_path
            .get(path.as_str())
            .is_some_and(|other| super::status::same_but_trailing_whitespace(text.as_bytes(), other.as_bytes()))
    })
}

/// `path.posix.extname(path).toLowerCase()`
fn extension_of(path: &str) -> String {
    let name = basename(path);
    name.rfind('.').filter(|at| *at > 0).map(|at| name[at..].to_lowercase()).unwrap_or_default()
}

/// `getFilesOfHistory` : a tab per logical file, those of older versions too. The YAML of the row first, then the
/// files of the item, then the ones of its folders.
fn files_of(current: &[(String, String)], versions: &[Document]) -> Vec<Bson> {
    let mut paths: Vec<String> = current.iter().map(|(path, _)| path.clone()).collect();
    let mut known: crate::FastSet<String> = paths.iter().cloned().collect();
    for version in versions {
        for path in version
            .get_document("contents")
            .map(|contents| contents.keys().cloned().collect::<Vec<_>>())
            .unwrap_or_default()
        {
            if known.insert(path.clone()) {
                paths.push(path);
            }
        }
    }
    let mut files: Vec<(String, bool, bool)> = paths
        .into_iter()
        .map(|path| {
            let nested = path.contains('/');
            let is_row = !nested && extension_of(&path) == super::kinds::YAML;
            (path, nested, is_row)
        })
        .collect();
    files.sort_by(|a, b| {
        (!a.2).cmp(&!b.2).then_with(|| a.1.cmp(&b.1)).then_with(|| a.0.encode_utf16().cmp(b.0.encode_utf16()))
    });
    files
        .into_iter()
        .map(|(path, nested, is_row)| {
            let label = if nested { path.clone() } else { basename(&path).to_owned() };
            Bson::Document(doc! { "path": path.as_str(), "label": label, "monacoLanguage": super::kinds::editor_language(&path), "isRow": is_row })
        })
        .collect()
}

/// `materializeFolderOfCommit` : the folder of the tree replaced by the folder as it was in a commit.
fn materialize(repo: &Repo, fs: &mut MemFs, tree: &Oid, folder: &str) {
    fs.remove_all(&join(&[REPO, folder]));
    write_tree(repo, fs, tree, folder);
}

/// `writeTreeToWorkingDir` : the folders walked into as deep as files are kept ([`am_git::MOST_FOLDERS`]).
fn write_tree(repo: &Repo, fs: &mut MemFs, tree: &Oid, folder: &str) {
    write_tree_at(repo, fs, tree, folder, 0);
}

fn write_tree_at(repo: &Repo, fs: &mut MemFs, tree: &Oid, folder: &str, depth: usize) {
    let Ok(entries) = repo.tree(tree) else { return };
    fs.mkdir_all(&join(&[REPO, folder]));
    for entry in entries {
        let child = join(&[folder, &entry.name]);
        if entry.is_tree() {
            if depth < am_git::MOST_FOLDERS {
                write_tree_at(repo, fs, &entry.oid, &child, depth + 1);
            }
        } else if entry.mode != SUBMODULE_MODE
            && let Ok(blob) = repo.blob(&entry.oid)
        {
            fs.write(&join(&[REPO, &child]), blob.to_vec());
        }
    }
}

/// `revertItemToVersion` : the folder of the item as it was in a commit put back into the database by the revert
/// of the Git page, then the history as it is now.
///
/// # Errors
///
/// An item, a commit or a repository which is not there; what the revert throws.
#[expect(
    clippy::too_many_arguments,
    reason = "what the page sends : the kind, the item, the commit, the depth, the hook"
)]
pub async fn revert_to(
    app: &Arc<App>,
    user: &Document,
    kind: &Bson,
    id: &Bson,
    guid: &Bson,
    oid: &Bson,
    depth: &Bson,
    hook_id: &Bson,
) -> Result<Document, Thrown> {
    let config = config_of(kind)?;
    let item = item_of(app, user, config, id, guid).await?;
    let item_id = item.get("_id").cloned().unwrap_or(Bson::Undefined);
    if !is_truthy(oid) {
        return Err(bad_request("Please provide the commit to revert to."));
    }
    if !user.get("gitUrlWithCredentials").is_some_and(is_truthy) {
        return Err(Thrown::Errors(vec![doc! {
            "code": 400,
            "message": "No git repository is configured, so there is no version to revert to.",
            "action": "Please configure the git url of the site first.",
        }]));
    }
    let folder = folder_of(app, user, config, &item, hook_id).await?;
    if super::hooks::is_model(config.model) {
        return crate::boxed(revert_hooks_to(app, user, kind, config, &item, &folder, oid, depth, hook_id)).await;
    }
    let yaml_name = folder.yaml.clone().filter(|name| !name.is_empty()).unwrap_or_else(|| folder.name.clone());
    let yaml_path = join(&[&folder.path, &format!("{yaml_name}{}", super::kinds::YAML)]);

    let started = Instant::now();
    let url = super::clone::url_of(user, &app.settings.am.pass_db_encrypt_decrypt);
    let branch = user.get("gitBranch").and_then(Bson::as_str).filter(|branch| !branch.is_empty());
    let depth_asked = u32::try_from(depth_of(depth)).unwrap_or(1);
    let mut cloned = super::clone::clone(url.as_deref(), branch, false, depth_asked).await?;
    let oid_text = to_text(oid);
    let short: String = oid_text.chars().take(7).collect();
    let contents = contents_in(&cloned.repo, &oid_text, &folder);
    let inside = yaml_path.strip_prefix(&format!("{}/", folder.path)).unwrap_or(&yaml_path);
    // In a commit of a repository written before, the YAML is named as the item was : the one YAML of the folder.
    let yamls = || contents.iter().filter(|(path, _)| !path.contains('/') && path.ends_with(super::kinds::YAML));
    let of_version =
        contents.iter().find(|(path, _)| path == inside).or_else(|| yamls().next().filter(|_| yamls().count() == 1));
    let Some(yaml_of_version) = of_version.map(|(_, text)| text.clone()) else {
        return Err(Thrown::Errors(vec![doc! {
            "code": 400,
            "message": format!("'{}' is not there in the commit '{short}'.", name_of(config, &folder)),
            "action": "Please pick a version in which the item still exists.",
        }]));
    };
    // A version of a repository written before is put where the item is today : it is read from there.
    if let Some(tree) = tree_in(&cloned.repo, &oid_text, &folder) {
        for before in &folder.before {
            cloned.fs.remove_all(&join(&[REPO, before]));
        }
        materialize(&cloned.repo, &mut cloned.fs, &tree, &folder.path);
    }
    tracing::info!(
        "[GIT_HISTORY] : [{}ms] : '{}' is restored from the commit '{short}' into the working tree.",
        started.elapsed().as_millis(),
        folder.path
    );

    // The status of a modified item the Git page would send, the version reverted to as what it was.
    let mut status = doc! {
        "filePath": join(&[REPO, &yaml_path]),
        "filePathOriginal": yaml_path.as_str(),
        "gitStatus": super::status::MODIFIED,
        "monacoLanguage": "yaml",
        "gitSyncTypeMain": kind.clone(),
        "gitSyncSub1": super::kinds::sub::CONFIG_MAIN_YAML,
        "itemObjectIdMain": item_id.clone(),
        "oldContent": yaml_of_version,
    };
    let supported = super::status::revert_supported(&status);
    status.insert("isRevertSupported", supported);
    let admin = admin_of(app, user).await?;
    super::revert::revert(app, user, &admin, vec![status], Some(cloned.fs)).await?;

    // The user as the database has it now : a revert of the user changed its settings.
    let user = match user.get("_id") {
        Some(id) => {
            crate::sites::generic::find_by_id_in_database(app, Model::Users, id).await?.unwrap_or_else(|| user.clone())
        }
        None => user.clone(),
    };
    history(app, &user, kind, &item_id, guid, depth, &Bson::Undefined).await
}

/// [`revert_to`] of the hooks of a row, or of one of them (`hook_id`) : the folders of the part as they were in the
/// commit are put into the tree, and the hook (or the hooks of the place of the row) are made what they were there
/// ([`super::revert::restore_hook_of`], [`super::revert::restore_place`]).
#[expect(clippy::too_many_arguments, reason = "the arguments of revert_to, and what it found")]
#[am_boxed::boxed]
async fn revert_hooks_to(
    app: &Arc<App>,
    user: &Document,
    kind: &Bson,
    config: Config,
    item: &Document,
    folder: &Folder,
    oid: &Bson,
    depth: &Bson,
    hook_id: &Bson,
) -> Result<Document, Thrown> {
    let started = Instant::now();
    let url = super::clone::url_of(user, &app.settings.am.pass_db_encrypt_decrypt);
    let branch = user.get("gitBranch").and_then(Bson::as_str).filter(|branch| !branch.is_empty());
    let depth_asked = u32::try_from(depth_of(depth)).unwrap_or(1);
    let mut cloned = super::clone::clone(url.as_deref(), branch, false, depth_asked).await?;
    let oid_text = to_text(oid);
    let short: String = oid_text.chars().take(7).collect();
    if contents_in(&cloned.repo, &oid_text, folder).is_empty() {
        return Err(Thrown::Errors(vec![doc! {
            "code": 400,
            "message": format!("'{}' is not there in the commit '{short}'.", name_of(config, folder)),
            "action": "Please pick a version in which the item still exists.",
        }]));
    }
    // The part as the commit has it, in its folder of today and in the one of before : the hooks of a place are read
    // from all of it.
    for part in [config.kind.folder(), config.kind.name()] {
        let path = join(&[SRC, part]);
        cloned.fs.remove_all(&join(&[REPO, &path]));
        if let Some(tree) = folder_tree(&cloned.repo, &oid_text, &path) {
            materialize(&cloned.repo, &mut cloned.fs, &tree, &path);
        }
    }
    tracing::info!(
        "[GIT_HISTORY] : [{}ms] : '{}' is restored from the commit '{short}' into the working tree.",
        started.elapsed().as_millis(),
        folder.path
    );
    let mut reader = super::read::for_revert(app, cloned.fs, user);
    match &folder.hook {
        Some(hook) => super::revert::restore_hook_of(&mut reader, config.kind, config.model, &hook.id).await?,
        None => super::revert::restore_place(&mut reader, config.kind, config.model, item).await?,
    }
    let item_id = item.get("_id").cloned().unwrap_or(Bson::Undefined);
    history(app, user, kind, &item_id, &Bson::Undefined, depth, hook_id).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_folders_are_one_logical_file() {
        assert_eq!(logical_path("versions/1.0.0/Hello.ts"), "Hello.ts");
        assert_eq!(logical_path("listeners/a/versions/2/a.ts"), "listeners/a/a.ts");
        assert_eq!(logical_path("versions"), "versions");
        assert_eq!(logical_path("x.yaml"), "x.yaml");
        let contents = vec![
            ("versions/1/x.ts".to_owned(), "old".to_owned()),
            ("x.yaml".to_owned(), "y".to_owned()),
            ("x.ts".to_owned(), "new".to_owned()),
            ("versions/2/x.ts".to_owned(), "older".to_owned()),
        ];
        let keyed = by_logical_path(&contents);
        let keys: Vec<&str> = keyed.iter().map(|(key, _)| key.as_str()).collect();
        assert_eq!(keys, ["x.yaml", "x.ts", "versions/2/x.ts", "versions/1/x.ts"]);
        // Without the file of today, the newest version takes the logical name.
        let keyed = by_logical_path(&[
            ("versions/1/x.ts".to_owned(), "1".to_owned()),
            ("versions/10/x.ts".to_owned(), "10".to_owned()),
        ]);
        assert_eq!(keyed, [("x.ts".to_owned(), "10".to_owned()), ("versions/1/x.ts".to_owned(), "1".to_owned())]);
    }

    /// A repository whose tree has a folder `d` in a folder `d`, `depth` times, a file `f` in every one of them.
    fn nested(depth: usize) -> (Repo, Oid) {
        let mut repo = Repo::new();
        let blob = repo.write(Kind::Blob, b"x".to_vec());
        let file = am_git::TreeEntry { mode: am_git::object::FILE_MODE.to_owned(), name: "f".to_owned(), oid: blob };
        let mut tree = repo.write(Kind::Tree, am_git::object::write_tree(std::slice::from_ref(&file)));
        for _ in 0..depth {
            let folder =
                am_git::TreeEntry { mode: am_git::object::TREE_MODE.to_owned(), name: "d".to_owned(), oid: tree };
            tree = repo.write(Kind::Tree, am_git::object::write_tree(&[folder, file.clone()]));
        }
        (repo, tree)
    }

    #[test]
    fn trees_are_read_as_deep_as_files_are_kept() {
        let (repo, tree) = nested(3);
        let mut contents = Vec::new();
        read_tree(&repo, &tree, "", &mut contents);
        assert_eq!(
            contents.iter().map(|(path, _)| path.as_str()).collect::<Vec<_>>(),
            ["d/d/d/f", "d/d/f", "d/f", "f"]
        );
        let mut fs = MemFs::new();
        materialize(&repo, &mut fs, &tree, "item");
        assert_eq!(read_folder(&fs, "item").len(), 4);

        // A hundred thousand folders inside each other, as a repository may hold them : a walk of them all needs more
        // stack than a thread has, and a stack which overflows ends the process. The files as deep as files are kept
        // are read, the ones below are left where they are.
        let walked = std::thread::Builder::new()
            .stack_size(2 * 1024 * 1024)
            .spawn(|| {
                let (repo, tree) = nested(100_000);
                let mut contents = Vec::new();
                read_tree(&repo, &tree, "", &mut contents);
                let mut fs = MemFs::new();
                materialize(&repo, &mut fs, &tree, "item");
                (contents.len(), read_folder(&fs, "item").len())
            })
            .expect("a thread")
            .join()
            .expect("no panic");
        assert_eq!(walked, (am_git::MOST_FOLDERS + 1, am_git::MOST_FOLDERS + 1));
    }

    #[test]
    fn a_tag_is_peeled_to_its_tree_and_a_chain_without_an_end_is_not_followed() {
        let (mut repo, tree) = nested(0);
        let person = am_git::Person { name: "a".to_owned(), email: "a@b".to_owned(), timestamp: 1, offset_minutes: 0 };
        let commit =
            Commit { tree, parents: vec![], author: person.clone(), committer: person, message: "1\n".to_owned() };
        let commit = repo.write(Kind::Commit, commit.write());
        let mut tag = repo.write(Kind::Tag, format!("object {commit}\ntype commit\ntag v1\n\nfirst\n").into_bytes());
        assert_eq!(tree_of_object(&repo, &tag), Some(tree));
        assert_eq!(tree_of_object(&repo, &tree), Some(tree));
        for number in 0..100_000 {
            tag = repo.write(Kind::Tag, format!("object {tag}\ntype tag\ntag t{number}\n").into_bytes());
        }
        let peeled = std::thread::Builder::new()
            .stack_size(2 * 1024 * 1024)
            .spawn(move || tree_of_object(&repo, &tag))
            .expect("a thread")
            .join()
            .expect("no panic");
        assert_eq!(peeled, None);
    }

    #[test]
    fn depths_are_bounded() {
        assert_eq!(depth_of(&Bson::Undefined), 50);
        assert_eq!(depth_of(&Bson::Null), 50);
        assert_eq!(depth_of(&Bson::Int32(5000)), 1000);
        assert_eq!(depth_of(&Bson::Double(f64::INFINITY)), 1000);
        assert_eq!(depth_of(&Bson::String("7.9".to_owned())), 7);
        assert_eq!(depth_of(&Bson::Int32(0)), 50);
    }

    #[test]
    fn files_are_ordered_as_the_page_shows_them() {
        let current = vec![
            ("pre-hooks/a.ts".to_owned(), String::new()),
            ("x.ts".to_owned(), String::new()),
            ("x.yaml".to_owned(), String::new()),
            ("a.docs.json".to_owned(), String::new()),
        ];
        let files = files_of(&current, &[doc! { "contents": { "Z.ts": "" } }]);
        let paths: Vec<String> = files
            .iter()
            .map(|file| to_text(file.as_document().and_then(|file| file.get("path")).unwrap_or(&Bson::Null)))
            .collect();
        assert_eq!(paths, ["x.yaml", "Z.ts", "a.docs.json", "x.ts", "pre-hooks/a.ts"]);
        let first = files[0].as_document().cloned().unwrap_or_default();
        assert_eq!(first.keys().collect::<Vec<_>>(), ["path", "label", "monacoLanguage", "isRow"]);
        assert_eq!(first.get_bool("isRow").ok(), Some(true));
    }
}
