//! What the local client changes : the folders of items it changed or deleted on its disk, saved into the
//! account (`LocalClientWebSocketUtils.saveFoldersChangedOnLocalSystem`, `deleteItemsOfFoldersDeletedOnLocalSystem`,
//! `sendLocalChangesApplied`).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use bson::{Bson, Document, doc};

use am_value::js::value::{is_truthy, to_text};

use super::kinds::{REPO, SRC, SyncType};
use super::memfs::{MemFs, basename, join, normalize, parent};
use super::read::{ErrorMap, InPlace, Saves, for_local_client};
use crate::app::App;
use crate::error::Thrown;
use crate::sites::generic::{self, Call, Operation, Origin};
use crate::sites::models::Model;

/// The parts the local client saves (the branches of `saveFoldersChangedOnLocalSystem`), and the SSR websites.
pub(crate) const SAVED: [SyncType; 24] = [
    SyncType::AdminUser,
    SyncType::Events,
    SyncType::EventsWs,
    SyncType::CustomApis,
    SyncType::AuthProviders,
    SyncType::InstanceApiSettings,
    SyncType::InstanceApiHooks,
    SyncType::InstanceHooks,
    SyncType::DatabaseHooks,
    SyncType::CollectionHooks,
    SyncType::Schedulers,
    SyncType::Schemas,
    SyncType::SystemApiSettings,
    SyncType::SystemApiHooks,
    SyncType::UtilityClasses,
    SyncType::DbMigrations,
    SyncType::ProcessInitializers,
    SyncType::TestCases,
    SyncType::ApiTestingStates,
    SyncType::Groups,
    SyncType::ApiUsers,
    SyncType::Instances,
    SyncType::LogProfiles,
    SyncType::SsrWebsites,
];

/// The parts whose rows a deleted folder is matched with (`GitHistoryUtils.getConfig`), and the SSR websites (a
/// website by the name of its folder).
const DELETABLE: [SyncType; 25] = [
    SyncType::Schemas,
    SyncType::CustomApis,
    SyncType::UtilityClasses,
    SyncType::Events,
    SyncType::EventsWs,
    SyncType::TestCases,
    SyncType::ApiTestingStates,
    SyncType::SecurityReport,
    SyncType::Schedulers,
    SyncType::AuthProviders,
    SyncType::InstanceApiSettings,
    SyncType::InstanceApiHooks,
    SyncType::InstanceHooks,
    SyncType::DatabaseHooks,
    SyncType::CollectionHooks,
    SyncType::SystemApiSettings,
    SyncType::SystemApiHooks,
    SyncType::Groups,
    SyncType::ApiUsers,
    SyncType::LogProfiles,
    SyncType::DbMigrations,
    SyncType::ProcessInitializers,
    SyncType::Instances,
    SyncType::AdminUser,
    SyncType::SsrWebsites,
];

/// What the local client is told after a change it sent, and whether it gets everything again after.
#[derive(Debug, Default)]
pub struct Applied {
    /// `LC_LOCAL_CHANGES_APPLIED`, when there is something to say.
    pub message: Option<Document>,
    /// Messages for the channel of the local client of the account (the files made from what was saved).
    pub published: Vec<Document>,
    /// Whether the local client gets every file again (`sendLatestDatabaseDataToLocalClient`).
    pub everything: bool,
    /// The items which were saved, by their models and ids, and the websites (no model) : the other local clients
    /// of the account get them as the server writes them ([`crate::git::files::relay_to_local_clients`]).
    pub saved: Vec<(Option<Model>, Bson)>,
}

/// `writeMemfsJsonToDisk` : the files the local client sent, their content in base64, into a tree.
#[must_use]
pub fn tree_of(files: &Document) -> MemFs {
    let mut fs = MemFs::new();
    fs.mkdir_all(REPO);
    for (path, file) in files {
        let path = if path.starts_with('/') { path.clone() } else { format!("/{path}") };
        let content = match file {
            Bson::Document(file) => file.get("content").map_or_else(|| "undefined".to_owned(), to_text),
            other => to_text(other),
        };
        fs.mkdir_all(parent(&normalize(&path)));
        fs.write(&path, am_value::base64::decode_like_node(&content));
    }
    fs
}

/// What a save, or a deletion, of the folders of one part did : what each change of it is answered ([`Saved::answer`]).
#[derive(Debug, Default)]
pub(crate) struct Saved {
    /// The part, as the local client names it : its folder.
    category: Bson,
    /// What went wrong with the items, by the names of their folders.
    errors: ErrorMap,
    /// What went wrong with the part as a whole.
    general: Vec<Bson>,
    /// The folders which are told something although their items were saved : another save says nothing else.
    settled: BTreeSet<String>,
    /// See [`super::sent::Told::written`].
    written: Document,
    /// See [`super::sent::Told::moved`].
    moved: Document,
    /// What is told of folders whose items were saved, but not all their files say : `(folder, what)`.
    warnings: Vec<(String, String)>,
    /// See [`super::sent::Told::left`].
    pub left: Vec<(String, String)>,
    /// See [`Applied::published`].
    pub published: Vec<Document>,
    /// See [`Applied::everything`].
    pub everything: bool,
    /// See [`Applied::saved`].
    pub saved: Vec<(Option<Model>, Bson)>,
    /// How many items were saved, or deleted.
    pub done: usize,
}

impl Saved {
    /// What became of a change of which nothing is left to do.
    pub(crate) fn of_nothing(category: Bson) -> Self {
        Self { category, ..Self::default() }
    }

