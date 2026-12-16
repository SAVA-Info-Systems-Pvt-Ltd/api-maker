//! What differs between the items of an account and the branch of its repository, and the commit of it
//! (`GitUtils.stageChangesAndGetStatus`, `getGitStatusApi`, `processStatusObjects`, `commitChangesToBranch`,
//! `getListOfBranches`, `createBranch`, `deleteBranch`).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use bson::{Bson, Document, doc};

use am_git::{Commit, Kind, Oid, Person, Remote};
use am_value::js::value::{is_truthy, to_text};

use super::clone::{Clone, GitHttp, url_of};
use super::kinds::{REPO, SyncType, sub};
use super::memfs::join;
use super::write::Writer;
use crate::app::App;
use crate::error::Thrown;

/// `EGitStatus`
pub(crate) const ADDED: &str = "added, staged";
pub(crate) const MODIFIED: &str = "modified, staged";
pub(crate) const DELETED: &str = "deleted, staged";

/// What a commit holds : the changed files (`IGitStatus` with `filePath`, `gitStatus`, `filePathOriginal`) and
/// the files of the tree of the commit, by their paths.
pub struct Staged {
    /// The files which differ, in the order the Node.js backend lists them.
    pub changed: Vec<Document>,
    /// Every file of the new tree and the id of its blob.
    pub files: BTreeMap<String, Oid>,
    /// What a modified or deleted file was in the branch, by its path in the repository : the blob a commit which
    /// leaves the change out keeps ([`Staged::keep_only`]).
    pub was: HashMap<String, Oid>,
}

impl Staged {
    /// Only the changes of `paths` (their `filePathOriginal`) : every other change is left as the branch has it. A file
    /// which moved to its folder of today and changed keeps its move with what it was, as a file which only moved does.
    pub fn keep_only(&mut self, paths: &BTreeSet<String>) {
        for change in std::mem::take(&mut self.changed) {
            let path = change.get_str("filePathOriginal").unwrap_or_default().to_owned();
            if paths.contains(&path) {
                self.changed.push(change);
            } else if change.get_str("gitStatus").ok() == Some(ADDED) {
                self.files.remove(&path);
            } else if let Some(oid) = self.was.get(&path) {
                self.files.insert(path, *oid);
            }
        }
    }
}

/// The bytes which are left out at the end of a line (`whitespaceBytesAtEndOfLine`) : space, tab, carriage
/// return, vertical tab, form feed.
fn is_end_whitespace(byte: u8) -> bool {
    matches!(byte, 0x20 | 0x09 | 0x0d | 0x0b | 0x0c)
}

/// `withoutTrailingWhitespace`
fn without_trailing_whitespace(content: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(content.len());
    let mut kept = 0;
    for &byte in content {
        if byte == b'\n' {
            out.truncate(kept);
        }
        out.push(byte);
        if !is_end_whitespace(byte) {
            kept = out.len();
        }
    }
    out.truncate(kept);
    out
}

/// `isSameIgnoringTrailingWhitespace` : the same lines once the whitespace at their ends is left out (a file with a
/// NUL byte is binary : every change of it counts).
#[must_use]
pub fn same_but_trailing_whitespace(left: &[u8], right: &[u8]) -> bool {
    if left == right {
        return true;
    }
    if left.contains(&0) || right.contains(&0) {
        return false;
    }
    without_trailing_whitespace(left) == without_trailing_whitespace(right)
}

/// `createIsIgnoredChecker` : whether a new file is ignored by the `.gitignore` files of its folders, the rules of
/// a deeper folder able to take back what an upper one ignored, a file of an ignored folder ignored for good.
struct Ignored {
    matchers: HashMap<String, Option<ignore::gitignore::Gitignore>>,
}

impl Ignored {
    fn matcher<'a>(&'a mut self, fs: &super::memfs::MemFs, folder: &str) -> Option<&'a ignore::gitignore::Gitignore> {
        if !self.matchers.contains_key(folder) {
            let path =
                if folder.is_empty() { join(&[REPO, ".gitignore"]) } else { join(&[REPO, folder, ".gitignore"]) };
            let made = fs.read_text(&path).filter(|rules| !rules.is_empty()).and_then(|rules| {
                let mut builder = ignore::gitignore::GitignoreBuilder::new("/");
                for line in rules.lines() {
                    let _ = builder.add_line(None, line);
                }
                builder.build().ok()
            });
            self.matchers.insert(folder.to_owned(), made);
        }
        self.matchers.get(folder).and_then(Option::as_ref)
    }

    fn is_ignored(&mut self, fs: &super::memfs::MemFs, path: &str) -> bool {
        let pieces: Vec<&str> = path.split('/').filter(|piece| !piece.is_empty()).collect();
        if pieces.last() == Some(&".git") {
            return true;
        }
        let mut ignored = false;
        for at in 0..pieces.len() {
            let folder = pieces[..at].join("/");
            let Some(matcher) = self.matcher(fs, &folder) else { continue };
            let inside = pieces[at..].join("/");
            if let Some((parent, _)) = inside.rsplit_once('/')
                && matcher.matched_path_or_any_parents(parent, true).is_ignore()
            {
                return true;
            }
            let found = matcher.matched_path_or_any_parents(&inside, false);
            ignored = if ignored { !found.is_whitelist() } else { found.is_ignore() };
        }
        ignored
    }
}

