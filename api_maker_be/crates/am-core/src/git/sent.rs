//! Which item each folder a local client sent is : the row it is saved into, and what the local client is told of it.
//!
//! The YAML of an item says its `guid`, which names its row. Three things a person does with the folders of a disk are
//! not said by it :
//!
//! - a folder made by hand has no `guid` yet : its item is the one of its natural key (the name of a custom API, the
//!   table of a schema), so its second save finds what its first one made;
//! - a folder which was copied gives the `guid` of the item it was copied from, whose folder is still on the disk : the
//!   copy is an item of its own;
//! - a folder which was renamed gives the `guid` of its item, whose folder is on the disk no more : it is that item.
//!
//! A local client says the folders its disk has of the part with every change (`foldersOnDisk`), which tells the last two
//! apart. One of before says none : the folders of its message are the only ones known then.
//!
//! What the folder of an item does not say after its save goes back to the local client ([`told`]) : the YAML with the
//! `guid` the item got, and the files of an item in the folder it has, when it was sent in another one.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use bson::{Bson, Document, doc};

use am_value::js::value::{is_truthy, to_text};

use super::hooks::{self, Folders, List, Placed};
use super::kinds::{self, REPO, SRC, SyncType};
use super::memfs::{MemFs, basename, join, parent};
use super::read::{InPlace, Reader, Saves, for_local_client};
use super::write::{Writer, lean};
use crate::app::App;
use crate::error::Thrown;
use crate::sites::generic;
use crate::sites::models::Model;

/// How many folders are looked for with one read of the rows.
const AT_A_TIME: usize = 200;

/// The fields which name an item, its folder or its row, in every part.
const NAMES: [&str; 12] = [
    "guid",
    "name",
    "folderPath",
    "username",
    "instanceName",
    "databaseName",
    "collectionName",
    "apiId",
    "apiCategory",
    "instanceApiName",
    "customApiName",
    "systemApiName",
];

/// The fields of a row which name its item, its folder and the row itself.
pub(super) fn names_of(row: &Document) -> Document {
    NAMES.iter().filter_map(|name| row.get(*name).map(|value| ((*name).to_owned(), value.clone()))).collect()
}

/// A folder which can not be saved, or was not as its person meant it.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Refused {
    /// The name of the folder.
    pub folder: String,
    /// Why.
    pub why: String,
}

/// The folders of one part, on the disk of the local client.
#[derive(Debug, Default)]
pub(super) struct OnDisk {
    /// Every folder of the part the disk has, when the local client said them.
    all: Option<HashSet<String>>,
    /// The folders which were sent, with the `guid` the YAML of each gives : they are there in any case.
    sent: HashMap<String, Option<String>>,
}

impl OnDisk {
    /// The folders a change says (`foldersOnDisk`), and the ones of its files.
    pub(super) fn of(said: Option<&Bson>, sent: impl IntoIterator<Item = String>) -> Self {
        let all = said.and_then(Bson::as_array).map(|names| names.iter().map(to_text).collect());
        Self { all, sent: sent.into_iter().map(|folder| (folder, None)).collect() }
    }

    /// Whether the local client said which folders its disk has : it takes the files of an answer too.
    pub(super) fn is_known(&self) -> bool {
        self.all.is_some()
    }

    fn has(&self, folder: &str) -> bool {
        self.sent.contains_key(folder) || self.all.as_ref().is_some_and(|all| all.contains(folder))
    }

    /// The folder of an item other than `folder` which is on the disk : `folders` are the names the folder of the item
    /// can have (the one of today, the one of a repository written before). `None` when `folder` is one of them, and
    /// when the folder was sent with the guid of another item : of `a` renamed to `b` and `b` renamed to `c`, the folder
    /// `b` is no more the one of its item.
    fn elsewhere<'a>(&self, folders: &'a [String], guid: &str, folder: &str) -> Option<&'a String> {
        if folders.iter().any(|name| name == folder) {
            return None;
        }
        let is_another = |name: &String| {
            let given = self.sent.get(name).and_then(Option::as_deref);
            given.is_some_and(|given| !guid.is_empty() && given != guid)
        };
        folders.iter().find(|name| self.has(name) && !is_another(name))
    }
}