    /// What became of a change of a part nothing of which could be done.
    pub(crate) fn of_failure(category: Bson, message: &str) -> Self {
        Self { category, general: vec![Bson::Document(doc! { "message": message })], ..Self::default() }
    }

    /// What one change is answered : the folders `of` it only (`src/custom_apis/orders`), when they are given, else
    /// all of them.
    pub(crate) fn answer(&self, request_id: Option<&Bson>, of: Option<&BTreeSet<String>>) -> Option<Document> {
        changes_applied(request_id, self, of)
    }

    /// The names of the folders which could not be saved, or deleted.
    pub(crate) fn failed(&self) -> BTreeSet<String> {
        let items = self.errors.iter().filter_map(|(_, items)| items.as_array()).flatten();
        let names = items.filter_map(Bson::as_document).filter_map(|item| item.get_str("name").ok());
        names.filter(|name| !self.settled.contains(*name)).map(str::to_owned).collect()
    }

    /// Whether the part as a whole failed.
    pub(crate) fn is_failed(&self) -> bool {
        !self.general.is_empty()
    }

    /// Another try of the folders `tried`, which failed before : what it says of them is what counts.
    pub(crate) fn again(&mut self, tried: &BTreeSet<String>, second: Self) {
        for (_, items) in self.errors.iter_mut() {
            if let Bson::Array(items) = items {
                items.retain(|item| {
                    let name = item.as_document().and_then(|item| item.get_str("name").ok());
                    name.is_none_or(|name| !tried.contains(name))
                });
            }
        }
        for (part, items) in second.errors {
            let Bson::Array(items) = items else { continue };
            for item in items.into_iter().filter_map(|item| item.as_document().cloned()) {
                let name = item.get("name").map(to_text).unwrap_or_default();
                note(&mut self.errors, &part, &name, item.get_array("errors").cloned().unwrap_or_default());
            }
        }
        self.general.extend(second.general);
        self.settled.extend(second.settled);
        self.written.extend(second.written);
        self.moved.extend(second.moved);
        self.warnings.extend(second.warnings);
        self.left.extend(second.left);
        self.published.extend(second.published);
        self.everything |= second.everything;
        self.saved.extend(second.saved);
        self.done += second.done;
    }

    /// What a local client which sent this change alone is told.
    fn applied(self, request_id: Option<&Bson>) -> Applied {
        let message = self.answer(request_id, None);
        Applied { message, published: self.published, everything: self.everything, saved: self.saved }
    }
}

/// `LC_FOLDER_CHANGED_ON_LOCAL_SYSTEM` : the items of the folders the local client sent saved, one part at a time.
pub async fn save_folders(app: &Arc<App>, user: &Document, asked: &Document) -> Applied {
    crate::boxed(save_part(app, user, asked)).await.applied(asked.get("requestId"))
}

/// The items of the folders of one part (`category`) a local client sent (`folderChangedOnLocalSystem`) saved where
/// they are : the row a folder is ([`super::sent`]) is changed, nothing is deleted to be made again. So there is no
/// moment without an item, nothing which names it is refused for that, and an item whose files are refused stays as it
/// was.
pub(crate) async fn save_part(app: &Arc<App>, user: &Document, asked: &Document) -> Saved {
    let files = asked.get_document("folderChangedOnLocalSystem").cloned().unwrap_or_default();
    let fs = tree_of(&files);
    let kind = asked.get_str("category").ok().and_then(SyncType::of_folder).filter(|kind| SAVED.contains(kind));
    // The settings of the account and the websites are saved where they are by themselves.
    let Some(kind) = kind.filter(|kind| !matches!(kind, SyncType::AdminUser | SyncType::SsrWebsites)) else {
        let mut reader = for_local_client(app, fs, user);
        return save_with(app, user, asked, &mut reader).await;
    };
    let mut reader =
        super::read::for_project(app, fs, user, std::collections::HashMap::new(), std::collections::HashMap::new());
    let folders = without_broken(&mut reader, kind);
    let mut writer = match super::write::writer_of(app, user).await {
        Ok(writer) => writer,
        Err(thrown) => return failed_part(asked, &thrown),
    };
    let mut on_disk = super::sent::OnDisk::of(asked.get("foldersOnDisk"), folders.iter().cloned());
    let mut place = match std::mem::take(&mut reader.saves) {
        Saves::InPlace(place) => *place,
        Saves::Again => InPlace::default(),
    };
    match super::sent::of_folders(app, &mut writer, &reader, kind, &folders, &mut on_disk, &mut place).await {
        Ok(refused) => {
            for super::sent::Refused { folder, why } in refused {
                reader.note(kind.name(), &folder, vec![Bson::Document(doc! { "message": why })]);
                remove_folder(&mut reader.fs, kind, &folder);
            }
        }
        Err(thrown) => return failed_part(asked, &thrown),
    }
    reader.saves = Saves::InPlace(Box::new(place));
    let mut saved = save_with(app, user, asked, &mut reader).await;
    match super::sent::told(&mut writer, &reader, kind, &on_disk).await {
        Ok(told) => {
            // The guid an item got instead of the one its files give goes back with them : nothing else is another one.
            saved.everything = reader.renamed || told.everything || (!on_disk.is_known() && saved.everything);
            for super::sent::Refused { folder, why } in told.in_the_way {
                note(&mut saved.errors, kind.name(), &folder, vec![Bson::Document(doc! { "message": why })]);
                saved.settled.insert(folder);
            }
            (saved.written, saved.moved, saved.left) = (told.written, told.moved, told.left);
            if let Saves::InPlace(place) = &mut reader.saves {
                saved.warnings = std::mem::take(&mut place.warnings);
            }
        }
        Err(thrown) => {
            // The local client gets its files with everything then.
            tracing::warn!(
                "the files of saved items were not written again : {}",
                crate::system::indexes::said(&thrown)
            );
            saved.everything = true;
        }
    }
    saved
}