/// `getChangedFileObject` : a changed file, and its place in the status map when no writer wrote it.
fn changed_file(status: &mut HashMap<String, Document>, original: &str, state: &str) -> Document {
    let shown = original.replacen("src/", "", 1);
    let full = format!("{REPO}/{original}");
    // The part of a file no writer wrote (a file which is gone) is the one of its folder : the folder of today
    // (`custom_apis`) or the one of a repository written before (`Custom APIs`), under the name of the part. The
    // folders of the skills for AI agents are two folders deep (`.agents/skills`).
    let folder = shown.split('/').next().unwrap_or_default();
    let kind = SyncType::of_skills_path(original)
        .or_else(|| SyncType::of_folder(folder))
        .map_or_else(|| folder.to_owned(), |kind| kind.name().to_owned());
    status.entry(full).or_insert_with(|| doc! { "gitSyncTypeMain": kind, "filePathOriginal": original });
    doc! { "filePath": shown, "gitStatus": state, "filePathOriginal": original }
}

/// The hooks a branch has in the folders of their rows (a repository written before the hooks had a folder each,
/// [`super::hooks`]) which the tree has in folders of their own : each new file of a hook with what it was in the
/// branch (the YAML of the hook as the row of the branch makes it, the file of its code), and the files of the branch
/// which moved so (the code of a hook, the YAML of a row all of whose hooks moved).
#[derive(Debug, Default)]
struct HookMoves {
    /// What a file of a hook of the tree was in the branch, by its path in the repository.
    was: HashMap<String, Vec<u8>>,
    /// The files of the branch which are in folders of hooks now.
    moved: BTreeSet<String>,
}

/// The hooks which moved out of the folders of their rows ([`HookMoves`]) : found by their ids, which the writer noted
/// next to the files of each hook.
fn hook_moves(writer: &Writer<'_>, head: &BTreeMap<String, (String, Oid)>, repo: &am_git::Repo) -> HookMoves {
    use super::hooks::{self, List};
    let mut out = HookMoves::default();
    // Where the writer wrote each hook : its YAML and its code, by the id of the hook.
    let mut written: HashMap<(String, String), (Option<String>, Option<String>)> = HashMap::new();
    for (path, status) in &writer.status {
        let (Some(kind), Some(sub1)) = (
            status.get("gitSyncTypeMain").and_then(Bson::as_str).and_then(SyncType::of_name),
            status.get("gitSyncSub1").and_then(Bson::as_str),
        ) else {
            continue;
        };
        let id = status.get("itemObjectIdSub1").filter(|id| is_truthy(id)).map(to_text).unwrap_or_default();
        if !hooks::is_kind(kind) || id.is_empty() {
            continue;
        }
        let inside = path.strip_prefix(&format!("{REPO}/")).unwrap_or(path).to_owned();
        let entry = written.entry((kind.name().to_owned(), id)).or_default();
        if sub1 == sub::CONFIG_MAIN_YAML {
            entry.0 = Some(inside);
        } else if sub1 == sub::PRE_HOOKS || sub1 == sub::POST_HOOKS {
            entry.1 = Some(inside);
        }
    }
    // (A row of the branch without hooks moved too : a row without hooks has no folder now.)
    let text_of = |oid: &Oid| repo.blob(oid).map(|bytes| String::from_utf8_lossy(bytes).into_owned()).ok();
    for kind in hooks::KINDS {
        let Some(model) = super::model_of(kind) else { continue };
        for part in [kind.folder(), kind.name()] {
            let prefix = format!("{}/{part}/", super::kinds::SRC);
            // The files of each folder of the part in the branch.
            let mut of_folder: BTreeMap<&str, Vec<&String>> = BTreeMap::new();
            for path in head.keys() {
                if let Some((folder, _)) = path.strip_prefix(&prefix).and_then(|inside| inside.split_once('/')) {
                    of_folder.entry(folder).or_default().push(path);
                }
            }
            for (folder, paths) in of_folder {
                let top_yamls: Vec<&&String> = paths
                    .iter()
                    .filter(|path| path.matches('/').count() == 3 && path.ends_with(super::kinds::YAML))
                    .collect();
                let named = format!("{prefix}{folder}/{folder}{}", super::kinds::YAML);
                let Some(yaml) = top_yamls
                    .iter()
                    .find(|path| path.as_str() == named)
                    .or(top_yamls.first())
                    .map(|path| (**path).clone())
                else {
                    continue;
                };
                let Some(Bson::Document(row)) = head
                    .get(&yaml)
                    .and_then(|(_, oid)| text_of(oid))
                    .map(|text| am_value::yaml_parse::parse_or_empty(&text))
                else {
                    continue;
                };
                if hooks::is_hook_yaml(&row) {
                    continue;
                }
                let mut all_moved = true;
                for list in List::ALL {
                    for (position, hook) in hooks::hooks_of(&row, list).iter().enumerate() {
                        let id = hooks::id_of(hook);
                        let Some((new_yaml, new_code)) = written.get(&(kind.name().to_owned(), id)) else {
                            all_moved = false;
                            continue;
                        };
                        if let Some(new_yaml) = new_yaml {
                            let was = super::write::yaml_of(crate::sorting::sorted(
                                &Bson::Document(hooks::hook_document(model, &row, list, position, hook)),
                                None,
                            ));
                            out.was.insert(new_yaml.clone(), was.into_bytes());
                        } else {
                            all_moved = false;
                        }
                        // The file of its code in the folder of its list, by its name as it is or as a folder takes it.
                        let name = hook.get("name").map(to_text).unwrap_or_default();
                        let stems = [name.clone(), super::kinds::folder_name(&name)];
                        let in_list = format!("{prefix}{folder}/{}/", list.folder());
                        let old_code = paths.iter().find(|path| {
                            path.strip_prefix(&in_list).is_some_and(|file| {
                                let stem = file.split('/').next().unwrap_or(file);
                                let stem = stem.rfind('.').filter(|at| *at > 0).map_or(stem, |at| &stem[..at]);
                                stems.iter().any(|named| named == stem)
                            })
                        });
                        if let (Some(new_code), Some(old_code)) = (new_code, old_code)
                            && let Some((_, oid)) = head.get(*old_code)
                            && let Ok(bytes) = repo.blob(oid)
                        {
                            out.was.insert(new_code.clone(), bytes.to_vec());
                            out.moved.insert((*old_code).clone());
                        }
                    }
                }
                if all_moved {
                    out.moved.insert(yaml);
                }
            }
        }
    }
    out
}

