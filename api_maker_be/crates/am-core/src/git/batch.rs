//! The changes the local clients of an account send, taken together.
//!
//! A `git checkout`, a "replace in all files", a formatter or a coding agent saves many files within a moment, and the
//! local client sends each folder as it sees it. Saved one by one and at the same time, a test case came before the
//! utility class it tests, and an item typed in twice was saved twice. The changes of a moment are one batch here :
//!
//! 1. The folders of one part of one local client are one save. A folder which was sent again counts as it was sent last,
//!    one which was deleted after is not saved, and one which came back is not deleted.
//! 2. The parts are saved in the order of [`SAVE_ORDER`](super::kinds::SAVE_ORDER) : what others name is saved before
//!    them. What was refused is tried again as long as others are saved : of `a` renamed to `b` and `b` renamed to `c`, the
//!    name `b` is free only once its item has the name `c`.
//! 3. The deletions come after the saves, in the opposite order : a folder which was renamed is one which came and one
//!    which went, and its item has its new name when the old folder is looked for. The item of a folder which was renamed
//!    and could not be saved is not deleted.
//! 4. What is still refused is tried again when something was deleted : the name or the path it wants may be free now.
//! 5. Every change is answered by itself, with what became of its own folders.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;
use std::time::{Duration, Instant};

use bson::{Bson, Document, doc};

use am_value::js::value::to_text;

use super::kinds::{REPO, SyncType, order_of};
use super::local::{self, Saved};
use super::memfs::basename;
use crate::app::App;
use crate::sites::models::Model;

/// How often the folders which are refused are tried again, as long as each time saves another one.
const TRIED_AGAIN: usize = 10;

/// How long the deletion of a folder whose item was saved from another one is no deletion of the item ([`Left`]).
const LEFT_FOR: Duration = Duration::from_secs(30);

/// A change of a local client : a message of it.
#[derive(Debug, Clone)]
pub struct Change {
    /// The local client which sent it.
    pub who: String,
    /// The account, as that local client has it.
    pub user: Arc<Document>,
    /// What it said : the part (`category`), its number (`requestId`), the folders the disk has of the part
    /// (`foldersOnDisk`), and the ones it changed (`folderChangedOnLocalSystem`) or deleted (`deletedFolders`).
    pub asked: Document,
    /// Whether the folders were deleted.
    pub deletes: bool,
}

/// What became of the changes of one local client.
#[derive(Debug)]
pub struct OfClient {
    /// The local client.
    pub who: String,
    /// The account, as it has it.
    pub user: Arc<Document>,
    /// Messages for every local client of the account : the files made from what was saved.
    pub published: Vec<Document>,
    /// Whether the local clients get every file again.
    pub everything: bool,
    /// The items which were saved, by their models and ids, and the websites (no model).
    pub saved: Vec<(Option<Model>, Bson)>,
    /// The folders as they were sent, one document for each part : what the tabs of the panel are shown.
    pub sent: Vec<Document>,
}

/// What became of a batch.
#[derive(Debug, Default)]
pub struct Done {
    /// What each change is answered, in the order of the changes.
    pub answers: Vec<Option<Document>>,
    /// What each local client did, in the order they sent their first change.
    pub clients: Vec<OfClient>,
}

/// The folders which went from a disk a moment ago although their items are there : a folder was renamed, and nothing in
/// it. Its item was saved from the new folder and has its old name, so it has its old folder too, whose deletion comes
/// next : it must not take the item away.
#[derive(Debug, Default)]
pub struct Left(HashMap<(SyncType, String), (String, Instant)>);

impl Left {
    fn add(&mut self, kind: SyncType, folder: String, sent_in: String) {
        self.0.insert((kind, folder), (sent_in, Instant::now()));
    }