/// A part nothing of which could be saved.
fn failed_part(asked: &Document, thrown: &Thrown) -> Saved {
    Saved {
        category: asked.get("category").cloned().unwrap_or(Bson::Undefined),
        general: vec![thrown_as_bson(thrown)],
        ..Saved::default()
    }
}

/// A folder of a part taken out of the tree : it is not saved.
fn remove_folder(fs: &mut MemFs, kind: SyncType, folder: &str) {
    let main = join(&[REPO, SRC, super::kinds::folder_in(fs, kind)]);
    fs.remove_all(&join(&[&main, folder]));
}

/// Why the files of an item can not be saved : no YAML in its folder, one which is empty or which can not be read. The paths
/// of the files begin with `folder`.
pub(super) fn yaml_problem_in<'a>(folder: &str, files: impl Iterator<Item = (&'a str, &'a [u8])>) -> Option<String> {
    let start = format!("{folder}/");
    let yamls: Vec<(&str, &[u8])> = files
        .filter(|(path, _)| {
            path.strip_prefix(&start).is_some_and(|rest| !rest.contains('/') && rest.ends_with(super::kinds::YAML))
        })
        .collect();
    if yamls.is_empty() {
        return Some(format!(
            "The item has no YAML. Its folder needs `{start}<name>{}` with at least its name.",
            super::kinds::YAML
        ));
    }
    yamls.into_iter().find_map(|(path, text)| match am_value::yaml_parse::parse(&String::from_utf8_lossy(text)) {
        Ok(Bson::Document(said)) if !said.is_empty() => None,
        Ok(_) => Some(format!("`{path}` says nothing. The YAML of an item holds its settings.")),
        Err(error) => Some(format!("`{path}` is no YAML : {error}")),
    })
}

/// The item folders of a part, by their names, without the ones whose YAML is missing, broken or empty, or can not be told
/// from another one : the reader takes such a YAML for an empty one, and the item would lose all it has. They are noted,
/// and left out of the tree.
fn without_broken(reader: &mut super::read::Reader<'_>, kind: SyncType) -> Vec<String> {
    let main = join(&[REPO, SRC, super::kinds::folder_in(&reader.fs, kind)]);
    let folders: Vec<String> =
        reader.fs.read_dir(&main).into_iter().filter(|entry| entry.is_folder).map(|entry| entry.name).collect();
    let mut kept = Vec::with_capacity(folders.len());
    for folder in folders {
        let at = join(&[&main, &folder]);
        let start = format!("{REPO}/");
        let inside = at.strip_prefix(&start).unwrap_or(&at).to_owned();
        let problem = {
            let files = reader.fs.files_under(&at);
            let files = files.map(|(path, bytes)| (path.strip_prefix(&start).unwrap_or(path), bytes.as_slice()));
            yaml_problem_in(&inside, files)
        };
        let problem = problem.or_else(|| {
            let yaml = reader.yaml_path_of_folder(super::model_of(kind)?, &at, &folder);
            (!reader.fs.exists(&yaml)).then(|| {
                format!("The folder has more than one YAML, and none of them is `{}` : keep the one of the item, with this name.", basename(&yaml))
            })
        });
        match problem {
            Some(problem) => {
                reader.note(kind.name(), &folder, vec![Bson::Document(doc! { "message": problem })]);
                reader.fs.remove_all(&at);
            }
            None => kept.push(folder),
        }
    }
    kept
}

/// What a save of the item folders of a project did ([`save_project_folders`]).
#[derive(Debug, Default)]
pub struct ProjectSave {
    /// What a local client is told of it.
    pub applied: Applied,
    /// The row each item folder is, as a text, by the path of the folder from the folder of the project
    /// (`src/<part>/<item>`) : the one it was saved into, else the one it was found to be (its save failed, the row
    /// stays as it was). Not the rows of hooks, nor the settings of the account.
    pub rows: BTreeMap<String, String>,
    /// Of them, the folders whose items were saved.
    pub saved: BTreeSet<String>,
}