/// The fields which name an item among the items of its part, but its `guid`, with what its YAML says of them : no two
/// items of an account have all of them alike. `None` when the YAML does not say one of them, and for the states of the
/// API testing page, which have their `guid` only.
fn natural_key(model: Model, yaml: &Document) -> Option<Document> {
    let table: &[&str] = &["instanceName", "databaseName", "collectionName"];
    let fields: Vec<&str> = match model {
        Model::AmApiTestingStates => return None,
        Model::Schemas => table.to_vec(),
        Model::InstanceApiSettings => table.iter().copied().chain(["apiId"]).collect(),
        Model::SystemApiSettings => vec!["apiId"],
        Model::ApiUsers => vec!["username"],
        Model::WebSocketEvents => match yaml.get_str("apiCategory").ok()? {
            "INSTANCES" => {
                ["apiCategory"].into_iter().chain(table.iter().copied()).chain(["instanceApiName"]).collect()
            }
            "CUSTOM_APIS" => vec!["apiCategory", "customApiName"],
            "SYSTEM_APIS" => vec!["apiCategory", "systemApiName"],
            "WEB_SOCKET_EVENT" => vec!["apiCategory", "name"],
            _ => return None,
        },
        _ => vec!["name"],
    };
    let mut key = Document::new();
    for field in fields {
        let value = yaml.get(field).filter(|value| is_truthy(value))?;
        key.insert(field, value.clone());
    }
    if model == Model::UtilityClasses {
        key.insert("folderPath", folder_of_class(yaml));
    }
    Some(key)
}

/// The folder of a utility class : the first one when its YAML says none, as a save takes it.
fn folder_of_class(yaml: &Document) -> String {
    let folder = yaml.get("folderPath").filter(|folder| is_truthy(folder)).map(to_text).unwrap_or_default();
    if matches!(folder.trim(), "" | "/") {
        crate::sites::hooks::utility_classes::UTILITY_INITIAL.to_owned()
    } else {
        folder
    }
}

/// A key as a person reads it : `name: orders`.
fn said(key: &Document) -> String {
    key.iter().map(|(field, value)| format!("{field}: {}", to_text(value))).collect::<Vec<_>>().join(", ")
}

/// Why a folder which holds the same item as another one is not saved.
fn twice(other: &str, key: &str) -> String {
    format!(
        "The folder `{other}` has this item already ({key}). Give the item of this folder one of its own in its YAML, or delete one of the two folders."
    )
}

/// Why an item which was saved is not in its folder : another item has the folder of its name.
fn in_the_way(other: &str) -> String {
    format!(
        "The item was saved, but its name gives it the folder `{other}`, which another item has. Give it a name of its own : the settings file (`.config.ts`) of an item can give its name too."
    )
}

/// The YAML of an item folder of the tree of a reader.
fn yaml_of(reader: &Reader<'_>, model: Model, kind: SyncType, folder: &str) -> Option<Document> {
    let main = join(&[REPO, SRC, kinds::folder_in(&reader.fs, kind)]);
    reader.yaml_of_folder(model, &join(&[&main, folder]), folder)
}

/// The folder of an item where the reader looks for what it is told of it.
fn path_of(kind: SyncType, folder: &str) -> String {
    join(&[REPO, SRC, kind.folder(), folder])
}

/// The names the folder of an item can have, by what names the item : the one of today first, then the one of a
/// repository written before. None when nothing gives it one (the web socket event of an API which is gone).
async fn folders_of(writer: &Writer<'_>, model: Model, mut names: Document) -> Vec<String> {
    names.insert("user", writer.user.get("_id").cloned().unwrap_or(Bson::Null));
    let Ok((named, _)) = writer.name_and_yaml_name(model, &mut names).await else { return Vec::new() };
    let folder = kinds::folder_name(&named);
    if folder.is_empty() {
        return Vec::new();
    }
    if folder == named { vec![folder] } else { vec![folder, named] }
}

/// A row of the part, what names it among the others, and the names its folder can have.
struct Row {
    id: Bson,
    guid: String,
    key: Option<String>,
    folders: Vec<String>,
}