/// `stageChangesAndGetStatus` : the files of the tree which differ from the commit of the branch (only their ends
/// of lines left aside), the new ones which `.gitignore` does not ignore, and the ones which are gone; and the tree
/// a commit of them has.
///
/// # Errors
///
/// An object of the commit which the clone did not bring.
pub fn stage(writer: &mut Writer<'_>, cloned: &mut Clone) -> Result<Staged, Thrown> {
    let head: BTreeMap<String, (String, Oid)> = cloned
        .repo
        .head_files()
        .map_err(|error| Thrown::exception(error.to_string()))?
        .into_iter()
        .map(|(path, entry)| (path, (entry.mode.to_owned(), entry.oid)))
        .collect();
    let prefix = format!("{REPO}/");
    let working: Vec<(String, Vec<u8>)> = writer
        .fs
        .files_under(REPO)
        .filter_map(|(path, content)| path.strip_prefix(&prefix).map(|inside| (inside.to_owned(), content.clone())))
        .filter(|(inside, _)| inside != ".git" && !inside.starts_with(".git/"))
        .collect();
    let mut ignored = Ignored { matchers: HashMap::new() };
    let mut changed = Vec::new();
    let mut was: HashMap<String, Oid> = HashMap::new();
    let mut files: BTreeMap<String, Oid> = head.iter().map(|(path, (_, oid))| (path.clone(), *oid)).collect();
    let present: BTreeSet<&str> = working.iter().map(|(path, _)| path.as_str()).collect();
    // A repository written before has its folders under other names ([`super::kinds::path_of_today`]) : a file of
    // the branch which is written again under its name of today moved, it was neither deleted nor added. It is
    // compared with the file it was, and takes its place of today in the tree of the commit.
    let before: HashMap<String, &String> = head
        .keys()
        .filter(|path| !present.contains(path.as_str()))
        .map(|path| (super::kinds::path_of_today(path), path))
        .filter(|(today, path)| today != *path)
        .collect();
    let mut moved: BTreeSet<&String> = BTreeSet::new();
    // The hooks of a branch written before had the folders of their rows : a hook which is written into a folder of
    // its own and is what it was there only moved too ([`hook_moves`]).
    let hooks = hook_moves(writer, &head, &cloned.repo);
    for (path, content) in &working {
        if !head.contains_key(path)
            && let Some(was_in_row) = hooks.was.get(path)
        {
            let blob = cloned.repo.write(Kind::Blob, content.clone());
            files.insert(path.clone(), blob);
            if !same_but_trailing_whitespace(content, was_in_row) {
                let old = String::from_utf8_lossy(was_in_row).into_owned();
                writer.status.entry(format!("{REPO}/{path}")).or_default().insert("oldContent", old);
                was.insert(path.clone(), cloned.repo.write(Kind::Blob, was_in_row.clone()));
                changed.push(changed_file(&mut writer.status, path, MODIFIED));
            }
            continue;
        }
        let came_from = if head.contains_key(path) { None } else { before.get(path).copied() };
        let of_head = head.get(came_from.unwrap_or(path)).map(|(_, oid)| *oid);
        if let Some(from) = came_from {
            moved.insert(from);
            files.remove(from);
        }
        let same = Some(Oid::of("blob", content)) == of_head
            || of_head
                .is_some_and(|oid| cloned.repo.blob(&oid).is_ok_and(|old| same_but_trailing_whitespace(content, old)));
        if same {
            // What only moved is the file it was, at its place of today.
            if let (Some(_), Some(oid)) = (came_from, of_head) {
                files.insert(path.clone(), oid);
            }
            continue;
        }
        if of_head.is_none() && ignored.is_ignored(&writer.fs, path) {
            continue;
        }
        // What moved and changed is compared with the file it was : the status reads what it was from there.
        if let (Some(_), Some(oid)) = (came_from, of_head)
            && let Ok(old) = cloned.repo.blob(&oid)
        {
            let old = String::from_utf8_lossy(old).into_owned();
            writer.status.entry(format!("{REPO}/{path}")).or_default().insert("oldContent", old);
        }
        let blob = cloned.repo.write(Kind::Blob, content.clone());
        files.insert(path.clone(), blob);
        if let Some(oid) = of_head {
            was.insert(path.clone(), oid);
        }
        changed.push(changed_file(&mut writer.status, path, if of_head.is_some() { MODIFIED } else { ADDED }));
    }
    for (path, (_, oid)) in &head {
        if hooks.moved.contains(path) && !present.contains(path.as_str()) {
            files.remove(path);
            continue;
        }
        if !present.contains(path.as_str()) && !moved.contains(path) {
            files.remove(path);
            was.insert(path.clone(), *oid);
            changed.push(changed_file(&mut writer.status, path, DELETED));
        }
    }
    Ok(Staged { changed, files, was })
}