    /// Whether the deletion of `folder` is the end of its renaming : the item was saved from another folder a moment ago,
    /// which is still on the disk (`on_disk`, when the local client says it).
    fn is_of(&self, kind: SyncType, folder: &str, on_disk: Option<&Bson>) -> bool {
        self.0.get(&(kind, folder.to_owned())).is_some_and(|(sent_in, at)| {
            let on_disk = on_disk.and_then(Bson::as_array);
            at.elapsed() < LEFT_FOR
                && on_disk.is_none_or(|names| names.iter().any(|name| name.as_str() == Some(sent_in.as_str())))
        })
    }

    /// The moment nothing of it counts any more. `None` when nothing does now.
    pub fn until(&mut self) -> Option<Instant> {
        self.0.retain(|_, (_, at)| at.elapsed() < LEFT_FOR);
        self.0.values().map(|(_, at)| *at + LEFT_FOR).max()
    }
}

/// A change of a part, to be answered.
struct Asked {
    /// Where the change is in the batch.
    index: usize,
    /// The number the local client gave it.
    request_id: Option<Bson>,
    /// Its folders, from the root (`src/custom_apis/orders`).
    folders: BTreeSet<String>,
}

/// The changes of one part of one local client, put together.
struct Part {
    /// Where the local client is among the ones of the batch.
    who: usize,
    user: Arc<Document>,
    /// The part as the local client names it : its folder.
    category: Bson,
    kind: Option<SyncType>,
    /// What else the changes say (`shouldReplaceAllItemsOfCategory`, the folders of the disk) : the last one counts.
    said: Document,
    /// The files to save, by their folders.
    files: BTreeMap<String, Document>,
    /// The folders to delete, as they were sent.
    deleted: Vec<String>,
    /// The changes which are answered with what the save did.
    saves: Vec<Asked>,
    /// The changes which are answered with what the deletion did.
    deletions: Vec<Asked>,
    saved: Saved,
    removed: Saved,
}

/// The folder a file belongs to : the one of its item (`/repo/src/custom_apis/orders`), the one of the account itself.
/// A file which is in none is its own.
fn folder_of(path: &str, kind: Option<SyncType>) -> String {
    let path = if path.starts_with('/') { path.to_owned() } else { format!("/{path}") };
    let most = if kind == Some(SyncType::AdminUser) { 4 } else { 5 };
    let parts: Vec<&str> = path.split('/').collect();
    if parts.len() > most { parts[..most].join("/") } else { path }
}

/// A path as the answers name it : from the root of the folder of the local client.
fn from_root(path: &str) -> String {
    path.strip_prefix(&format!("{REPO}/")).unwrap_or(path).to_owned()
}

/// The changes put together by local client and part ([`Part`]), and the local clients.
fn parts_of(changes: Vec<Change>) -> (Vec<Part>, Vec<OfClient>) {
    let mut clients: Vec<OfClient> = Vec::new();
    let mut parts: Vec<Part> = Vec::new();
    for (index, change) in changes.into_iter().enumerate() {
        let Change { who, user, mut asked, deletes } = change;
        let who = clients.iter().position(|client| client.who == who).unwrap_or_else(|| {
            clients.push(OfClient {
                who,
                user: Arc::clone(&user),
                published: Vec::new(),
                everything: false,
                saved: Vec::new(),
                sent: Vec::new(),
            });
            clients.len() - 1
        });
        let category = asked.get("category").cloned().unwrap_or(Bson::Undefined);
        let at = parts.iter().position(|part| part.who == who && part.category == category).unwrap_or_else(|| {
            let kind = category.as_str().and_then(SyncType::of_folder);
            parts.push(Part {
                who,
                user,
                category,
                kind,
                said: Document::new(),
                files: BTreeMap::new(),
                deleted: Vec::new(),
                saves: Vec::new(),
                deletions: Vec::new(),
                saved: Saved::default(),
                removed: Saved::default(),
            });
            parts.len() - 1
        });
        let part = &mut parts[at];
        let request_id = asked.remove("requestId");
        asked.remove("eventType");
        if deletes {
            let folders: Vec<String> = asked.get_array("deletedFolders").into_iter().flatten().map(to_text).collect();
            for folder in &folders {
                part.files.remove(folder);
                if !part.deleted.contains(folder) {
                    part.deleted.push(folder.clone());
                }
            }
            match asked.remove("foldersOnDisk") {
                Some(now) => {
                    part.said.insert("foldersOnDisk", now);
                }
                // The disk had these folders when the changes before were sent.
                None => {
                    if let Ok(there) = part.said.get_array_mut("foldersOnDisk") {
                        there.retain(|name| !folders.iter().any(|folder| Some(basename(folder)) == name.as_str()));
                    }
                }
            }
            let folders = folders.iter().map(|folder| from_root(folder)).collect();
            part.deletions.push(Asked { index, request_id, folders });
            continue;
        }
        let mut files: BTreeMap<String, Document> = BTreeMap::new();
        if let Some(Bson::Document(sent)) = asked.remove("folderChangedOnLocalSystem") {
            for (path, file) in sent {
                files.entry(folder_of(&path, part.kind)).or_default().insert(path, file);
            }
        }
        part.deleted.retain(|folder| !files.contains_key(folder));
        let folders = files.keys().map(|folder| from_root(folder)).collect();
        part.saves.push(Asked { index, request_id, folders });
        // A folder is sent whole : what it was before does not count.
        part.files.extend(files);
        part.said.extend(asked);
    }
    (parts, clients)
}