/// An item folder which was sent, and what its YAML says it is.
struct Sent {
    folder: String,
    guid: Option<String>,
    key: Option<Document>,
    names: Document,
}

/// The row each of the item folders `folders` of the tree of `reader` is saved into, put into `place` with the keys its
/// YAML has now, and the folders which are copies of another item. Gives the folders which can not be saved.
///
/// # Errors
///
/// What the database throws : nothing is saved then, a row which is there would be made a second time.
pub(super) async fn of_folders(
    app: &Arc<App>,
    writer: &mut Writer<'_>,
    reader: &Reader<'_>,
    kind: SyncType,
    folders: &[String],
    on_disk: &mut OnDisk,
    place: &mut InPlace,
) -> Result<Vec<Refused>, Thrown> {
    let Some(model) = super::model_of(kind).filter(|model| *model != Model::Users) else { return Ok(Vec::new()) };
    if hooks::is_model(model) {
        return of_hook_folders(writer, reader, kind, model, folders, on_disk, place).await;
    }
    let sent: Vec<Sent> = folders
        .iter()
        .map(|folder| {
            let yaml = yaml_of(reader, model, kind, folder).unwrap_or_default();
            let guid = yaml.get_str("guid").ok().map(str::trim).filter(|guid| !guid.is_empty()).map(str::to_owned);
            Sent { folder: folder.clone(), guid, key: natural_key(model, &yaml), names: names_of(&yaml) }
        })
        .collect();
    let given: HashSet<&str> = sent.iter().filter_map(|item| item.guid.as_deref()).collect();
    for item in &sent {
        on_disk.sent.insert(item.folder.clone(), item.guid.clone());
    }
    let on_disk = &*on_disk;

    // The rows these folders can be : the ones of their guids, and the ones of their natural keys.
    let user_id = lean(reader.user.get("_id").cloned().unwrap_or(Bson::Null));
    let select = Bson::String(NAMES.join(" "));
    let mut rows: Vec<Row> = Vec::new();
    let mut known: HashSet<String> = HashSet::new();
    let mut by_guid: HashMap<String, usize> = HashMap::new();
    let mut by_key: HashMap<String, usize> = HashMap::new();
    for some in sent.chunks(AT_A_TIME) {
        let guids: Vec<Bson> = some.iter().filter_map(|item| item.guid.clone().map(Bson::String)).collect();
        let mut either: Vec<Bson> = some.iter().filter_map(|item| item.key.clone().map(Bson::Document)).collect();
        if !guids.is_empty() {
            either.push(Bson::Document(doc! { "guid": { "$in": guids } }));
        }
        if either.is_empty() {
            continue;
        }
        let filter = doc! { "user": user_id.clone(), "$or": either };
        for row in generic::find(app, model, &filter, Some(&select), None, None, None).await? {
            let id = lean(row.get("_id").cloned().unwrap_or(Bson::Null));
            if !known.insert(to_text(&id)) {
                continue;
            }
            let guid = row.get("guid").filter(|guid| is_truthy(guid)).map(to_text).unwrap_or_default();
            if !guid.is_empty() {
                by_guid.insert(guid.clone(), rows.len());
            }
            let key = natural_key(model, &row).as_ref().map(said);
            if let Some(key) = &key {
                by_key.insert(key.clone(), rows.len());
            }
            rows.push(Row { id, guid, key, folders: folders_of(writer, model, row).await });
        }
    }

    let mut refused = Vec::new();
    let mut taken: HashSet<usize> = HashSet::new();
    for item in &sent {
        let at = path_of(kind, &item.folder);
        let is_its_folder = |row: usize| rows[row].folders.contains(&item.folder) && !taken.contains(&row);
        let elsewhere = |row: usize| on_disk.elsewhere(&rows[row].folders, &rows[row].guid, &item.folder);
        let of_guid = item.guid.as_deref().and_then(|guid| by_guid.get(guid)).copied();
        let key = item.key.as_ref().map(said);
        let of_key = key.as_ref().and_then(|key| by_key.get(key)).copied();
        let mut found = of_guid.filter(|row| is_its_folder(*row));
        if found.is_none() {
            // The folder of an item is that item, also when the files of another one were copied over it. Not when
            // another folder which was sent gives its guid : that one is the item, under a new name.
            found = of_key.filter(|row| is_its_folder(*row) && !given.contains(rows[*row].guid.as_str()));
            if found.is_none()
                && let Some(row) = of_guid
                && elsewhere(row).is_none()
                && !taken.contains(&row)
            {
                // The folder of its item is on the disk no more : it was renamed.
                found = Some(row);
            } else if of_guid.is_some() {
                // The item of this guid has its folder : this one was copied from it.
                place.copies.insert(at.clone());
            }
        }
        if found.is_none()
            && let Some(row) = of_key
        {
            if let Some(other) = elsewhere(row) {
                refused.push(Refused { folder: item.folder.clone(), why: twice(other, &key.unwrap_or_default()) });
                continue;
            }
            if on_disk.is_known() && !taken.contains(&row) && !given.contains(rows[row].guid.as_str()) {
                found = Some(row);
            }
        }
        if let Some(row) = found {
            // It gets the name of another item, which no other folder gives a new one : one folder can not hold both.
            if let Some(other) = of_key
                .filter(|other| *other != row && rows[row].key != key && !given.contains(rows[*other].guid.as_str()))
            {
                let folder = rows[other].folders.first().cloned().unwrap_or_default();
                refused.push(Refused { folder: item.folder.clone(), why: twice(&folder, &key.unwrap_or_default()) });
                continue;
            }
            taken.insert(row);
            place.rows.insert(at, rows[row].id.clone());
            continue;
        }
        // A new item, whose name gives it a folder which is there : the item of that folder has the name.
        let mut names = item.names.clone();
        names.remove("guid");
        if model == Model::UtilityClasses {
            names.insert("folderPath", folder_of_class(&names));
        }
        let own = folders_of(writer, model, names).await;
        if let Some(other) = on_disk.elsewhere(&own, "", &item.folder) {
            let name = item.names.get("name").map(|name| format!("name: {}", to_text(name)));
            let key = name.or(key).unwrap_or_default();
            refused.push(Refused { folder: item.folder.clone(), why: twice(other, &key) });
        }
    }
    keys_of_now(app, writer, reader, kind, model, place).await?;
    Ok(refused)
}

