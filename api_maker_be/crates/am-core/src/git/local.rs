//! What the local client changes : the folders of items it changed or deleted on its disk, saved into the
//! account (`LocalClientWebSocketUtils.saveFoldersChangedOnLocalSystem`, `deleteItemsOfFoldersDeletedOnLocalSystem`,
//! `sendLocalChangesApplied`).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use bson::{Bson, Document, doc};

use am_value::js::value::{is_truthy, to_text};

use super::kinds::{REPO, SRC, SyncType};
use super::memfs::{MemFs, basename, join, normalize, parent};
use super::read::{ErrorMap, for_local_client};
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

/// `LC_FOLDER_CHANGED_ON_LOCAL_SYSTEM` : the items of the folders the local client sent saved, one part at a time.
pub async fn save_folders(app: &Arc<App>, user: &Document, asked: &Document) -> Applied {
    let files = asked.get_document("folderChangedOnLocalSystem").cloned().unwrap_or_default();
    let mut reader = for_local_client(app, tree_of(&files), user);
    save_with(app, user, asked, &mut reader).await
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
/// row is deleted to be made again ([`save_folders`] does, for a local client), so no process of the project ever finds
/// one of its items missing. `files` : the folders (`/repo/src/<part>/<item>/…` → `{ encoding, content }`). `before` :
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
    let applied = save_with(app, user, &asked, &mut reader).await;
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

/// [`save_folders`] with the reader of the files : the part `asked` names saved by it.
async fn save_with(app: &Arc<App>, user: &Document, asked: &Document, reader: &mut super::read::Reader<'_>) -> Applied {
    let category = asked.get("category").cloned().unwrap_or(Bson::Undefined);
    // The category is the folder of the part on the disk of the local client.
    let kind = category.as_str().and_then(SyncType::of_folder);
    let mut general: Vec<Bson> = Vec::new();
    let mut applied = Applied::default();
    if asked.get("shouldReplaceAllItemsOfCategory").is_some_and(is_truthy) {
        let message = format!(
            "Deleting '{}' items from this local client is not supported anymore, the deleted items are written back to your disk. Take the latest \"localClient.js\" from the git repository to delete items from the local client, or delete them in the browser.",
            to_text(&category)
        );
        general.push(Bson::Document(doc! { "message": message }));
        applied.everything = true;
    }
    if let Some(kind) = kind.filter(|kind| SAVED.contains(kind)) {
        let read = reader.read_kind(kind).await;
        // What was kept of the answers which are made with these items goes, also when some of them could not be saved.
        crate::sites::definitions::parts_saved(app, user, [kind]).await;
        match read {
            Ok(()) => {
                if kind == SyncType::UtilityClasses {
                    let id = reader.user.get("_id").cloned().unwrap_or(Bson::Null);
                    app.events
                        .cluster_event("REFRESH_UTILITY_CLASSES", serde_json::json!({ "adminId": to_text(&id) }))
                        .await;
                }
                if matches!(kind, SyncType::UtilityClasses | SyncType::Schemas) {
                    match files_made_after(app, user, kind).await {
                        Ok(message) => applied.published.push(message),
                        Err(thrown) => general.push(thrown_as_bson(&thrown)),
                    }
                }
            }
            Err(thrown) => general.push(thrown_as_bson(&thrown)),
        }
    }
    // An item which got a guid of its own (its folder gave the one of another item) is written back with it.
    applied.everything |= reader.renamed || !reader.renewed.is_empty();
    applied.message = changes_applied(asked.get("requestId"), &category, &reader.errors, &general);
    applied.saved = std::mem::take(&mut reader.saved);
    applied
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
    let category = asked.get("category").cloned().unwrap_or(Bson::Undefined);
    let mut errors = ErrorMap::new();
    let mut general: Vec<Bson> = Vec::new();
    let mut deleted = 0;
    match deletable(&category) {
        Err(error) => general.push(error),
        Ok(kind) => {
            let folders: Vec<Bson> = asked.get_array("deletedFolders").cloned().unwrap_or_default();
            let done = if kind == SyncType::SsrWebsites {
                delete_websites(app, user, &folders, &mut errors, &mut deleted).await;
                Ok(())
            } else {
                delete_of_kind(app, user, kind, &folders, &mut errors, &mut deleted).await
            };
            if let Err(thrown) = done {
                general.push(thrown_as_bson(&thrown));
            }
        }
    }
    let message = changes_applied(asked.get("requestId"), &category, &errors, &general);
    Applied {
        message,
        published: Vec::new(),
        everything: deleted > 0 || !errors.is_empty() || !general.is_empty(),
        saved: Vec::new(),
    }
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
        return delete_hooks(app, &writer, kind, model, &rows, folders, errors, deleted).await;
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
/// when it numbered none and nothing failed.
fn changes_applied(
    request_id: Option<&Bson>,
    category: &Bson,
    errors: &ErrorMap,
    general: &[Bson],
) -> Option<Document> {
    let mut failed: Vec<Bson> = Vec::new();
    let mut said: Vec<Bson> = Vec::new();
    // What went wrong is noted under the name of its part : the folder of the part is the one the local client
    // named as its category, else the one of today.
    let sent = category.as_str().and_then(SyncType::of_folder);
    for (folder, items) in errors {
        let of_items = match (folder.strip_prefix(&format!("{REPO}/")), SyncType::of_name(folder)) {
            (Some(inside), _) => inside.to_owned(),
            (None, Some(kind)) if sent == Some(kind) => join(&[SRC, &to_text(category)]),
            (None, Some(kind)) => join(&[SRC, kind.folder()]),
            (None, None) => join(&[SRC, folder]),
        };
        for item in items.as_array().into_iter().flatten().filter_map(Bson::as_document) {
            let name = item.get("name").map_or_else(|| "undefined".to_owned(), to_text);
            failed.push(Bson::String(join(&[&of_items, &name])));
            for message in messages_of(item.get("errors").unwrap_or(&Bson::Undefined)) {
                said.push(Bson::Document(doc! { "message": format!("{folder} › {name} : {message}") }));
            }
        }
    }
    for message in general.iter().flat_map(messages_of) {
        said.push(Bson::Document(doc! { "message": format!("{} : {message}", to_text(category)) }));
    }
    let request_id = request_id.cloned().unwrap_or(Bson::Undefined);
    if !is_truthy(&request_id) && said.is_empty() {
        return None;
    }
    let mut message = doc! { "type": "LC_DATA_REQ_RES" };
    if !said.is_empty() {
        message.insert("errors", said);
    }
    message.insert(
        "response",
        doc! {
            "eventType": "LC_LOCAL_CHANGES_APPLIED",
            "eventData": { "requestId": request_id, "category": category.clone(), "failedFolders": failed, "isFailed": !general.is_empty() },
        },
    );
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
        let message = changes_applied(
            Some(&Bson::String("r1".to_owned())),
            &Bson::String("Custom APIs".to_owned()),
            &errors,
            &[],
        )
        .expect("a message");
        let data =
            message.get_document("response").and_then(|response| response.get_document("eventData")).expect("data");
        let failed: Vec<&str> =
            data.get_array("failedFolders").expect("folders").iter().filter_map(Bson::as_str).collect();
        assert_eq!(failed, ["src/Custom APIs/x", "src/Events/e/listeners/y"]);
        assert_eq!(data.get_bool("isFailed").ok(), Some(false));
        assert!(changes_applied(None, &Bson::String("Groups".to_owned()), &ErrorMap::new(), &[]).is_none());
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