/// What [`local::save_part`] is asked : the files of these folders of a part, or of all of them.
fn asked_of(part: &Part, folders: Option<&BTreeSet<String>>) -> Document {
    let mut asked = part.said.clone();
    let files: Document = part
        .files
        .iter()
        .filter(|(folder, _)| folders.is_none_or(|folders| folders.contains(basename(folder))))
        .flat_map(|(_, files)| files.iter().map(|(path, file)| (path.clone(), file.clone())))
        .collect();
    asked.insert("category", part.category.clone());
    asked.insert("folderChangedOnLocalSystem", files);
    asked
}

/// What the YAML of the folders of a part which could not be saved says their items are : their guids, the ids of the
/// hooks. A folder which was renamed is one of them : the old one went, its item did not.
fn guids_of_failed(app: &Arc<App>, part: &Part) -> BTreeSet<String> {
    let failed = part.saved.failed();
    let (Some(kind), false) = (part.kind, failed.is_empty() && !part.saved.is_failed()) else { return BTreeSet::new() };
    let Some(model) = super::model_of(kind) else { return BTreeSet::new() };
    let asked = asked_of(part, None);
    let files = asked.get_document("folderChangedOnLocalSystem").cloned().unwrap_or_default();
    let reader = super::read::for_local_client(app, local::tree_of(&files), &part.user);
    part.files
        .keys()
        .filter(|folder| part.saved.is_failed() || failed.contains(basename(folder)))
        .filter_map(|folder| reader.yaml_of_folder(model, folder, basename(folder)))
        .filter_map(|yaml| {
            // The guid of a hook is the one of its row, which holds others.
            let of_hook = super::hooks::is_hook_yaml(&yaml);
            yaml.get(if of_hook { "_id" } else { "guid" }).map(to_text)
        })
        .map(|id| id.trim().to_owned())
        .filter(|id| !id.is_empty())
        .collect()
}

/// The folders which are refused saved again, as long as another one of them is saved each time. The parts are in
/// their order.
async fn try_refused(app: &Arc<App>, parts: &mut [Part], order: &[usize]) {
    for _ in 0..TRIED_AGAIN {
        let mut done = 0;
        for at in order {
            let refused = parts[*at].saved.failed();
            if refused.is_empty() {
                continue;
            }
            let part = &parts[*at];
            let asked = asked_of(part, Some(&refused));
            let second = crate::boxed(local::save_part(app, &part.user, &asked)).await;
            done += second.done;
            parts[*at].saved.again(&refused, second);
        }
        if done == 0 {
            return;
        }
    }
}