/// The keys the YAML of each chosen row has now : one the new YAML of its folder has no more goes out of the row.
async fn keys_of_now(
    app: &Arc<App>,
    writer: &mut Writer<'_>,
    reader: &Reader<'_>,
    kind: SyncType,
    model: Model,
    place: &mut InPlace,
) -> Result<(), Thrown> {
    let ids: Vec<Bson> = place.rows.values().cloned().collect();
    if ids.is_empty() {
        return Ok(());
    }
    let files = files_of_rows(writer, kind, ids).await?;
    let folder_of: HashMap<String, String> =
        files.folders.into_iter().map(|(folder, id)| (to_text(&id), join(&[REPO, &folder]))).collect();
    let now = for_local_client(app, files.fs, &reader.user);
    for (at, id) in &place.rows {
        if let Some(there) = folder_of.get(&to_text(id))
            && let Some(yaml) = now.yaml_of_folder(model, there, basename(there))
        {
            place.keys.insert(at.clone(), yaml.keys().cloned().collect());
        }
    }
    Ok(())
}

/// The files of some rows, as the server writes them.
struct OfRows {
    fs: MemFs,
    /// The id of the row of each folder (`src/custom_apis/orders`).
    folders: std::collections::BTreeMap<String, Bson>,
}

/// The files of the rows of these ids of a part. The writer is left as new.
async fn files_of_rows(writer: &mut Writer<'_>, kind: SyncType, ids: Vec<Bson>) -> Result<OfRows, Thrown> {
    let mut clean = MemFs::new();
    clean.mkdir_all(REPO);
    let written = writer.write_kind(kind, Some(doc! { "_id": { "$in": ids } })).await;
    let files =
        OfRows { folders: crate::project_files::rows_of(&writer.status), fs: std::mem::replace(&mut writer.fs, clean) };
    writer.status.clear();
    written.map(|()| files)
}