/// The item folders of a part of the folder of a project ([`crate::project_files`]) saved where their items are : no
/// row is deleted to be made again, so no process of the project ever finds one of its items missing. `files` : the folders (`/repo/src/<part>/<item>/…` → `{ encoding, content }`). `before` :
/// the part as the account has it now ([`super::written`]), with the row each of its item folders was written from
/// (`rows`, by the path of the folder). `taken` : the rows of the other item folders of the part, which these items are
/// not.
///
/// An item is the row of the guid its files give, else the row its folder was written from, else a new one.
pub async fn save_project_folders(
    app: &Arc<App>,
    user: &Document,
    kind: SyncType,
    files: &Document,
    before: MemFs,
    rows: &std::collections::HashMap<String, Bson>,
    taken: &std::collections::HashSet<String>,
) -> ProjectSave {
    let fs = tree_of(files);
    let (chosen, keys) = project_rows(app, user, kind, &fs, before, rows, taken).await;
    let mut rows: BTreeMap<String, String> = chosen
        .iter()
        .filter_map(|(at, id)| Some((at.strip_prefix(&format!("{REPO}/"))?.to_owned(), to_text(id))))
        .collect();
    let asked = doc! { "category": kind.folder(), "folderChangedOnLocalSystem": files.clone() };
    let mut reader = super::read::for_project(app, fs, user, chosen, keys);
    let applied = save_with(app, user, &asked, &mut reader).await.applied(None);
    // The items which were saved, by the folders they were read from : a row of hooks has a folder for each hook.
    let mut saved = BTreeSet::new();
    if let super::read::Saves::InPlace(place) = &reader.saves {
        for item in
            place.done.iter().filter(|item| item.kind != SyncType::AdminUser && !super::hooks::is_kind(item.kind))
        {
            let (Some(id), [name]) = (&item.id, item.folders.as_slice()) else { continue };
            let folder = format!("{SRC}/{}/{name}", item.kind.folder());
            rows.insert(folder.clone(), to_text(id));
            saved.insert(folder);
        }
    }
    ProjectSave { applied, rows, saved }
}

/// The row each item folder of `fs` is saved into ([`save_project_folders`]), by the path of its folder as the reader
/// names it (`/repo/src/<part>/<item>`), with the keys the YAML of that row has now : one the new YAML has no more
/// goes. A row is the item of one folder only. Rows of hooks are found by their place, the settings of the account are
/// the account : none is chosen for them.
async fn project_rows(
    app: &Arc<App>,
    user: &Document,
    kind: SyncType,
    fs: &MemFs,
    before: MemFs,
    rows: &std::collections::HashMap<String, Bson>,
    taken: &std::collections::HashSet<String>,
) -> (std::collections::HashMap<String, Bson>, std::collections::HashMap<String, Vec<String>>) {
    let mut chosen = std::collections::HashMap::new();
    let mut keys = std::collections::HashMap::new();
    let Some(model) = super::model_of(kind).filter(|model| *model != Model::Users && !super::hooks::is_model(*model))
    else {
        return (chosen, keys);
    };
    let mut taken = taken.clone();
    // The folder each row is written in now, and a reader of the YAML of each : the folders, and the part as it is.
    let folder_of_row: crate::FastMap<String, String> =
        rows.iter().map(|(folder, id)| (to_text(id), folder.clone())).collect();
    let (now, read) = (for_local_client(app, before, user), for_local_client(app, fs.clone(), user));
    let user_id = super::write::lean(user.get("_id").cloned().unwrap_or(Bson::Null));
    let main = join(&[REPO, SRC, super::kinds::folder_in(fs, kind)]);
    // In the order the reader saves them : of two folders which give one guid, the first keeps it.
    for entry in fs.read_dir(&main).into_iter().filter(|entry| entry.is_folder) {
        let at = join(&[REPO, SRC, kind.folder(), &entry.name]);
        let guid = read
            .yaml_of_folder(model, &join(&[&main, &entry.name]), &entry.name)
            .and_then(|yaml| yaml.get_str("guid").ok().map(str::trim).map(str::to_owned))
            .filter(|guid| !guid.is_empty());
        let of_guid = match guid {
            Some(guid) => generic::find_one(app, model, &doc! { "guid": guid, "user": user_id.clone() }, None)
                .await
                .ok()
                .flatten()
                .and_then(|row| row.get("_id").cloned())
                .map(super::write::lean),
            None => None,
        };
        let free = |id: &Bson| !taken.contains(&to_text(id));
        let Some(id) = of_guid.filter(free).or_else(|| rows.get(&at).filter(|id| free(id)).cloned()) else {
            continue;
        };
        taken.insert(to_text(&id));
        if let Some(there) = folder_of_row.get(&to_text(&id))
            && let Some(yaml) = now.yaml_of_folder(model, there, basename(there))
        {
            keys.insert(at.clone(), yaml.keys().cloned().collect());
        }
        chosen.insert(at, id);
    }
    (chosen, keys)
}

/// [`save_part`] with the reader of the files : the part `asked` names saved by it.
async fn save_with(app: &Arc<App>, user: &Document, asked: &Document, reader: &mut super::read::Reader<'_>) -> Saved {
    let category = asked.get("category").cloned().unwrap_or(Bson::Undefined);
    // The category is the folder of the part on the disk of the local client.
    let kind = category.as_str().and_then(SyncType::of_folder);
    let mut saved = Saved { category, ..Saved::default() };
    if asked.get("shouldReplaceAllItemsOfCategory").is_some_and(is_truthy) {
        let message = format!(
            "Deleting '{}' items from this local client is not supported anymore, the deleted items are written back to your disk. Take the latest \"localClient.js\" from the git repository to delete items from the local client, or delete them in the browser.",
            to_text(&saved.category)
        );
        saved.general.push(Bson::Document(doc! { "message": message }));
        saved.everything = true;
    }
    if let Some(kind) = kind.filter(|kind| SAVED.contains(kind)) {
        let read = reader.read_kind(kind).await;
        // What was kept of the answers which are made with these items goes, also when some of them could not be saved.
        crate::sites::definitions::parts_saved(app, user, [kind]).await;
        match read {
            // What no item was saved of made nothing new.
            Ok(()) if reader.saved.is_empty() => {}
            Ok(()) => {
                if kind == SyncType::UtilityClasses {
                    let id = reader.user.get("_id").cloned().unwrap_or(Bson::Null);
                    app.events
                        .cluster_event("REFRESH_UTILITY_CLASSES", serde_json::json!({ "adminId": to_text(&id) }))
                        .await;
                }
                if matches!(kind, SyncType::UtilityClasses | SyncType::Schemas) {
                    match files_made_after(app, user, kind).await {
                        Ok(message) => saved.published.push(message),
                        Err(thrown) => saved.general.push(thrown_as_bson(&thrown)),
                    }
                }
            }
            Err(thrown) => saved.general.push(thrown_as_bson(&thrown)),
        }
    }
    // An item whose folder gives the guid of another item is written back with its own.
    saved.everything |= reader.renamed || !reader.renewed.is_empty();
    saved.errors = std::mem::take(&mut reader.errors);
    saved.saved = std::mem::take(&mut reader.saved);
    saved.done = saved.saved.len();
    saved
}