/// `setIsRevertSupported` : whether a change can be taken back from the page.
pub(crate) fn revert_supported(status: &Document) -> bool {
    let kind = status.get("gitSyncTypeMain").and_then(Bson::as_str).unwrap_or_default();
    let state = status.get("gitStatus").and_then(Bson::as_str).unwrap_or_default();
    let sub1 = status.get("gitSyncSub1").and_then(Bson::as_str).unwrap_or_default();
    let mut supported = ![
        SyncType::AmTypes,
        SyncType::DbInterfaces,
        SyncType::EditorConfigFile,
        SyncType::GitIgnoreFile,
        SyncType::TsConfig,
        SyncType::PackageJson,
        SyncType::AutoIncrements,
        SyncType::SecurityReport,
        SyncType::AgentsMd,
        SyncType::AgentsSkills,
        SyncType::ClaudeSkills,
    ]
    .iter()
    .any(|not| not.name() == kind);
    if sub1 == "UTILITY_CLASS_TYPE_DEFINITION" {
        supported = false;
    }
    // A file of an SSR website comes back from the commit, added, changed or deleted ; the files written for the
    // editors do not.
    if kind == SyncType::SsrWebsites.name() {
        return sub1 != crate::ssr::git::GENERATED;
    }
    if state == ADDED {
        supported = if sub1 == sub::CONFIG_MAIN_YAML {
            if kind == SyncType::UtilityClasses.name() {
                let text = status.get("newContent").map(to_text).unwrap_or_default();
                let item = am_value::yaml_parse::parse_or_empty(&text);
                !item.as_document().and_then(|item| item.get("bundleName")).is_some_and(is_truthy)
            } else {
                true
            }
        } else {
            false
        };
    }
    if state == DELETED {
        supported = status.get("monacoLanguage").and_then(Bson::as_str) == Some("yaml");
    }
    supported
}

/// `SortGitStatusObjectsForRevert.priorityMap`
pub(crate) fn revert_priority(kind: &str) -> i32 {
    let order = [
        SyncType::CustomApis,
        SyncType::Instances,
        SyncType::UtilityClasses,
        SyncType::Schemas,
        SyncType::TestCases,
        SyncType::Events,
        SyncType::EventsWs,
        SyncType::Schedulers,
        SyncType::InstanceApiSettings,
        SyncType::InstanceApiHooks,
        SyncType::SystemApiSettings,
        SyncType::SystemApiHooks,
        SyncType::Groups,
        SyncType::LogProfiles,
        SyncType::DbMigrations,
        SyncType::ProcessInitializers,
        SyncType::AdminUser,
        SyncType::DbInterfaces,
        SyncType::EditorConfigFile,
        SyncType::GitIgnoreFile,
        SyncType::TsConfig,
        SyncType::PackageJson,
        SyncType::AutoIncrements,
        SyncType::AmTypes,
        SyncType::ApiUsers,
        SyncType::ApiTestingStates,
    ];
    order.iter().position(|known| known.name() == kind).map_or(100, |at| i32::try_from(at + 1).unwrap_or(100))
}

/// `getGitStatusApi`, `processStatusObjects` and `SortGitStatusObjectsForRevert` : every changed file with what it
/// was written from, its content before and after, the language of the editor and whether it can be taken back,
/// by its path, then in the order a revert takes them.
///
/// # Errors
///
/// What the clone and the writers throw.
pub async fn status_of(app: &Arc<App>, user: &Document) -> Result<Vec<Document>, Thrown> {
    if !user.get("gitUrlWithCredentials").is_some_and(is_truthy) {
        return Ok(Vec::new());
    }
    let admin = admin_document(app, user).await?;
    let (mut writer, mut cloned) = super::make_ready(app, user, &admin, &super::items_of(&[])).await?;
    let staged = stage(&mut writer, &mut cloned)?;
    let head: BTreeMap<String, Oid> = cloned
        .repo
        .head_files()
        .map_err(|error| Thrown::exception(error.to_string()))?
        .into_iter()
        .map(|(path, entry)| (path, entry.oid))
        .collect();
    let mut out = Vec::with_capacity(staged.changed.len());
    for mut status in staged.changed {
        let original = status.get("filePathOriginal").map(to_text).unwrap_or_default();
        let full = format!("{REPO}/{original}");
        let mut written = writer.status.get(&full).cloned().unwrap_or_default();
        // `fillContentsOfChangedFiles`
        if !written.contains_key("newContent")
            && let Some(text) = writer.fs.read_text(&full)
        {
            written.insert("newContent", text);
        }
        if !written.contains_key("oldContent")
            && let Some(oid) = head.get(&original)
            && let Ok(old) = cloned.repo.blob(oid)
        {
            written.insert("oldContent", String::from_utf8_lossy(old).into_owned());
        }
        for (key, value) in written {
            status.insert(key, value);
        }
        status.insert("monacoLanguage", super::kinds::editor_language(&original));
        let supported = revert_supported(&status);
        status.insert("isRevertSupported", supported);
        out.push(status);
    }
    // `_.orderBy(…, 'filePath')`, then by the priority of a revert : both stable.
    out.sort_by(|left, right| {
        let text = |status: &Document| status.get("filePath").map(to_text).unwrap_or_default();
        text(left).encode_utf16().cmp(text(right).encode_utf16())
    });
    for status in &mut out {
        let kind = status.get("gitSyncTypeMain").map(to_text).unwrap_or_default();
        status.insert("revertPriority", revert_priority(&kind));
    }
    out.sort_by_key(|status| status.get_i32("revertPriority").unwrap_or(100));
    Ok(out)
}