/// The hook of the YAML of a folder among the ones of the rows `rows` : the one of its id, else the one of its name in
/// its list of its place.
fn placed_of<'a>(
    names: &'a Folders,
    model: Model,
    rows: &[Document],
    yaml: &Document,
    by_id: bool,
) -> Option<&'a Placed> {
    let id = hooks::id_of(yaml);
    if by_id && !id.is_empty() {
        return names.of_hook_id(&id);
    }
    let list = yaml.get("hookType").and_then(List::of_hook_type)?;
    let place = hooks::place_of(model, yaml);
    let row = rows.iter().position(|row| hooks::place_of(model, row) == place)?;
    let position = hooks::hooks_of(&rows[row], list).iter().position(|hook| hook.get("name") == yaml.get("name"))?;
    names.placed.iter().find(|placed| placed.row == row && placed.list == list && placed.position == position)
}

/// Whether two names of folders are one on a disk which does not tell cases apart, as the folders of hooks are named.
fn is_same(one: &str, other: &str) -> bool {
    one.to_lowercase() == other.to_lowercase()
}

/// [`of_folders`] of a part of hooks : a folder is one hook, its row is the one of its place. A folder whose `_id` is the
/// one of a hook which has its folder on the disk was copied from it, it is a hook of its own.
async fn of_hook_folders(
    writer: &Writer<'_>,
    reader: &Reader<'_>,
    kind: SyncType,
    model: Model,
    folders: &[String],
    on_disk: &OnDisk,
    place: &mut InPlace,
) -> Result<Vec<Refused>, Thrown> {
    let user_id = lean(reader.user.get("_id").cloned().unwrap_or(Bson::Null));
    let rows = writer.rows(model, &doc! { "user": user_id }).await?;
    let names = hooks::folders(model, &rows);
    let mut refused = Vec::new();
    let mut ids: HashSet<String> = HashSet::new();
    for folder in folders {
        let Some(yaml) = yaml_of(reader, model, kind, folder).filter(hooks::is_hook_yaml) else { continue };
        let elsewhere = |other: &str| !is_same(other, folder) && on_disk.has(other);
        let id = hooks::id_of(&yaml);
        let its_own = !id.is_empty()
            && names.of_hook_id(&id).is_none_or(|placed| !elsewhere(&placed.folder))
            && ids.insert(id.clone());
        if its_own {
            continue;
        }
        if !id.is_empty() {
            place.copies.insert(path_of(kind, folder));
        }
        // Without an id it is the hook of its name in its list of its place : when that one has a folder of its own, one
        // of the two would take the other away.
        if let Some(other) = placed_of(&names, model, &rows, &yaml, false).filter(|placed| elsewhere(&placed.folder)) {
            let name = yaml.get("name").map(to_text).unwrap_or_default();
            refused.push(Refused { folder: folder.clone(), why: twice(&other.folder, &format!("name: {name}")) });
        }
    }
    Ok(refused)
}

/// What a local client is told of the folders it sent, but the errors.
#[derive(Debug, Default)]
pub(super) struct Told {
    /// The files which go back to it, by their paths (`/repo/src/custom_apis/orders/orders.yaml`) : the YAML of an item
    /// whose folder does not say its `guid` (a hook : its `_id`), every file of an item which has another folder.
    pub written: Document,
    /// The folders whose items have another folder than the one they were sent in (`src/custom_apis/orders 2` :
    /// `src/custom_apis/orders`) : the files of the new one are in `written`.
    pub moved: Document,
    /// The folders which are gone from the disk while their items are not, with the folders their items were sent in :
    /// a folder which was renamed, and nothing in it.
    pub left: Vec<(String, String)>,
    /// Whether it needs every file again : it is one of before, or its folders are the ones of a repository written
    /// before.
    pub everything: bool,
    /// The items which were saved, and whose names give them the folder of another item.
    pub in_the_way: Vec<Refused>,
}