/// The deletions of a part done : the folders `folders` of it. `left` : the ones which are no deletions.
async fn delete(app: &Arc<App>, part: &Part, folders: &[String], left: &Left) -> Saved {
    let on_disk = part.said.get("foldersOnDisk");
    let deleted: Vec<Bson> = folders
        .iter()
        .filter(|folder| !part.kind.is_some_and(|kind| left.is_of(kind, basename(folder), on_disk)))
        .map(|folder| Bson::String(folder.clone()))
        .collect();
    if deleted.is_empty() {
        return Saved::of_nothing(part.category.clone());
    }
    let asked = doc! { "category": part.category.clone(), "deletedFolders": deleted };
    let kept = guids_of_failed(app, part);
    crate::boxed(local::delete_part(app, &part.user, &asked, &kept)).await
}

/// The changes of an account applied, in the order which leaves nothing out (see the module). `left` is kept from one
/// batch of the account to the next.
pub async fn apply(app: &Arc<App>, changes: Vec<Change>, left: &mut Left) -> Done {
    let count = changes.len();
    let (mut parts, mut clients) = parts_of(changes);
    let mut order: Vec<usize> = (0..parts.len()).collect();
    order.sort_by_key(|at| parts[*at].kind.map_or(usize::MAX, order_of));

    for at in &order {
        let part = &parts[*at];
        if part.saves.is_empty() {
            continue;
        }
        let saved = if part.files.is_empty() && !part.said.get_bool("shouldReplaceAllItemsOfCategory").unwrap_or(false)
        {
            // Everything it sent was deleted since : nothing is left to save.
            Saved::of_nothing(part.category.clone())
        } else {
            crate::boxed(local::save_part(app, &part.user, &asked_of(part, None))).await
        };
        parts[*at].saved = saved;
    }
    let refused_of = |parts: &[Part]| parts.iter().any(|part| !part.saved.failed().is_empty());
    if refused_of(&parts) && parts.iter().any(|part| part.saved.done > 0) {
        try_refused(app, &mut parts, &order).await;
    }
    keep_left(&mut parts, left);

    let mut removed = 0;
    for at in order.iter().rev() {
        if parts[*at].deletions.is_empty() {
            continue;
        }
        let part = &parts[*at];
        let gone = delete(app, part, &part.deleted, left).await;
        removed += gone.done;
        parts[*at].removed = gone;
    }
    if removed > 0 && refused_of(&parts) {
        try_refused(app, &mut parts, &order).await;
        keep_left(&mut parts, left);
    }
    // A folder whose item waited for its new name : it has it now, or it is refused for good.
    for at in order.iter().rev() {
        let refused = parts[*at].removed.failed();
        if refused.is_empty() {
            continue;
        }
        let part = &parts[*at];
        let again: Vec<String> =
            part.deleted.iter().filter(|folder| refused.contains(basename(folder))).cloned().collect();
        let second = delete(app, part, &again, left).await;
        parts[*at].removed.again(&refused, second);
    }

    let mut answers: Vec<(usize, Option<Document>)> = Vec::with_capacity(count);
    for part in parts {
        let Part { who, files, saves, deletions, mut saved, mut removed, .. } = part;
        for Asked { index, request_id, folders } in &saves {
            answers.push((*index, saved.answer(request_id.as_ref(), Some(folders))));
        }
        for Asked { index, request_id, folders } in &deletions {
            answers.push((*index, removed.answer(request_id.as_ref(), Some(folders))));
        }
        let client = &mut clients[who];
        for of in [&mut saved, &mut removed] {
            client.published.append(&mut of.published);
            client.everything |= of.everything;
            client.saved.append(&mut of.saved);
        }
        let sent: Document = files.into_values().flatten().collect();
        if !sent.is_empty() {
            client.sent.push(sent);
        }
    }
    answers.sort_by_key(|(index, _)| *index);
    Done { answers: answers.into_iter().map(|(_, answer)| answer).collect(), clients }
}