/// The administrator of a user, as a document (`getAdminUserOfUser`).
async fn admin_document(app: &Arc<App>, user: &Document) -> Result<Document, Thrown> {
    match crate::sites::hooks::local_client::admin_of(app, &Arc::new(user.clone())).await? {
        Some(admin) => Ok(Document::clone(&admin)),
        None => Ok(Document::new()),
    }
}

/// `normalizeNewlines` of isomorphic-git : no carriage return, no line feed at the start, one at the end.
fn commit_message(message: &str) -> String {
    let message = message.replace('\r', "");
    let message = message.trim_start_matches('\n');
    format!("{}\n", message.trim_end_matches('\n'))
}

/// The offset of the time zone of this process, in minutes east of UTC.
fn local_offset_minutes() -> i32 {
    chrono::Local::now().offset().local_minus_utc() / 60
}

/// `commitChangesToBranch` : the parts `items` names (keys of `EGitSyncType`, all of them when it is empty) written
/// again, committed by the user and pushed to its branch (forced). `No changes found.` when nothing differs.
///
/// `files` (`commitFiles`, the `filePathOriginal` of changes of the status) commits those changes only : the other
/// changes stay as the branch has them, and are still listed by the next status. Without it every change of the
/// parts is committed.
///
/// # Errors
///
/// What the clone, the writers and the push throw.
pub async fn commit(
    app: &Arc<App>,
    user: &Document,
    message: &Bson,
    items: &Bson,
    files: &Bson,
) -> Result<Bson, Thrown> {
    let Bson::Array(items) = items else {
        let nothing = if matches!(items, Bson::Null) { "null" } else { "undefined" };
        return Err(crate::sites::hooks::common::read_of_nothing(nothing, "length"));
    };
    let keys: Vec<String> = items.iter().map(to_text).collect();
    let only = match files {
        Bson::Array(files) => Some(files.iter().map(to_text).collect::<BTreeSet<String>>()),
        _ => None,
    };
    commit_some(app, user, message, &super::items_of(&keys), only.as_ref()).await
}

/// A commit of the parts, of the changes of the files `only` names when it is there.
async fn commit_some(
    app: &Arc<App>,
    user: &Document,
    message: &Bson,
    parts: &BTreeSet<SyncType>,
    only: Option<&BTreeSet<String>>,
) -> Result<Bson, Thrown> {
    let admin = admin_document(app, user).await?;
    let (mut writer, mut cloned) = super::make_ready(app, user, &admin, parts).await?;
    let mut staged = stage(&mut writer, &mut cloned)?;
    if let Some(only) = only {
        staged.keep_only(only);
    }
    if staged.changed.is_empty() {
        return Ok(Bson::String("No changes found.".to_owned()));
    }
    let Bson::String(message) = message else {
        return Err(missing_parameter("message"));
    };
    let new = commit_tree(&mut cloned, &staged, user, &commit_message(message));
    let branch = branch_of(user, &cloned);
    let pushed = am_git::remote::push(&GitHttp, &cloned.remote, &cloned.repo, &branch, Some(new), true)
        .await
        .map_err(|error| Thrown::exception(error.to_string()))?;
    refused_push(&pushed)?;
    Ok(Bson::Document(push_result(&pushed)))
}

/// What isomorphic-git throws when the remote did not unpack or did not update a ref (`GitPushError`).
fn refused_push(pushed: &am_git::PushResult) -> Result<(), Thrown> {
    if pushed.ok && pushed.refs.iter().all(|(_, ok, _)| *ok) {
        return Ok(());
    }
    let details: String =
        pushed.refs.iter().filter(|(_, ok, _)| !ok).map(|(name, _, error)| format!("\n  - {name}: {error}")).collect();
    let message = format!("One or more branches were not updated: {details}");
    Err(Thrown::Errors(vec![doc! {
        "code": "GitPushError",
        "data": { "prettyDetails": details.as_str(), "result": push_result(pushed) },
        "caller": "git.push",
        "message": message.as_str(),
        "stack": format!("GitPushError: {message}"),
    }]))
}

/// The commit of the staged tree on the commit of the branch, by the user (`git.commit`).
fn commit_tree(cloned: &mut Clone, staged: &Staged, user: &Document, message: &str) -> Oid {
    let modes: HashMap<String, String> = cloned
        .repo
        .head_files()
        .map(|files| files.into_iter().map(|(path, entry)| (path, entry.mode.to_owned())).collect())
        .unwrap_or_default();
    let tree = cloned.repo.write_tree_of_files(&staged.files, &|path| modes.get(path).cloned());
    let email = user
        .get("gitCommitUserEmail")
        .filter(|email| is_truthy(email))
        .or_else(|| user.get("email"))
        .map(to_text)
        .unwrap_or_default();
    let person = Person {
        name: user.get("name").map(to_text).unwrap_or_default(),
        email,
        timestamp: chrono::Utc::now().timestamp(),
        offset_minutes: local_offset_minutes(),
    };
    let commit = Commit {
        tree,
        parents: cloned.repo.head.into_iter().collect(),
        author: person.clone(),
        committer: person,
        message: message.to_owned(),
    };
    let oid = cloned.repo.write(Kind::Commit, commit.write());
    cloned.repo.head = Some(oid);
    oid
}