/// The file made from what was saved (`tsconfig.json` of the utility classes, the declarations of the tables),
/// sent back alone : the folders the local client sent are not, it may have typed more in them since.
async fn files_made_after(app: &Arc<App>, user: &Document, kind: SyncType) -> Result<Document, Thrown> {
    let admin = crate::sites::hooks::local_client::admin_of(app, &Arc::new(user.clone()))
        .await?
        .map(|admin| Document::clone(&admin))
        .unwrap_or_default();
    let mut writer = super::write::Writer {
        app,
        fs: MemFs::new(),
        status: std::collections::HashMap::new(),
        user: super::write::lean_document(user.clone()),
        admin: super::write::lean_document(admin),
        old_admin_user: None,
    };
    writer.fs.mkdir_all(REPO);
    if kind == SyncType::UtilityClasses {
        writer.write_ts_config().await?;
    } else {
        writer.write_db_interfaces().await?;
    }
    Ok(doc! {
        "type": "LC_DATA_REQ_RES",
        "response": {
            "eventType": "LC_DATA_MODIFIED_IN_DATABASE",
            "eventData": { "modelName": Model::UtilityClasses.spec().collection, "method": "PUT", "data": super::files::serialized(&writer.fs) },
        },
    })
}

/// `LC_FOLDERS_DELETED_ON_LOCAL_SYSTEM` : the items of the folders the local client deleted, deleted the way the
/// panel deletes them (their steps clean what refers to them). A folder is matched with its row by the name the
/// writers give it.
pub async fn delete_folders(app: &Arc<App>, user: &Document, asked: &Document) -> Applied {
    delete_part(app, user, asked, &BTreeSet::new()).await.applied(asked.get("requestId"))
}

/// [`delete_folders`], but the items of the guids `kept` (a hook : its id) : the folder of each was renamed, and could
/// not be saved under its new name. The item stays as it was, it was not deleted.
pub(crate) async fn delete_part(app: &Arc<App>, user: &Document, asked: &Document, kept: &BTreeSet<String>) -> Saved {
    let category = asked.get("category").cloned().unwrap_or(Bson::Undefined);
    let mut saved = Saved::default();
    match deletable(&category) {
        Err(error) => saved.general.push(error),
        Ok(kind) => {
            let folders: Vec<Bson> = asked.get_array("deletedFolders").cloned().unwrap_or_default();
            let done = if kind == SyncType::SsrWebsites {
                delete_websites(app, user, &folders, &mut saved.errors, &mut saved.done).await;
                Ok(())
            } else {
                delete_of_kind(app, user, kind, &folders, kept, &mut saved.errors, &mut saved.done).await
            };
            if let Err(thrown) = done {
                saved.general.push(thrown_as_bson(&thrown));
            }
        }
    }
    saved.category = category;
    saved.everything = saved.done > 0 || !saved.errors.is_empty() || !saved.general.is_empty();
    saved
}