/// The folders whose items were saved from another folder, kept for their deletions ([`Left`]).
fn keep_left(parts: &mut [Part], left: &mut Left) {
    for part in parts {
        let Some(kind) = part.kind else { continue };
        for (folder, sent_in) in std::mem::take(&mut part.saved.left) {
            left.add(kind, folder, sent_in);
        }
    }
}

/// What a change is answered when its batch could not be applied at all.
#[must_use]
pub fn failure(change: &Change, message: &str) -> Option<Document> {
    let category = change.asked.get("category").cloned().unwrap_or(Bson::Undefined);
    Saved::of_failure(category, message).answer(change.asked.get("requestId"), None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(content: &str) -> Bson {
        doc! { "encoding": "base64", "content": am_value::base64::encode(content.as_bytes()) }.into()
    }

    fn change(who: &str, category: &str, number: i32, files: &[(&str, &str)]) -> Change {
        let files: Document = files.iter().map(|(path, content)| (format!("/repo/{path}"), file(content))).collect();
        Change {
            who: who.to_owned(),
            user: Arc::new(Document::new()),
            asked: doc! {
                "eventType": "LC_FOLDER_CHANGED_ON_LOCAL_SYSTEM", "category": category, "requestId": number,
                "folderChangedOnLocalSystem": files,
            },
            deletes: false,
        }
    }

    fn deletion(who: &str, category: &str, number: i32, folders: &[&str]) -> Change {
        let folders: Vec<Bson> = folders.iter().map(|folder| Bson::String(format!("/repo/{folder}"))).collect();
        Change {
            who: who.to_owned(),
            user: Arc::new(Document::new()),
            asked: doc! { "category": category, "requestId": number, "deletedFolders": folders },
            deletes: true,
        }
    }

    #[test]
    fn the_folders_of_a_part_are_one_save_and_the_last_word_on_a_folder_counts() {
        let (parts, clients) = parts_of(vec![
            change("a", "test_cases", 1, &[("src/test_cases/one/one.yaml", "one"), ("src/test_cases/one/one.ts", "x")]),
            change("a", "utility_classes", 2, &[("src/utility_classes/utils--A/A.yaml", "a")]),
            change("a", "test_cases", 3, &[("src/test_cases/one/one.yaml", "one again")]),
            change("b", "test_cases", 4, &[("src/test_cases/two/two.yaml", "two")]),
            deletion("a", "test_cases", 5, &["src/test_cases/three"]),
            change("a", "test_cases", 6, &[("src/test_cases/three/three.yaml", "three is back")]),
            deletion("a", "utility_classes", 7, &["src/utility_classes/utils--A"]),
        ]);
        assert_eq!(clients.iter().map(|client| client.who.as_str()).collect::<Vec<_>>(), ["a", "b"]);
        assert_eq!(parts.len(), 3, "one for each part of each local client");
        let tests = &parts[0];
        // The folder was sent whole again : its second file went.
        let asked = asked_of(tests, None);
        let files = asked.get_document("folderChangedOnLocalSystem").expect("files");
        assert_eq!(
            files.keys().map(String::as_str).collect::<Vec<_>>(),
            ["/repo/src/test_cases/one/one.yaml", "/repo/src/test_cases/three/three.yaml"]
        );
        assert_eq!(files.get("/repo/src/test_cases/one/one.yaml"), Some(&file("one again")));
        assert!(asked.get("requestId").is_none() && asked.get("eventType").is_none(), "{asked}");
        assert!(tests.deleted.is_empty(), "a folder which came back is not deleted : {:?}", tests.deleted);
        assert_eq!(tests.saves.iter().map(|asked| asked.index).collect::<Vec<_>>(), [0, 2, 5]);
        assert_eq!(tests.deletions.iter().map(|asked| asked.index).collect::<Vec<_>>(), [4]);
        assert_eq!(tests.saves[0].folders, BTreeSet::from(["src/test_cases/one".to_owned()]));
        // A folder which was deleted after it was sent is not saved.
        assert!(parts[1].files.is_empty());
        assert_eq!(parts[1].deleted, ["/repo/src/utility_classes/utils--A"]);
        // Some folders only.
        let some = asked_of(tests, Some(&BTreeSet::from(["three".to_owned()])));
        assert_eq!(some.get_document("folderChangedOnLocalSystem").expect("files").len(), 1);
    }

    #[test]
    fn the_folders_of_the_disk_are_the_last_ones_which_were_said() {
        let on_disk = |mut change: Change, folders: &[&str]| {
            change.asked.insert("foldersOnDisk", folders.iter().map(|folder| Bson::from(*folder)).collect::<Vec<_>>());
            change
        };
        let said = |parts: &[Part]| -> Vec<String> {
            parts[0].said.get_array("foldersOnDisk").expect("folders").iter().map(to_text).collect()
        };
        let (parts, _) = parts_of(vec![
            on_disk(change("a", "groups", 1, &[("src/groups/a/a.yaml", "a")]), &["a", "b"]),
            on_disk(change("a", "groups", 2, &[("src/groups/c/c.yaml", "c")]), &["a", "b", "c"]),
        ]);
        assert_eq!(said(&parts), ["a", "b", "c"]);
        // A deletion which says none takes its folders out of the ones which were said before it.
        let (parts, _) = parts_of(vec![
            on_disk(change("a", "groups", 1, &[("src/groups/c/c.yaml", "c")]), &["a", "b", "c"]),
            deletion("a", "groups", 2, &["src/groups/a"]),
        ]);
        assert_eq!(said(&parts), ["b", "c"]);
        let (parts, _) = parts_of(vec![
            on_disk(change("a", "groups", 1, &[("src/groups/c/c.yaml", "c")]), &["a", "b", "c"]),
            on_disk(deletion("a", "groups", 2, &["src/groups/a"]), &["c"]),
        ]);
        assert_eq!(said(&parts), ["c"]);
    }

    #[test]
    fn a_file_belongs_to_the_folder_of_its_item() {
        let of_apis = Some(SyncType::CustomApis);
        assert_eq!(folder_of("/repo/src/custom_apis/a/versions/1/1.ts", of_apis), "/repo/src/custom_apis/a");
        assert_eq!(folder_of("repo/src/custom_apis/a/a.yaml", of_apis), "/repo/src/custom_apis/a");
        assert_eq!(folder_of("/repo/src/admin_user/data.yaml", Some(SyncType::AdminUser)), "/repo/src/admin_user");
        assert_eq!(folder_of("/repo/src/custom_apis/loose.ts", of_apis), "/repo/src/custom_apis/loose.ts");
        assert_eq!(from_root("/repo/src/custom_apis/a"), "src/custom_apis/a");
    }

    #[test]
    fn the_deletion_of_a_folder_whose_item_was_saved_from_another_one_is_none() {
        let mut left = Left::default();
        assert!(left.until().is_none());
        left.add(SyncType::CustomApis, "orders".to_owned(), "orders 2".to_owned());
        let there = Bson::Array(vec![Bson::from("orders 2")]);
        let gone = Bson::Array(vec![Bson::from("customers")]);
        assert!(left.is_of(SyncType::CustomApis, "orders", None), "a local client of before");
        assert!(left.is_of(SyncType::CustomApis, "orders", Some(&there)));
        // The folder it was sent in went too : the person deletes the item.
        assert!(!left.is_of(SyncType::CustomApis, "orders", Some(&gone)));
        assert!(!left.is_of(SyncType::Groups, "orders", None));
        assert!(!left.is_of(SyncType::CustomApis, "orders 2", None));
        assert!(left.until().is_some());
    }

    #[test]
    fn a_change_whose_batch_failed_is_told_so() {
        let message = failure(&change("a", "groups", 7, &[]), "The server failed.").expect("an answer");
        let data = message.get_document("response").expect("a response").get_document("eventData").expect("data");
        assert_eq!(data.get_i32("requestId").ok(), Some(7));
        assert_eq!(data.get_bool("isFailed").ok(), Some(true));
        assert!(message.to_string().contains("groups : The server failed."), "{message}");
    }
}