/// The branch a push goes to : the one of the user, else the one the clone checked out.
fn branch_of(user: &Document, cloned: &Clone) -> String {
    user.get("gitBranch")
        .and_then(Bson::as_str)
        .filter(|branch| !branch.is_empty())
        .map(str::to_owned)
        .or_else(|| cloned.repo.branch.clone())
        .unwrap_or_else(|| "master".to_owned())
}

/// The `MissingParameterError` of isomorphic-git.
fn missing_parameter(name: &str) -> Thrown {
    crate::sites::hooks::common::js_error(
        "MissingParameterError",
        format!("The function requires a \"{name}\" parameter but none was provided."),
    )
}

/// `PushResult` of isomorphic-git as JSON : `ok`, `error` when the remote did not unpack, the refs, the headers of
/// the answer of the remote.
fn push_result(pushed: &am_git::PushResult) -> Document {
    let mut result = doc! { "ok": pushed.ok };
    if let Some(error) = &pushed.error {
        result.insert("error", error.as_str());
    }
    let mut refs = Document::new();
    for (name, ok, error) in &pushed.refs {
        refs.insert(name.clone(), doc! { "ok": *ok, "error": error.as_str() });
    }
    result.insert("refs", refs);
    let mut headers = Document::new();
    for (name, value) in &pushed.headers {
        let joined = match headers.get(name) {
            Some(Bson::String(before)) => format!("{before}, {value}"),
            _ => value.clone(),
        };
        headers.insert(name.clone(), joined);
    }
    result.insert("headers", headers);
    result
}

/// The key the branches of a repository are kept under for a day (`getRedisKeyForGit`).
fn branches_key(user_id: &str, url: &str) -> String {
    let hash: i64 = crate::code::hash_code(url).parse::<i64>().unwrap_or_default().abs();
    format!("AM:temp:internal:{user_id}:git:{hash}")
}

/// `getListOfBranches` : the branches of the repository (`{ local: [], remote: [...] }`), kept for a day unless
/// `fresh`.
///
/// # Errors
///
/// `Invalid git url provided.` when the remote can not be read.
pub async fn branches(app: &Arc<App>, user: &Document, fresh: bool) -> Result<Document, Thrown> {
    let url = url_of(user, &app.settings.am.pass_db_encrypt_decrypt).unwrap_or_default();
    let user_id = user.get("_id").map(|id| to_text(&super::write::lean(id.clone()))).unwrap_or_default();
    let key = branches_key(&user_id, &url);
    if !fresh
        && let Some(kept) = crate::kv::get(app, &key).await
        && let Ok(Bson::Document(kept)) = am_value::json::parse(&kept)
    {
        return Ok(kept);
    }
    let started = std::time::Instant::now();
    let names = am_git::remote::branches(&GitHttp, &Remote::of(&url))
        .await
        .map_err(|error| super::clone::invalid_git(&error, "git.listServerRefs"))?;
    tracing::info!(
        "[GIT] : [{}ms] : {} branch(es) are read from the remote.",
        started.elapsed().as_millis(),
        names.len()
    );
    let list = doc! { "local": [], "remote": names };
    crate::kv::set(app, &key, &am_value::json::document_to_string(&list), 24 * 60 * 60).await;
    Ok(list)
}

/// `createBranch` : a branch made at the commit of `from` and pushed.
///
/// # Errors
///
/// What the clone and the push throw.
pub async fn create_branch(app: &Arc<App>, user: &Document, from: &Bson, name: &Bson) -> Result<Bson, Thrown> {
    let url = url_of(user, &app.settings.am.pass_db_encrypt_decrypt);
    let from = from.as_str().filter(|from| !from.is_empty());
    let cloned = super::clone::clone(url.as_deref(), from, true, 1).await?;
    let Bson::String(name) = name else { return Err(missing_parameter("ref")) };
    let Some(head) = cloned.repo.head else {
        return Err(Thrown::exception("Could not find HEAD."));
    };
    let pushed = am_git::remote::push(&GitHttp, &cloned.remote, &cloned.repo, name, Some(head), true)
        .await
        .map_err(|error| Thrown::exception(error.to_string()))?;
    refused_push(&pushed)?;
    Ok(Bson::Boolean(true))
}