/// The folders of a part of hooks the local client deleted : a folder of a hook takes the hook out of its row, the row
/// goes with its last hook; the folder of a row of a repository written before (its guid, its name) takes the row
/// away, as the panel does.
#[expect(clippy::too_many_arguments, reason = "the arguments of the deletes of the other parts, and the rows read")]
async fn delete_hooks(
    app: &Arc<App>,
    writer: &super::write::Writer<'_>,
    kind: SyncType,
    model: Model,
    rows: &[Document],
    folders: &[Bson],
    kept: &BTreeSet<String>,
    errors: &mut ErrorMap,
    deleted: &mut usize,
) -> Result<(), Thrown> {
    use super::hooks::{self, List};
    let names = hooks::folders(model, rows);
    // The folders the rows had in repositories written before, as they are and as a folder takes them.
    let mut of_row: crate::FastMap<String, usize> = crate::FastMap::default();
    for (at, row) in rows.iter().enumerate() {
        let (named, _) = writer.name_and_yaml_name(model, &mut row.clone()).await?;
        of_row.insert(super::kinds::folder_name(&named).to_lowercase(), at);
        of_row.insert(named.to_lowercase(), at);
    }
    let of_kind = [join(&[REPO, SRC, kind.folder()]), join(&[REPO, SRC, kind.name()])];
    // What goes of each row : the whole row, or some of its hooks (by their places).
    let mut whole: Vec<usize> = Vec::new();
    let mut taken: crate::FastMap<usize, Vec<(List, usize)>> = crate::FastMap::default();
    for folder in folders {
        let folder = to_text(folder);
        let name = basename(&folder).to_owned();
        if name.is_empty() || !of_kind.contains(&posix_dirname(&folder)) {
            let message = format!("'{folder}' is not a folder of an item of '{}'.", kind.name());
            note(errors, kind.name(), &name, vec![Bson::Document(doc! { "message": message })]);
            continue;
        }
        // Deleted already (by the browser, by an earlier message) : nothing names it.
        if let Some(placed) = names.of_folder(&name) {
            if kept.contains(&placed.hook_id) {
                note(errors, kind.name(), &name, vec![Bson::Document(doc! { "message": renamed_unsaved(&name) })]);
                continue;
            }
            taken.entry(placed.row).or_default().push((placed.list, placed.position));
        } else if let Some(at) = of_row.get(&name.to_lowercase()) {
            whole.push(*at);
        }
    }
    let mut changed: Vec<(usize, Option<Document>)> = whole.iter().map(|at| (*at, None)).collect();
    for (at, hooks_taken) in taken {
        if whole.contains(&at) {
            continue;
        }
        let mut row = rows[at].clone();
        for list in List::ALL {
            let kept: Vec<Bson> = hooks::hooks_of(&row, list)
                .into_iter()
                .enumerate()
                .filter(|(position, _)| !hooks_taken.contains(&(list, *position)))
                .map(|(_, hook)| Bson::Document(hook))
                .collect();
            row.insert(list.key(), kept);
        }
        changed.push((at, (!hooks::is_empty(&row)).then_some(row)));
    }
    for (at, row) in changed {
        let name = names.of_row(at).next().map_or_else(|| hooks::id_of(&rows[at]), |placed| placed.folder.clone());
        let mut call = match row {
            Some(row) => {
                let mut call = Call::new(model, Operation::Change);
                call.body = Bson::Document(row);
                call
            }
            None => Call::new(model, Operation::Remove),
        };
        call.id = Some(hooks::id_of(&rows[at]));
        call.origin = Origin::LocalClient;
        let answer = generic::run(app, &mut call).await;
        if answer.get("success").is_some_and(is_truthy) {
            *deleted += 1;
        } else {
            let failed = answer
                .get("errors")
                .and_then(Bson::as_array)
                .filter(|errors| !errors.is_empty())
                .cloned()
                .unwrap_or_else(|| vec![Bson::Document(doc! { "message": format!("Unable to delete '{name}'.") })]);
            note(errors, kind.name(), &name, failed);
        }
    }
    Ok(())
}

/// Why the item of a folder which went is still there.
fn renamed_unsaved(name: &str) -> String {
    format!("'{name}' is not deleted : its item was renamed, and the folder of its new name could not be saved.")
}

/// The part of a category which can be deleted from the local client, or the error which says why not.
fn deletable(category: &Bson) -> Result<SyncType, Bson> {
    let name = to_text(category);
    let Some(kind) = category.as_str().and_then(SyncType::of_folder).filter(|kind| DELETABLE.contains(kind)) else {
        return Err(Bson::Array(vec![Bson::Document(doc! {
            "code": 400,
            "message": format!("The git history is not available for '{name}'."),
            "action": "Add a case for it in \"GitHistoryUtils.getConfig\" to enable it.",
        })]));
    };
    if kind == SyncType::AdminUser {
        return Err(Bson::String(format!("'{name}' can not be deleted from the local client.")));
    }
    Ok(kind)
}

async fn delete_of_kind(
    app: &Arc<App>,
    user: &Document,
    kind: SyncType,
    folders: &[Bson],
    kept: &BTreeSet<String>,
    errors: &mut ErrorMap,
    deleted: &mut usize,
) -> Result<(), Thrown> {
    let Some(model) = super::model_of(kind) else { return Ok(()) };
    let user_id = super::write::lean(user.get("_id").cloned().unwrap_or(Bson::Undefined));
    let filter = if kind == SyncType::ApiTestingStates {
        doc! { "user": user_id.clone(), "kind": "SAVED", "scope": "SHARED" }
    } else {
        doc! { "user": user_id.clone() }
    };
    let admin = crate::sites::hooks::local_client::admin_of(app, &Arc::new(user.clone()))
        .await?
        .map(|admin| Document::clone(&admin))
        .unwrap_or_default();
    let writer = super::write::Writer {
        app,
        fs: MemFs::new(),
        status: std::collections::HashMap::new(),
        user: super::write::lean_document(user.clone()),
        admin: super::write::lean_document(admin),
        old_admin_user: None,
    };
    let rows = writer.rows(model, &filter).await?;
    if super::hooks::is_model(model) {
        return delete_hooks(app, &writer, kind, model, &rows, folders, kept, errors, deleted).await;
    }
    let mut by_folder: crate::FastMap<String, Vec<Document>> = crate::FastMap::default();
    for row in rows {
        let (named, _) = writer.name_and_yaml_name(model, &mut row.clone()).await?;
        let name = super::kinds::folder_name(&named);
        // A folder of a repository written before is the name as it is.
        if named != name {
            by_folder.entry(named).or_default().push(row.clone());
        }
        by_folder.entry(name).or_default().push(row);
    }
    // The folder of the part as the local client has it : the one of today, or the one of a repository before.
    let of_kind = [join(&[REPO, SRC, kind.folder()]), join(&[REPO, SRC, kind.name()])];
    for folder in folders {
        let folder = to_text(folder);
        let name = basename(&folder).to_owned();
        let mut report =
            |message: String| note(errors, kind.name(), &name, vec![Bson::Document(doc! { "message": message })]);
        if name.is_empty() || !of_kind.contains(&posix_dirname(&folder)) {
            report(format!("'{folder}' is not a folder of an item of '{}'.", kind.name()));
            continue;
        }
        let rows = by_folder.get(&name).cloned().unwrap_or_default();
        match rows.len() {
            // Deleted already, by the browser or by an earlier message.
            0 => continue,
            1 => {}
            _ => {
                report(format!(
                    "More than one item is written to the folder '{name}', so none of them is deleted. Please delete it in the browser."
                ));
                continue;
            }
        }
        if rows[0].get_str("guid").is_ok_and(|guid| kept.contains(guid)) {
            report(renamed_unsaved(&name));
            continue;
        }
        let id = rows[0].get("_id").map(to_text);
        let mut call = Call::new(model, Operation::Remove);
        call.id = id;
        call.origin = Origin::LocalClient;
        let answer = generic::run(app, &mut call).await;
        if answer.get("success").is_some_and(is_truthy) {
            *deleted += 1;
        } else {
            let failed = answer
                .get("errors")
                .and_then(Bson::as_array)
                .filter(|errors| !errors.is_empty())
                .cloned()
                .unwrap_or_else(|| vec![Bson::Document(doc! { "message": format!("Unable to delete '{name}'.") })]);
            note(errors, kind.name(), &name, failed);
        }
    }
    Ok(())
}