/// What the local client which sent the folders a reader saved is told of them ([`Told`]) : its folders say what its
/// items are from then on.
///
/// # Errors
///
/// What the database throws.
pub(super) async fn told(
    writer: &mut Writer<'_>,
    reader: &Reader<'_>,
    kind: SyncType,
    on_disk: &OnDisk,
) -> Result<Told, Thrown> {
    let mut told = Told::default();
    let (Some(model), Saves::InPlace(place)) = (super::model_of(kind), &reader.saves) else { return Ok(told) };
    let main = join(&[REPO, SRC, kinds::folder_in(&reader.fs, kind)]);
    // A local client of before takes no files with an answer.
    let takes_files = on_disk.is_known() && basename(&main) == kind.folder();
    let of_hooks = hooks::is_kind(kind);
    let (rows, names) = if of_hooks && place.done.iter().any(|item| item.id.is_some()) {
        let user_id = lean(reader.user.get("_id").cloned().unwrap_or(Bson::Null));
        let rows = writer.rows(model, &doc! { "user": user_id }).await?;
        let names = hooks::folders(model, &rows);
        (rows, names)
    } else {
        (Vec::new(), Folders::default())
    };

    struct Back<'a> {
        folder: &'a String,
        id: &'a Bson,
        /// The folder of its item, when it is another one.
        to: Option<String>,
    }
    let mut back: Vec<Back<'_>> = Vec::new();
    for item in &place.done {
        let Some(id) = &item.id else { continue };
        for folder in &item.folders {
            let yaml = reader.yaml_of_folder(model, &join(&[&main, folder]), folder).unwrap_or_default();
            let is_copy = place.copies.contains(&path_of(kind, folder));
            let own: Vec<String> = if !of_hooks {
                folders_of(writer, model, item.names.clone()).await
            } else if hooks::is_hook_yaml(&yaml) {
                placed_of(&names, model, &rows, &yaml, !is_copy)
                    .map(|placed| placed.folder.clone())
                    .into_iter()
                    .collect()
            } else {
                // The folder of a row of hooks of a repository written before : everything is written as it is today.
                told.everything = true;
                continue;
            };
            let is_there =
                own.is_empty() || own.contains(folder) || (of_hooks && own.iter().any(|name| is_same(name, folder)));
            if !is_there {
                let to = own[0].clone();
                if on_disk.has(&to) {
                    told.in_the_way.push(Refused { folder: folder.clone(), why: in_the_way(&to) });
                    continue;
                }
                told.left.push((to.clone(), folder.clone()));
                if takes_files {
                    back.push(Back { folder, id, to: Some(to) });
                    continue;
                }
            }
            let guid = item.names.get("guid").map(to_text);
            let lacks = is_copy
                || guid.is_none()
                || yaml.get("guid").map(to_text) != guid
                || (of_hooks && hooks::id_of(&yaml).is_empty());
            if lacks && takes_files {
                back.push(Back { folder, id, to: None });
            } else if lacks && is_there {
                told.everything = true;
            }
        }
    }
    if back.is_empty() {
        return Ok(told);
    }
    let files = files_of_rows(writer, kind, back.iter().map(|item| item.id.clone()).collect()).await?;
    for Back { folder, id, to } in back {
        let at = path_of(kind, to.as_ref().unwrap_or(folder));
        if files.folders.get(at.strip_prefix(&format!("{REPO}/")).unwrap_or(&at)).map(to_text) != Some(to_text(id)) {
            // Another item is written to this folder too, or none is.
            told.everything = true;
            continue;
        }
        for (path, bytes) in files.fs.files_under(&at) {
            // Of an item which stays where it is the YAML only, and only the one it sent.
            let is_wanted =
                to.is_some() || (parent(path) == at && path.ends_with(kinds::YAML) && reader.fs.exists(path));
            if is_wanted {
                let file = doc! { "encoding": "base64", "content": am_value::base64::encode(bytes) };
                told.written.insert(path.clone(), file);
            }
        }
        if let Some(to) = &to {
            told.moved.insert(join(&[SRC, kind.folder(), folder]), join(&[SRC, kind.folder(), to]));
        }
    }
    Ok(told)
}