/// `deleteBranch` : the branch removed from the remote.
///
/// # Errors
///
/// What the clone and the push throw.
pub async fn delete_branch(app: &Arc<App>, user: &Document, name: &Bson) -> Result<Bson, Thrown> {
    let url = url_of(user, &app.settings.am.pass_db_encrypt_decrypt);
    let branch = name.as_str().filter(|name| !name.is_empty());
    let cloned = super::clone::clone(url.as_deref(), branch, true, 1).await?;
    let name = branch.map(str::to_owned).or_else(|| cloned.repo.branch.clone()).unwrap_or_default();
    let pushed = am_git::remote::push(&GitHttp, &cloned.remote, &cloned.repo, &name, None, true)
        .await
        .map_err(|error| Thrown::exception(error.to_string()))?;
    refused_push(&pushed)?;
    Ok(Bson::Boolean(true))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The files of `src` of this crate which name `what`, from that folder.
    fn files_naming(what: &str) -> Vec<String> {
        fn walk(folder: &std::path::Path, found: &mut Vec<std::path::PathBuf>) {
            for entry in std::fs::read_dir(folder).expect("a folder").flatten() {
                let path = entry.path();
                if path.is_dir() {
                    walk(&path, found);
                } else if path.extension().is_some_and(|extension| extension == "rs") {
                    found.push(path);
                }
            }
        }
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        walk(&src, &mut files);
        let mut named: Vec<String> = files
            .iter()
            .filter(|file| std::fs::read_to_string(file).is_ok_and(|text| text.contains(what)))
            .map(|file| file.strip_prefix(&src).expect("below src").to_string_lossy().replace('\\', "/"))
            .collect();
        named.sort();
        named
    }

    /// The backend commits only when a person asks : the Git page, and the Commit of Launchpad. A commit which starts
    /// from anything else (a scan, a tick, a connected local client) has to add itself here, and say why.
    #[test]
    fn only_what_a_person_asks_for_commits_or_pushes() {
        // Made at run time : this test does not name itself.
        let commit = ["status", "::commit("].concat();
        assert_eq!(files_naming(&commit), ["git/routes.rs", "local_run.rs"]);
        let push = ["remote", "::push("].concat();
        assert_eq!(files_naming(&push), ["git/status.rs"]);
    }

    #[test]
    fn whitespace_at_the_ends_of_lines_is_no_change() {
        assert!(same_but_trailing_whitespace(b"a  \nb\t\r\n", b"a\nb\n"));
        assert!(same_but_trailing_whitespace(b"a\nb   ", b"a\nb"));
        assert!(!same_but_trailing_whitespace(b"a\n\nb", b"a\nb"));
        assert!(!same_but_trailing_whitespace(b"a \0", b"a\0"));
        assert!(!same_but_trailing_whitespace(b" a", b"a"));
    }

    /// A clone of a branch which holds these files, and a writer which has written those.
    async fn staged_of(
        of_branch: &[(&str, &str)],
        written: &[(&str, &str)],
    ) -> (Staged, HashMap<String, Document>, tempfile::TempDir) {
        let (app, root) = crate::testing::app().await;
        let mut repo = am_git::Repo::new();
        let files: BTreeMap<String, Oid> = of_branch
            .iter()
            .map(|(path, text)| ((*path).to_owned(), repo.write(Kind::Blob, text.as_bytes().to_vec())))
            .collect();
        let tree = repo.write_tree_of_files(&files, &|_| None);
        let person = Person { name: "a".to_owned(), email: "a@b.c".to_owned(), timestamp: 0, offset_minutes: 0 };
        let commit = Commit {
            tree,
            parents: Vec::new(),
            author: person.clone(),
            committer: person,
            message: "before\n".to_owned(),
        };
        repo.head = Some(repo.write(Kind::Commit, commit.write()));
        let mut cloned = Clone {
            remote: am_git::remote::Remote::of("https://example.com/x.git"),
            repo,
            fs: super::super::memfs::MemFs::new(),
        };
        let mut writer = Writer {
            app: &app,
            fs: super::super::memfs::MemFs::new(),
            status: HashMap::new(),
            user: Document::new(),
            admin: Document::new(),
            old_admin_user: None,
        };
        for (path, text) in written {
            writer.write_and_add(doc! { "gitSyncTypeMain": "Custom APIs" }, path, text.as_bytes().to_vec());
        }
        let staged = stage(&mut writer, &mut cloned).expect("staged");
        (staged, writer.status, root)
    }

    fn changes(staged: &Staged) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = staged
            .changed
            .iter()
            .map(|change| {
                (
                    change.get_str("gitStatus").unwrap_or_default().to_owned(),
                    change.get_str("filePathOriginal").unwrap_or_default().to_owned(),
                )
            })
            .collect();
        out.sort();
        out
    }

    #[tokio::test]
    async fn a_file_which_only_moved_to_its_folder_of_today_is_no_change() {
        // A branch written before : the folders of the parts as they were named, the items by their names.
        let of_branch = [
            ("src/Custom APIs/My API/My API.ts", "the code"),
            ("src/Custom APIs/My API/My API.yaml", "name: My API\n"),
            ("src/Schedulers/Nightly/Nightly.ts", "old schedule"),
            ("src/Schedulers/Gone/Gone.ts", "removed since"),
            ("package.json", "{}"),
        ];
        let written = [
            ("src/custom_apis/My_API/My_API.ts", "the code"),
            ("src/custom_apis/My_API/My_API.yaml", "name: My API\n"),
            ("src/schedulers/Nightly/Nightly.ts", "new schedule"),
            ("src/custom_apis/Fresh/Fresh.ts", "new code"),
            ("package.json", "{}"),
        ];
        let (staged, status, _root) = staged_of(&of_branch, &written).await;
        // What moved and is the same is not listed ; what moved and changed is a change of the file it was ; what is
        // gone is deleted, what is new is added.
        assert_eq!(
            changes(&staged),
            [
                ("added, staged".to_owned(), "src/custom_apis/Fresh/Fresh.ts".to_owned()),
                ("deleted, staged".to_owned(), "src/Schedulers/Gone/Gone.ts".to_owned()),
                ("modified, staged".to_owned(), "src/schedulers/Nightly/Nightly.ts".to_owned()),
            ],
            "{:?}",
            staged.changed
        );
        assert_eq!(
            status["/repo/src/schedulers/Nightly/Nightly.ts"].get_str("oldContent").ok(),
            Some("old schedule"),
            "compared with the file it was"
        );
        // The tree of the commit has every file at its place of today, and none where it was.
        let paths: Vec<&str> = staged.files.keys().map(String::as_str).collect();
        assert_eq!(
            paths,
            [
                "package.json",
                "src/custom_apis/Fresh/Fresh.ts",
                "src/custom_apis/My_API/My_API.ts",
                "src/custom_apis/My_API/My_API.yaml",
                "src/schedulers/Nightly/Nightly.ts"
            ]
        );
        assert_eq!(staged.files["src/custom_apis/My_API/My_API.ts"], Oid::of("blob", b"the code"));

        // Nothing but moves : nothing to commit yet, the folders move with the next change.
        let moved_only = [
            ("src/custom_apis/My_API/My_API.ts", "the code"),
            ("src/custom_apis/My_API/My_API.yaml", "name: My API\n"),
            ("package.json", "{}"),
        ];
        let (staged, _, _root) =
            staged_of(&of_branch[..2].iter().chain(&of_branch[4..]).copied().collect::<Vec<_>>(), &moved_only).await;
        assert!(staged.changed.is_empty(), "{:?}", staged.changed);
        assert!(
            staged.files.contains_key("src/custom_apis/My_API/My_API.ts")
                && !staged.files.contains_key("src/Custom APIs/My API/My API.ts")
        );

        // A branch of today : a file is modified where it is, as always.
        let (staged, _, _root) =
            staged_of(&[("src/custom_apis/a/a.ts", "one")], &[("src/custom_apis/a/a.ts", "two")]).await;
        assert_eq!(changes(&staged), [("modified, staged".to_owned(), "src/custom_apis/a/a.ts".to_owned())]);
        // A part which is not written again stays where the branch has it.
        let (staged, _, _root) = staged_of(
            &[("src/Schedulers/Nightly/Nightly.ts", "x"), ("src/Custom APIs/a/a.ts", "one")],
            &[("src/Schedulers/Nightly/Nightly.ts", "x"), ("src/custom_apis/a/a.ts", "one")],
        )
        .await;
        assert!(staged.changed.is_empty());
        assert!(staged.files.contains_key("src/Schedulers/Nightly/Nightly.ts"));
    }

    #[tokio::test]
    async fn a_commit_of_some_changes_leaves_the_others_as_the_branch_has_them() {
        let of_branch = [
            ("src/custom_apis/a/a.ts", "one"),
            ("src/custom_apis/b/b.ts", "kept"),
            ("src/custom_apis/gone/gone.ts", "removed since"),
            ("src/Schedulers/Nightly/Nightly.ts", "old schedule"),
            ("src/Schedulers/Same/Same.ts", "same"),
        ];
        let written = [
            ("src/custom_apis/a/a.ts", "two"),
            ("src/custom_apis/b/b.ts", "kept"),
            ("src/custom_apis/new/new.ts", "new code"),
            ("src/schedulers/Nightly/Nightly.ts", "new schedule"),
            ("src/schedulers/Same/Same.ts", "same"),
        ];
        let paths = |staged: &Staged| -> BTreeSet<String> {
            staged
                .changed
                .iter()
                .map(|change| change.get_str("filePathOriginal").unwrap_or_default().to_owned())
                .collect()
        };
        let blob = |text: &str| Oid::of("blob", text.as_bytes());
        let tree = |files: &[(&str, &str)]| -> BTreeMap<String, Oid> {
            files.iter().map(|(path, text)| ((*path).to_owned(), blob(text))).collect()
        };

        // Every change picked : the commit of everything.
        let (mut all, _, _root) = staged_of(&of_branch, &written).await;
        let whole = all.files.clone();
        let every = paths(&all);
        assert_eq!(every.len(), 4, "{:?}", all.changed);
        all.keep_only(&every);
        assert_eq!((all.files, all.changed.len()), (whole, 4));

        // The modified file and the deleted one : the new file is left out, the file which moved and changed moves
        // with what it was, as the one which only moved.
        let (mut some, _, _root) = staged_of(&of_branch, &written).await;
        some.keep_only(&["src/custom_apis/a/a.ts".to_owned(), "src/custom_apis/gone/gone.ts".to_owned()].into());
        assert_eq!(
            changes(&some),
            [
                ("deleted, staged".to_owned(), "src/custom_apis/gone/gone.ts".to_owned()),
                ("modified, staged".to_owned(), "src/custom_apis/a/a.ts".to_owned()),
            ]
        );
        assert_eq!(
            some.files,
            tree(&[
                ("src/custom_apis/a/a.ts", "two"),
                ("src/custom_apis/b/b.ts", "kept"),
                ("src/schedulers/Nightly/Nightly.ts", "old schedule"),
                ("src/schedulers/Same/Same.ts", "same"),
            ])
        );

        // Nothing picked : nothing to commit, every file is what the branch has.
        let (mut none, _, _root) = staged_of(&of_branch, &written).await;
        none.keep_only(&BTreeSet::new());
        assert!(none.changed.is_empty());
        assert_eq!(
            none.files,
            tree(&[
                ("src/custom_apis/a/a.ts", "one"),
                ("src/custom_apis/b/b.ts", "kept"),
                ("src/custom_apis/gone/gone.ts", "removed since"),
                ("src/schedulers/Nightly/Nightly.ts", "old schedule"),
                ("src/schedulers/Same/Same.ts", "same"),
            ])
        );
    }

    #[test]
    fn messages_and_keys_are_made_as_node_makes_them() {
        assert_eq!(commit_message("\n\nFix\r\n\n"), "Fix\n");
        assert_eq!(branches_key("u", ""), "AM:temp:internal:u:git:0");
        assert_eq!(super::super::kinds::editor_language("src/a/b.config.ts"), "typescript");
        assert_eq!(super::super::kinds::editor_language(".gitignore"), "plaintext");
    }
}