/// The websites of the folders of `src/ssr` the local client deleted, taken away with their files : a folder is
/// the name of its website.
async fn delete_websites(
    app: &Arc<App>,
    user: &Document,
    folders: &[Bson],
    errors: &mut ErrorMap,
    deleted: &mut usize,
) {
    let kind = SyncType::SsrWebsites;
    let of_kind = [join(&[REPO, SRC, kind.folder()]), join(&[REPO, SRC, kind.name()])];
    for folder in folders {
        let folder = to_text(folder);
        let name = basename(&folder).to_owned();
        let mut report =
            |message: String| note(errors, kind.name(), &name, vec![Bson::Document(doc! { "message": message })]);
        if name.is_empty() || !of_kind.contains(&posix_dirname(&folder)) {
            report(format!("'{folder}' is not a folder of an item of '{}'.", kind.name()));
            continue;
        }
        match crate::ssr::git::remove_folder(app, user, &name).await {
            Ok(true) => *deleted += 1,
            // Taken away already, by the panel or by an earlier message.
            Ok(false) => {}
            Err(thrown) => report(crate::system::indexes::said(&thrown)),
        }
    }
}

/// `path.posix.dirname` of a path as it was sent.
fn posix_dirname(path: &str) -> String {
    let trimmed = path.trim_end_matches('/');
    match trimmed.rfind('/') {
        Some(0) => "/".to_owned(),
        Some(at) => trimmed[..at].to_owned(),
        None => ".".to_owned(),
    }
}

fn note(errors: &mut ErrorMap, folder: &str, name: &str, list: Vec<Bson>) {
    let mut items = match errors.get(folder) {
        Some(Bson::Array(items)) => items.clone(),
        _ => Vec::new(),
    };
    items.push(Bson::Document(doc! { "name": name, "errors": list }));
    errors.insert(folder, items);
}

/// An error thrown by a part, as `generalErrors` holds it : the errors of an answer, or what was thrown.
fn thrown_as_bson(thrown: &Thrown) -> Bson {
    match thrown {
        Thrown::Errors(errors) => Bson::Array(errors.iter().cloned().map(Bson::Document).collect()),
        other => Bson::Document(doc! { "message": crate::system::indexes::said(other) }),
    }
}

/// `getErrorMessages` : the messages of what the writers report (answers of errors, errors, texts, lists of them).
pub(super) fn messages_of(error: &Bson) -> Vec<String> {
    match error {
        Bson::Null | Bson::Undefined => Vec::new(),
        Bson::Array(items) => items.iter().flat_map(messages_of).collect(),
        Bson::String(text) => vec![text.clone()],
        Bson::Document(object) if object.get("message").is_some_and(is_truthy) => {
            object.get("message").map(to_text).into_iter().collect()
        }
        other => vec![am_value::json::to_string(other)],
    }
}

/// `sendLocalChangesApplied` : which folders failed and why, for the change the local client numbered; nothing
/// when it numbered none and nothing failed. `of` : the folders of the change (`src/custom_apis/orders`), when its part
/// was saved together with the ones of others.
fn changes_applied(request_id: Option<&Bson>, saved: &Saved, of: Option<&BTreeSet<String>>) -> Option<Document> {
    let mut failures: Vec<Bson> = Vec::new();
    let mut said: Vec<Bson> = Vec::new();
    let category = &saved.category;
    let is_of = |path: &str| {
        of.is_none_or(|of| of.iter().any(|folder| path == folder || path.starts_with(&format!("{folder}/"))))
    };
    // What went wrong is noted under the name of its part : the folder of the part is the one the local client
    // named as its category, else the one of today.
    let sent = category.as_str().and_then(SyncType::of_folder);
    for (folder, items) in &saved.errors {
        let of_items = match (folder.strip_prefix(&format!("{REPO}/")), SyncType::of_name(folder)) {
            (Some(inside), _) => inside.to_owned(),
            (None, Some(kind)) if sent == Some(kind) => join(&[SRC, &to_text(category)]),
            (None, Some(kind)) => join(&[SRC, kind.folder()]),
            (None, None) => join(&[SRC, folder]),
        };
        for item in items.as_array().into_iter().flatten().filter_map(Bson::as_document) {
            let name = item.get("name").map_or_else(|| "undefined".to_owned(), to_text);
            let path = join(&[&of_items, &name]);
            if !is_of(&path) {
                continue;
            }
            let messages = messages_of(item.get("errors").unwrap_or(&Bson::Undefined));
            for message in &messages {
                said.push(Bson::Document(doc! { "message": format!("{folder} › {name} : {message}") }));
            }
            failures.push(Bson::Document(doc! { "folder": path, "errors": messages }));
        }
    }
    for message in saved.general.iter().flat_map(messages_of) {
        said.push(Bson::Document(doc! { "message": format!("{} : {message}", to_text(category)) }));
    }
    let request_id = request_id.cloned().unwrap_or(Bson::Undefined);
    if !is_truthy(&request_id) && said.is_empty() {
        return None;
    }
    let failed: Vec<Bson> =
        failures.iter().filter_map(|failure| failure.as_document()?.get("folder").cloned()).collect();
    let mut data = doc! {
        "requestId": request_id,
        "category": category.clone(),
        "failedFolders": failed,
        "isFailed": saved.is_failed(),
    };
    if !failures.is_empty() {
        data.insert("failures", failures);
    }
    let folder_of = |name: &str| join(&[SRC, &to_text(category), name]);
    let warnings: Vec<Bson> = saved
        .warnings
        .iter()
        .map(|(name, what)| (folder_of(name), what))
        .filter(|(folder, _)| is_of(folder))
        .map(|(folder, what)| Bson::Document(doc! { "folder": folder, "message": what }))
        .collect();
    if !warnings.is_empty() {
        data.insert("warnings", warnings);
    }
    // The files which go back : the ones of its own folders, and of the folders their items have instead.
    let moved: Document =
        saved.moved.iter().filter(|(from, _)| is_of(from)).map(|(from, to)| (from.clone(), to.clone())).collect();
    let start = format!("{REPO}/");
    let is_of_moved =
        |path: &str| moved.iter().any(|(_, to)| to.as_str().is_some_and(|to| path.starts_with(&format!("{to}/"))));
    let written: Document = saved
        .written
        .iter()
        .filter(|(path, _)| {
            let path = path.strip_prefix(&start).unwrap_or(path);
            is_of(path) || is_of_moved(path)
        })
        .map(|(path, file)| (path.clone(), file.clone()))
        .collect();
    if !written.is_empty() {
        data.insert("written", written);
    }
    if !moved.is_empty() {
        data.insert("moved", moved);
    }
    let mut message = doc! { "type": "LC_DATA_REQ_RES" };
    if !said.is_empty() {
        message.insert("errors", said);
    }
    message.insert("response", doc! { "eventType": "LC_LOCAL_CHANGES_APPLIED", "eventData": data });
    Some(message)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failures_are_told_by_their_folders() {
        let mut errors = ErrorMap::new();
        note(&mut errors, "Custom APIs", "x", vec![Bson::Document(doc! { "message": "bad" })]);
        note(&mut errors, "/repo/src/Events/e/listeners", "y", vec![Bson::String("worse".to_owned())]);
        let saved = Saved { category: Bson::String("Custom APIs".to_owned()), errors, ..Saved::default() };
        let message = saved.answer(Some(&Bson::String("r1".to_owned())), None).expect("a message");
        let data =
            message.get_document("response").and_then(|response| response.get_document("eventData")).expect("data");
        let failed: Vec<&str> =
            data.get_array("failedFolders").expect("folders").iter().filter_map(Bson::as_str).collect();
        assert_eq!(failed, ["src/Custom APIs/x", "src/Events/e/listeners/y"]);
        assert_eq!(data.get_bool("isFailed").ok(), Some(false));
        // Each with its own words : what the local client keeps of a folder it could not save.
        assert_eq!(
            data.get_array("failures").expect("failures").first(),
            Some(&Bson::Document(doc! { "folder": "src/Custom APIs/x", "errors": ["bad"] }))
        );
        // A change is told what became of its own folders.
        let of = BTreeSet::from(["src/Custom APIs/z".to_owned()]);
        let message = saved.answer(Some(&Bson::String("r2".to_owned())), Some(&of)).expect("a message");
        assert!(message.get("errors").is_none(), "{message}");
        let nothing = Saved { category: Bson::String("Groups".to_owned()), ..Saved::default() };
        assert!(nothing.answer(None, None).is_none());
    }

    #[test]
    fn the_folders_of_the_websites_are_saved_and_deleted_from_the_local_client() {
        assert!(SAVED.contains(&SyncType::SsrWebsites));
        for category in ["ssr", "SSR Websites"] {
            assert_eq!(deletable(&Bson::String(category.to_owned())), Ok(SyncType::SsrWebsites), "{category}");
        }
        assert!(deletable(&Bson::String("admin_user".to_owned())).is_err());
    }

    #[test]
    fn sent_files_become_a_tree() {
        let files = doc! { "/repo/src/Groups/g/g.yaml": { "encoding": "base64", "content": am_value::base64::encode(b"name: g\n") } };
        let fs = tree_of(&files);
        assert_eq!(fs.read_text("/repo/src/Groups/g/g.yaml").as_deref(), Some("name: g\n"));
        assert!(fs.is_folder("/repo/src/Groups/g"));
    }
}
