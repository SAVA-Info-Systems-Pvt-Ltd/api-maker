//! The files of a repository read back into the items of an account (`GitUtilsHelper.write…ToDB`,
//! `GitUtilsHelper2.writeGitItemsToDB`, `writeVersionsToDB`, `readPreHooksAndPostHooks`).
//!
//! Every folder of the folder of a kind is an item : its YAML, with the code of its files put back where the
//! writers took it from. An item is saved the way the panel saves it, its steps included : into the row it is
//! ([`Saves::InPlace`]), or made again with the id its row had ([`Saves::Again`]). What goes wrong with an item is noted
//! under its folder (`errorsMap`) and the other items go on.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use bson::{Bson, Document, doc};

use am_sandbox::Family;
use am_value::js::value::{is_truthy, to_text};

use super::kinds::{self, DOCS_JSON, REPO, SRC, SyncType};
use super::memfs::{MemFs, basename, join, parent};
use super::write::lean_document;
use crate::app::App;
use crate::error::Thrown;
use crate::sites::generic::{self, Call, Operation, Origin};
use crate::sites::models::Model;

/// The errors of the items of a write, by the folder of their kind (`errorsMap`) : `{ <folder>: [{ name, errors }] }`.
pub type ErrorMap = Document;

/// An item of a branch which named the `guid` of another item of its part, read before it : the guid is what tells
/// the items of a part apart (a row of the database for each, unique for the account), so the branch could not be
/// saved. It got a guid of its own ([`own_guid`]), which the next commit writes to the branch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Renewed {
    /// The folder of the part in the repository (`Custom APIs`).
    pub part: String,
    /// The folder of the item.
    pub item: String,
    /// The guid the branch gives it, which the other item keeps.
    pub before: String,
    /// The guid it got.
    pub now: String,
}

impl Renewed {
    /// The line of the log of a pull which says it, and what the panel is told.
    #[must_use]
    pub fn line(&self) -> String {
        format!(
            "⚠ {} '{}' had the guid of another item of its part in the branch ({}) : it got its own ({}), which the next commit writes to the branch.",
            self.part, self.item, self.before, self.now
        )
    }
}

/// The guid an item which named the guid of another item of its part gets ([`Renewed`]) : a ULID which keeps the time
/// of the one it had, and whose rest comes from that guid and the folder of the item. Every pull of the branch gives
/// it the same one, until a commit writes it.
#[must_use]
pub fn own_guid(guid: &str, part: &str, item: &str) -> String {
    use sha2::Digest as _;
    const LETTERS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
    let time: String = guid
        .chars()
        .map(|letter| letter.to_ascii_uppercase())
        .filter(|letter| u8::try_from(*letter).is_ok_and(|byte| LETTERS.contains(&byte)))
        .take(10)
        .collect();
    let time = if time.len() == 10 { time } else { crate::sites::new_guid()[..10].to_owned() };
    let digest = sha2::Sha256::digest(format!("{guid}\u{0}{part}\u{0}{item}"));
    let rest: String = digest.iter().take(16).map(|byte| char::from(LETTERS[usize::from(byte & 31)])).collect();
    format!("{time}{rest}")
}

/// How the items of a tree are saved.
#[derive(Debug, Default)]
pub enum Saves {
    /// The row of an item goes, and the item is made again with the id the row had : a pull and a revert.
    #[default]
    Again,
    /// The row of an item is changed where it is, the way a page of the panel changes it : the local client
    /// ([`super::local`]), the folder of a project ([`crate::project_files`]). There is no moment without the item, and an
    /// item which is refused stays as it was.
    InPlace(Box<InPlace>),
}

/// What a save of items where they are needs to know ([`Saves::InPlace`]).
#[derive(Debug, Default)]
pub struct InPlace {
    /// Who saves : the claims of the person, as a request of the panel carries them.
    pub person: Document,
    /// Where the saves come from : a request of the panel, which reaches what the claims of the person reach
    /// ([`Origin::Request`]), or the folder of a project, saved as a pull saves ([`Origin::GitPull`], [`for_project`]).
    pub origin: Origin,
    /// Whether the files are the truth (the folder of a project) : the guid they give an item stays when no other item
    /// has it, a password of an API user which is another one is saved, and a key the YAML names no more takes the
    /// default of its model. Else what the row has stays : the files were written by the server and changed since.
    pub files_are_the_truth: bool,
    /// Whether the items are only checked : nothing is written.
    pub check: bool,
    /// The id of the row an item was written from, by the path of its folder (`/repo/src/custom_apis/orders`).
    pub rows: HashMap<String, Bson>,
    /// The keys the YAML of an item had before, by the path of its folder : one it has no more is taken out of the row.
    pub keys: HashMap<String, Vec<String>>,
    /// The id an item which is made gets, by the path of its folder : the one it had before it was deleted.
    pub ids: HashMap<String, Bson>,
    /// The folders whose files were copied from the ones of another item, by their paths : the `guid` they give (a hook :
    /// its `_id` too) is the one of that item, they get their own ([`super::sent`]).
    pub copies: HashSet<String>,
    /// What was saved.
    pub done: Vec<SavedItem>,
    /// The folders whose items were saved, but not all their files say ([`super::unused`]) : `(folder, what is told)`.
    pub warnings: Vec<(String, String)>,
}

/// An item which was saved where it is ([`InPlace`]).
#[derive(Debug, Clone, PartialEq)]
pub struct SavedItem {
    /// Its part.
    pub kind: SyncType,
    /// The folders it was read from, by their names.
    pub folders: Vec<String>,
    /// The id of its row. `None` of an item which was only checked and is not there yet.
    pub id: Option<Bson>,
    /// What names the item, its folder and its row (its `name`, its `guid`…), as it was saved ([`super::sent::names_of`]).
    /// Empty of an item which was only checked, and of the account itself.
    pub names: Document,
    /// Whether it was not there before.
    pub made: bool,
}

/// The keys of an item which are kept when its YAML names them no more : what tells the item apart, and what its YAML
/// does not always hold.
const KEPT: [&str; 6] = ["_id", "name", "guid", "user", "password", "apiUserPasswordChangedAt"];

/// The reader of the files of one account.
pub struct Reader<'a> {
    /// The application.
    pub app: &'a Arc<App>,
    /// The files.
    pub fs: MemFs,
    /// Who the items are saved for, as it was read.
    pub user: Document,
    /// The errors of the items, by the folder of their kind.
    pub errors: ErrorMap,
    /// Whether the items come from the local client (`isComingFromLocalClient`).
    pub from_local_client: bool,
    /// Whether a saved item changed its name or its path, which the local client gets everything again for
    /// (`dataModifiedByLocalClientPostHook`).
    pub renamed: bool,
    /// Whether every row of the kind of the account goes before the items are saved (`deleteAllOfUser`, a pull).
    pub delete_all: bool,
    /// Whether a pull of git runs (`isComingFromGitPull` for the user too).
    pub pulling: bool,
    /// `SYNC_WITHOUT_SECRET` : an API user whose password can not be read gets the default password path.
    pub without_secrets: bool,
    /// The item a revert takes back (`revertOnlyObj`) : the others of the folder are left as they are, the row of
    /// its id goes before it is saved again.
    pub revert_only: Option<Document>,
    /// The items a pull took away which the API testing page can point at, by their model : what the states of that
    /// page know each by ([`Reader::drop_states_of_gone_items`]).
    pub(super) taken: Vec<(Model, Document)>,
    /// The guids the items read so far gave, by their models : an item which gives one of them again gets its own.
    guids: HashSet<(Model, String)>,
    /// The items which named the guid of another item of their part, with the guid each got ([`Renewed`]).
    pub renewed: Vec<Renewed>,
    /// The items which were saved, by their models and their ids, and the websites (`None` for the model) : the
    /// other local clients of the account get the files the server writes of them.
    pub saved: Vec<(Option<Model>, Bson)>,
    /// How the items are saved.
    pub saves: Saves,
}

/// A value of an object, `undefined` when it has none.
fn given(object: &Document, key: &str) -> Bson {
    object.get(key).cloned().unwrap_or(Bson::Undefined)
}

/// The JavaScript error of a value which is no text where a path needs one.
fn path_text(value: &Bson) -> Result<String, Bson> {
    let received = match value {
        Bson::String(text) => return Ok(text.clone()),
        Bson::Undefined => "undefined".to_owned(),
        Bson::Null => "null".to_owned(),
        Bson::Int32(_) | Bson::Int64(_) | Bson::Double(_) => format!("type number ({})", to_text(value)),
        Bson::Boolean(flag) => format!("type boolean ({flag})"),
        Bson::Array(_) => "an instance of Array".to_owned(),
        _ => "an instance of Object".to_owned(),
    };
    Err(error_of(&format!("The \"path\" argument must be of type string. Received {received}")))
}

/// An error as the writers report it (`{ message }`).
fn error_of(message: &str) -> Bson {
    Bson::Document(doc! { "message": message })
}

/// The moment the YAML of an API user says its password was set (`apiUserPasswordChangedAt`), as a date : `None`
/// when the YAML says none, or something which is no date (the save then keeps its own moment).
pub(super) fn password_moment(of_git: Option<&Bson>) -> Option<Bson> {
    match of_git? {
        Bson::DateTime(date) => Some(Bson::DateTime(*date)),
        Bson::String(text) => {
            am_value::js::date::parse(text).map(|millis| Bson::DateTime(bson::DateTime::from_millis(millis)))
        }
        _ => None,
    }
}

/// The code of the version in use of an item : the one which is active, else its `Original` (`-1`), else its first
/// one. `None` for an item without versions, or whose version has no code.
pub(crate) fn code_in_use(item: &Document) -> Option<Bson> {
    let versions: Vec<&Document> = item.get_array("versions").ok()?.iter().filter_map(Bson::as_document).collect();
    let in_use = versions
        .iter()
        .find(|version| version.get("isActive").is_some_and(is_truthy))
        .or_else(|| {
            versions.iter().find(|version| version.get("version").is_some_and(|number| to_text(number) == "-1"))
        })
        .or_else(|| versions.first())?;
    in_use.get("apiCodeStr").filter(|code| is_truthy(code)).cloned()
}

impl Reader<'_> {
    /// `readFileSyncMemFS` : the text of a file, `undefined` when there is none.
    fn file(&self, path: &str) -> Bson {
        self.fs.read_text(path).map_or(Bson::Undefined, Bson::String)
    }

    /// The file of a piece of code : `<stem>.ts`, its path all the same when it is not there (which reads as
    /// `undefined`), and whether it is there.
    ///
    /// The name of the file is the name of what holds the code as a folder takes it ([`kinds::folder_name`]), or, in
    /// a repository written before, that name as it is.
    fn code_file(&self, stem: &str) -> (String, bool) {
        self.file_named(stem, Family::JavaScript.extension())
    }

    /// [`Reader::code_file`] with an extension.
    fn file_named(&self, stem: &str, extension: &str) -> (String, bool) {
        let (dir, name) = stem.rsplit_once('/').unwrap_or(("", stem));
        let as_folder = kinds::folder_name(name);
        let names: &[&str] =
            if as_folder == name || as_folder.is_empty() { &[name] } else { &[as_folder.as_str(), name] };
        for name in names {
            let path = format!("{dir}/{name}{extension}");
            if self.fs.exists(&path) {
                return (path, true);
            }
        }
        (format!("{stem}{extension}"), false)
    }

    /// What the files of an item are named in its folder `path`, before `.yaml`, `.config.ts`… : the name of the
    /// folder. A folder whose YAML is named otherwise (a version of a repository written before, put where the item
    /// is today; a folder somebody renamed) : the name of its one YAML.
    fn stem_in(&self, path: &str, name: &str) -> String {
        if self.fs.exists(&join(&[path, &format!("{name}{}", kinds::YAML)])) {
            return name.to_owned();
        }
        let mut yamls = self
            .fs
            .read_dir(path)
            .into_iter()
            .filter(|entry| !entry.is_folder)
            .filter_map(|entry| entry.name.strip_suffix(kinds::YAML).map(str::to_owned));
        match (yamls.next(), yamls.next()) {
            (Some(only), None) => only,
            _ => name.to_owned(),
        }
    }

    /// The folder `name` names in `parent` : the name as a folder takes it, or, in a repository written before, the
    /// name as it is.
    fn folder_of(&self, parent: &str, name: &str) -> String {
        let as_it_is = join(&[parent, name]);
        let as_folder = join(&[parent, &kinds::folder_name(name)]);
        if !self.fs.exists(&as_folder) && self.fs.exists(&as_it_is) { as_it_is } else { as_folder }
    }

    /// The code of an item which is one file next to its YAML (`<stem>.ts` : its script, its tests) put back into
    /// `field`, read by [`Reader::code_file`].
    fn put_code(&self, item: &mut Document, field: &str, stem: &str) {
        let (path, _) = self.code_file(stem);
        item.insert(field, self.file(&path));
    }

    /// Settings (the settings of an API, a schema, the Basic Info of a custom API, what a
    /// token generator is) put back into `field` : the one file `<stem>.ts`.
    fn put_settings(&self, item: &mut Document, field: &str, stem: &str) {
        let (path, _) = self.file_named(stem, kinds::SETTINGS_EXTENSION);
        item.insert(field, self.file(&path));
    }

    /// Notes an error of an item under the folder of its kind.
    pub(crate) fn note(&mut self, folder: &str, name: &str, errors: Vec<Bson>) {
        let mut list = match self.errors.get(folder) {
            Some(Bson::Array(list)) => list.clone(),
            _ => Vec::new(),
        };
        list.push(Bson::Document(doc! { "name": name, "errors": errors }));
        self.errors.insert(folder, list);
    }

    /// The writer of a part (`write…ToDB` of the local client and of a pull) : every item of its folder.
    ///
    /// # Errors
    ///
    /// What the part throws as a whole (the user file which is not there, a part which is no list of items).
    pub async fn read_kind(&mut self, kind: SyncType) -> Result<(), Thrown> {
        if kind == SyncType::AdminUser {
            return self.read_user().await;
        }
        if kind == SyncType::SsrWebsites {
            return crate::ssr::git::read(self).await;
        }
        let Some(model) = super::model_of(kind) else { return Ok(()) };
        if self.delete_all {
            self.delete_rows(model, kind).await?;
        }
        self.read_items(model, kind).await;
        Ok(())
    }

    /// The rows of a kind of the account deleted as the panel deletes them, as a pull does
    /// (`MongooseModelUtils.delete` with `isComingFromGitPull`) : the shared saved states only, for the states of the
    /// API testing page.
    async fn delete_rows(&mut self, model: Model, kind: SyncType) -> Result<(), Thrown> {
        let user = given(&self.user, "_id");
        let filter = if kind == SyncType::ApiTestingStates {
            doc! { "user": user, "kind": "SAVED", "scope": "SHARED" }
        } else {
            doc! { "user": user }
        };
        // The rows as the database has them : each is handed to its removal as the document it was, which the
        // removal would else read once more.
        let filter = generic::cast_filter(model, &filter)?;
        let documents = generic::documents(self.app, model).await;
        let rows: Vec<Document> =
            crate::db::all(documents.find(filter)).await.map_err(crate::engine::mongo::exception)?;
        for row in rows {
            if let Some(known_by) = crate::sites::hooks::testing_states::states_of(model, &row) {
                self.taken.push((model, known_by));
            }
            let mut call = Call::new(model, Operation::Remove);
            call.id = row.get("_id").map(|id| to_text(&super::write::lean(id.clone())));
            call.origin = Origin::GitPull;
            call.old = Some(row);
            let answer = generic::run(self.app, &mut call).await;
            if !answer.get("success").is_some_and(is_truthy) {
                let errors = answer.get_array("errors").cloned().unwrap_or_default();
                return Err(Thrown::Errors(
                    errors.into_iter().filter_map(|error| error.as_document().cloned()).collect(),
                ));
            }
        }
        Ok(())
    }

    /// The states of the API testing page of the items a pull took away and did not save again : the branch has them
    /// no more, nothing can replay their states. The states of every other item stay, each person's own ones too
    /// (no repository has those) : a pull takes an item away only to save it again.
    pub(super) async fn drop_states_of_gone_items(&mut self) {
        let user = given(&self.user, "_id");
        let mut taken = std::mem::take(&mut self.taken);
        while let Some((model, _)) = taken.first().cloned() {
            let (of_model, rest): (Vec<_>, Vec<_>) = taken.into_iter().partition(|(other, _)| *other == model);
            taken = rest;
            // What the items which are there now are known by : one read for the model.
            let select = Bson::String("guid name instanceName databaseName collectionName".to_owned());
            let Ok(rows) =
                generic::find(self.app, model, &doc! { "user": user.clone() }, Some(&select), None, None, None).await
            else {
                continue;
            };
            let there: std::collections::HashSet<String> = rows
                .iter()
                .filter_map(|row| crate::sites::hooks::testing_states::states_of(model, row))
                .map(|known_by| known_by.to_string())
                .collect();
            for (_, known_by) in of_model {
                if there.contains(&known_by.to_string()) {
                    continue;
                }
                let mut gone = doc! { "user": user.clone() };
                gone.extend(known_by);
                crate::sites::hooks::testing_states::remove_states(self.app, gone).await;
            }
        }
    }

    /// `writeGitItemsToDB` : the items of the folders of a kind, in the folder of the kind as the tree has it (the
    /// one of today, or the one of a repository written before). What goes wrong is noted under the name of the kind.
    async fn read_items(&mut self, model: Model, kind: SyncType) {
        let folder = kinds::folder_in(&self.fs, kind);
        let plain = join(&[REPO, SRC, folder]);
        let main = if self.fs.exists(&plain) {
            plain
        } else {
            match self.admin_path_of_old_layout() {
                Some((admin_path, _)) => join(&[REPO, SRC, &admin_path, kind.name()]),
                None => plain,
            }
        };
        if super::hooks::is_model(model) {
            crate::boxed(self.read_hook_items(model, kind.name(), &main)).await;
            return;
        }
        let names: Vec<String> = self.fs.read_dir(&main).into_iter().map(|entry| entry.name).collect();
        for name in names {
            crate::boxed(self.read_item(model, kind.name(), &main, &name)).await;
        }
    }

    /// The rows of a part of hooks, read from its folders and saved : the hooks of one place are one row
    /// ([`Reader::hook_rows_in`]).
    async fn read_hook_items(&mut self, model: Model, folder: &str, main: &str) {
        for (mut item, names, partial) in self.hook_rows_in(model, folder, main) {
            let label = names.first().cloned().unwrap_or_default();
            self.own_guid_of(model, folder, &label, &mut item);
            if let Some(only) = &self.revert_only
                && super::revert::skipped_by_revert(model, only, &item)
            {
                continue;
            }
            crate::boxed(self.save_item(model, folder, &names, item, partial, None)).await;
        }
    }

    /// The rows of hooks the folders of a part hold, without saving them : a folder of a hook ([`super::hooks`]), or,
    /// in a repository written before, a folder of a row of hooks (its YAML, `pre-hooks/<name>.ts`,
    /// `post-hooks/<name>.ts`). The hooks of one place make one row. Each row comes with the folders it was read from,
    /// and whether it was read from folders of hooks only : those can be some hooks of a row (the local client sends
    /// the folders it changed), which are put into the row of their place.
    pub(super) fn hook_rows_in(
        &mut self,
        model: Model,
        folder: &str,
        main: &str,
    ) -> Vec<(Document, Vec<String>, bool)> {
        use super::hooks::{self, ReadHook};
        let mut rows: Vec<(Document, Vec<String>, bool)> = Vec::new();
        let mut single: Vec<ReadHook> = Vec::new();
        let names: Vec<String> = self.fs.read_dir(main).into_iter().map(|entry| entry.name).collect();
        for name in names {
            let path = join(&[main, &name]);
            if !self.fs.is_folder(&path) {
                continue;
            }
            let Some(item) = self.yaml_of_folder(model, &path, &name) else { continue };
            if hooks::is_hook_yaml(&item) {
                let Some(mut read) = ReadHook::of_yaml(model, &name, item) else { continue };
                if self.is_copy(folder, &name) {
                    read.hook.remove("_id");
                    read.row.remove("guid");
                }
                let stem = self.stem_in(&path, &name);
                let (code, _) = self.code_file(&join(&[&path, &stem]));
                read.hook.insert("hookCode", self.file(&code));
                single.push(read);
            } else {
                let mut item = item;
                if let Err(error) = self.before(model, main, &name, &mut item) {
                    self.note(folder, &name, vec![error]);
                    continue;
                }
                rows.push((item, vec![name], false));
            }
        }
        for (row, names) in hooks::rows_of(model, single) {
            let place = hooks::place_of(model, &row);
            match rows.iter_mut().find(|(other, _, _)| hooks::place_of(model, other) == place) {
                // A folder of a row written before and folders of its hooks (a tree changed by hand) : one row.
                Some((other, other_names, _)) => {
                    hooks::merge_into(other, &row);
                    other_names.extend(names);
                }
                None => rows.push((row, names, true)),
            }
        }
        rows
    }

    /// The YAML of the folder of an item, as an object : `<name>.yaml`, the file of the name of a utility class, else
    /// the one YAML of the folder. The dates of a row are the database's : one typed into a file must not date it.
    /// `None` for what is no object (it fails on the way in the Node.js backend, and the item is left without a word).
    pub(super) fn yaml_of_folder(&self, model: Model, path: &str, name: &str) -> Option<Document> {
        let yaml = self.yaml_path_of_folder(model, path, name);
        let text = self.fs.read_text(&yaml).filter(|text| !text.is_empty()).unwrap_or_else(|| "{}".to_owned());
        let Bson::Document(mut item) = am_value::yaml_parse::parse_or_empty(&text) else { return None };
        item.remove("createdAt");
        item.remove("updatedAt");
        Some(item)
    }

    /// Which file is the YAML of the folder of an item : not there for a folder with several of them, none of which has its
    /// name.
    pub(super) fn yaml_path_of_folder(&self, model: Model, path: &str, name: &str) -> String {
        let mut yaml = join(&[path, &format!("{name}{}", kinds::YAML)]);
        if model == Model::UtilityClasses && !self.fs.exists(&yaml) {
            // The folder is `<folders>--<name>` (` -- ` in a repository written before), the file is the name.
            let file = name
                .split(" -- ")
                .nth(1)
                .or_else(|| name.rsplit_once("--").map(|(_, file)| file))
                .unwrap_or("undefined");
            yaml = join(&[path, &format!("{file}{}", kinds::YAML)]);
        }
        if !self.fs.exists(&yaml) {
            yaml = join(&[path, &format!("{}{}", self.stem_in(path, name), kinds::YAML)]);
        }
        yaml
    }

    /// `getAdminPathFromRepoFS` : the folder of the administrator in repositories of the old layout
    /// (`src/<apiPath>/Admin user/<name>`).
    fn admin_path_of_old_layout(&self) -> Option<(String, String)> {
        let first = self.fs.read_dir(&join(&[REPO, SRC])).into_iter().next()?.name;
        let name = self.fs.read_dir(&join(&[REPO, SRC, &first, SyncType::AdminUser.name()])).into_iter().next()?.name;
        Some((first, name))
    }

    /// Whether the files of a folder were copied from the ones of another item ([`InPlace::copies`]).
    fn is_copy(&self, part: &str, name: &str) -> bool {
        let Saves::InPlace(place) = &self.saves else { return false };
        !place.copies.is_empty()
            && SyncType::of_name(part)
                .is_some_and(|kind| place.copies.contains(&join(&[REPO, SRC, kind.folder(), name])))
    }

    /// Gives an item which gives the guid of an item of its part read before it a guid of its own ([`Renewed`]).
    pub(super) fn own_guid_of(&mut self, model: Model, part: &str, name: &str, item: &mut Document) {
        let Some(guid) = item.get_str("guid").ok().filter(|guid| !guid.trim().is_empty()).map(str::to_owned) else {
            return;
        };
        if self.guids.insert((model, guid.clone())) {
            return;
        }
        let mut own = own_guid(&guid, part, name);
        if self.guids.contains(&(model, own.clone())) {
            own = crate::sites::new_guid();
        }
        self.guids.insert((model, own.clone()));
        item.insert("guid", own.clone());
        self.renewed.push(Renewed { part: part.to_owned(), item: name.to_owned(), before: guid, now: own });
    }

    /// `processOneFolderOfGitItem` : one item, from its folder.
    async fn read_item(&mut self, model: Model, folder: &str, main: &str, name: &str) {
        let path = join(&[main, name]);
        if !self.fs.is_folder(&path) {
            return;
        }
        let Some(mut item) = self.yaml_of_folder(model, &path, name) else { return };
        if self.is_copy(folder, name) {
            item.remove("guid");
        }
        // Two items of a part which give one guid (a folder copied by hand) :
        // the database keeps one row of a guid for an account, and the second save would end the whole pull. The
        // first keeps it, the next one gets its own.
        self.own_guid_of(model, folder, name, &mut item);

        // `decideProceedOrNotForRevertObject` : a revert takes back one item only.
        let only = self.revert_only.clone();
        if let Some(only) = &only
            && super::revert::skipped_by_revert(model, only, &item)
        {
            return;
        }

        // Since when the password of an API user is what it is, as the repository says it : for an API user with a
        // password of its own.
        let password_since = if model == Model::ApiUsers && item.get("password").is_some_and(is_truthy) {
            password_moment(item.get("apiUserPasswordChangedAt"))
        } else {
            None
        };
        if let Err(error) = self.before(model, main, name, &mut item) {
            self.note(folder, name, vec![error]);
            return;
        }
        self.save_item(model, folder, &[name.to_owned()], item, false, password_since).await;
    }

    /// The end of `processOneFolderOfGitItem` : an item read from its folders saved the way the panel saves it. What
    /// goes wrong is noted under each of the folders (`names`). `partial` : a row of hooks read from folders of hooks,
    /// which may be some of the hooks of the row only : they are put into the row of their place
    /// ([`super::hooks::merge_into`]), the others stay.
    async fn save_item(
        &mut self,
        model: Model,
        folder: &str,
        names: &[String],
        mut item: Document,
        partial: bool,
        password_since: Option<Bson>,
    ) {
        let user_id = given(&self.user, "_id");
        item.insert("user", user_id.clone());
        let is_developer = self.user.get("userType").and_then(Bson::as_str) == Some("DEVELOPER");
        if is_developer && model == Model::Schedulers {
            item.insert("isDevUserItem", true);
        }
        if matches!(self.saves, Saves::InPlace(_)) {
            crate::boxed(self.save_in_place(model, folder, names, item, partial, password_since)).await;
            return;
        }
        // The row of the item a revert takes back goes, when it is one of the account : the page names it by its id,
        // and the id of a row of another account names nothing here (the Node.js backend takes any row away).
        let mut replaced: Option<Document> = None;
        let mut gone: Option<Document> = None;
        let only = self.revert_only.clone();
        if let Some(id) = only.as_ref().and_then(|only| only.get("_id")).filter(|id| is_truthy(id)) {
            let filter = doc! { "_id": id.clone(), "user": user_id };
            // What can not be read ends the item without a word (`Promise.allSettled`).
            let Ok(found) = generic::find_one(self.app, model, &filter, None).await else { return };
            replaced = found;
            if let Ok(cast) = generic::cast_filter(model, &filter) {
                gone = generic::documents(self.app, model).await.find_one_and_delete(cast).await.ok().flatten();
                generic::written(self.app, model).await;
            }
        }
        if let Some(id) = replaced.as_ref().and_then(|row| row.get("_id")).filter(|id| is_truthy(id)) {
            item.insert("_id", id.clone());
        }

        if super::hooks::is_model(model) {
            super::hooks::without_orders(&mut item);
            super::hooks::with_ids(&mut item);
        }
        let answer = self.save(model, Bson::Document(item)).await;
        let errors = answer.get("errors").and_then(Bson::as_array).cloned().unwrap_or_default();
        if errors.is_empty() {
            self.renamed_by(model, &answer, replaced.as_ref());
            if let Some(id) = answer.get("data").and_then(Bson::as_document).and_then(|data| data.get("_id")) {
                self.saved.push((Some(model), id.clone()));
            }
            if let Some(since) = password_since {
                self.keep_password_moment(&answer, since).await;
            }
            return;
        }
        for name in names {
            self.note(folder, name, errors.clone());
        }
        if let Some(row) = gone {
            self.put_row_back(model, folder, names, &row).await;
        }
    }

    /// The row which went for an item that could not be saved, written as it was : without the checks of a save, which
    /// refuse the row for the reason they refused the item (what it names is not there). A row which can not be
    /// written either is told with the errors of the item : nothing of it is left but in Git.
    async fn put_row_back(&mut self, model: Model, folder: &str, names: &[String], row: &Document) {
        let put = generic::documents(self.app, model).await.insert_one(row).await;
        generic::written(self.app, model).await;
        if let Err(error) = put {
            let message = format!("The item could not be put back as it was : {error}");
            tracing::error!("{folder} {names:?} : {message}");
            for name in names {
                self.note(folder, name, vec![error_of(&message)]);
            }
        }
    }

    /// An item read from its folders saved where it is : the row it was written from is changed, as a page of the panel
    /// changes it (the steps of its model run, what points at it is renamed, every tab is told). An item which is not
    /// there is made. What goes wrong is noted under each of its folders, and the row stays as it was.
    async fn save_in_place(
        &mut self,
        model: Model,
        folder: &str,
        names: &[String],
        mut item: Document,
        partial: bool,
        password_since: Option<Bson>,
    ) {
        let Some(kind) = SyncType::of_name(folder) else { return };
        let at = |name: &String| join(&[REPO, SRC, kind.folder(), name]);
        let Saves::InPlace(place) = &self.saves else { return };
        let (person, check, origin, truth) =
            (place.person.clone(), place.check, place.origin, place.files_are_the_truth);
        let named = names.iter().find_map(|name| place.rows.get(&at(name)).cloned());
        let given_id = names.iter().find_map(|name| place.ids.get(&at(name)).cloned());
        let keys: Vec<String> = names.iter().filter_map(|name| place.keys.get(&at(name))).flatten().cloned().collect();
        let user_id = given(&self.user, "_id");

        // The row : of hooks the one of their place, else the one the folder was written from.
        let filter = if super::hooks::is_model(model) {
            let mut by_place = doc! { "user": user_id.clone() };
            for key in super::hooks::place_keys(model) {
                by_place.insert(*key, item.get(*key).cloned().unwrap_or(Bson::Null));
            }
            Some(by_place)
        } else {
            named.map(|id| doc! { "_id": id, "user": user_id.clone() })
        };
        let row = match filter {
            Some(filter) => match generic::find_one(self.app, model, &filter, None).await {
                Ok(row) => row,
                Err(thrown) => {
                    self.note_thrown(folder, names, thrown);
                    return;
                }
            },
            None => None,
        };
        if partial && let Some(row) = &row {
            item = hooks_in_row(row, &item);
        }
        if super::hooks::is_model(model) {
            super::hooks::without_orders(&mut item);
            super::hooks::with_ids(&mut item);
        }
        let said = super::unused::said_in_yaml(model, &item);
        let made = row.is_none();
        let mut gone: Vec<String> = Vec::new();
        // The guid the files give the item, when the files are the truth : one it does not keep is written back.
        let given_guid = item.get_str("guid").ok().filter(|guid| truth && !guid.trim().is_empty()).map(str::to_owned);
        let mut new_password = false;
        let mut call = match &row {
            Some(row) => {
                // The password of an API user which is there is not in its files to change : the tokens it gave stay.
                // When the files are the truth, one which is another one is saved.
                new_password = model == Model::ApiUsers && truth && self.password_is_another(&item, row);
                if model == Model::ApiUsers && !new_password {
                    item.remove("password");
                    item.remove("apiUserPasswordChangedAt");
                }
                // The guid is what tells the item apart in Git : it stays the one of the row, or the one the files
                // give, when they are the truth and no other item has it.
                let of_row = row.get("guid").filter(|guid| is_truthy(guid)).cloned();
                let keeps_given = match &given_guid {
                    Some(given) if of_row.as_ref().and_then(Bson::as_str) == Some(given.as_str()) => true,
                    Some(_) => self.guid_is_free(model, &item).await,
                    None => false,
                };
                if !keeps_given && let Some(guid) = of_row {
                    if let Some(before) = given_guid.clone() {
                        self.guid_not_kept(folder, names, before, &guid);
                    }
                    item.insert("guid", guid);
                }
                gone = keys
                    .into_iter()
                    .filter(|key| !KEPT.contains(&key.as_str()))
                    .filter(|key| !item.contains_key(key) && row.get(key).is_some())
                    .collect();
                // The documentation of an API is a file of its own, which can be taken away.
                if matches!(item.get("apiDocs"), Some(Bson::Undefined)) && row.get("apiDocs").is_some_and(is_truthy) {
                    gone.push("apiDocs".to_owned());
                }
                if truth {
                    defaults_of_gone_keys(model, &mut item, &mut gone);
                }
                let mut call = Call::new(model, Operation::Change);
                call.id = row.get("_id").map(|id| to_text(&super::write::lean(id.clone())));
                call
            }
            None => {
                if let Some(id) = given_id {
                    item.insert("_id", id);
                }
                if !self.guid_is_free(model, &item).await {
                    let guid = crate::sites::new_guid();
                    if let Some(before) = given_guid.clone() {
                        self.guid_not_kept(folder, names, before, &Bson::String(guid.clone()));
                    }
                    item.insert("guid", guid);
                }
                Call::new(model, Operation::Create)
            }
        };
        call.body = Bson::Document(item);
        call.person = Some(person);
        call.origin = origin;
        call.checking = check;
        if check {
            match generic::check(self.app, &mut call).await {
                Ok(()) => {
                    self.item_done(kind, names, row.and_then(|row| row.get("_id").cloned()), Document::new(), made);
                }
                Err(thrown) => self.note_thrown(folder, names, thrown),
            }
            return;
        }
        let answer = generic::run(self.app, &mut call).await;
        let errors = answer.get("errors").and_then(Bson::as_array).cloned().unwrap_or_default();
        if !errors.is_empty() || !answer.get("success").is_some_and(is_truthy) {
            for name in names {
                self.note(folder, name, errors.clone());
            }
            return;
        }
        let id = match &row {
            Some(row) => row.get("_id").cloned(),
            None => answer.get("data").and_then(Bson::as_document).and_then(|data| data.get("_id")).cloned(),
        };
        if let Some(id) = &id
            && !gone.is_empty()
            && let Err(thrown) = self.take_out(model, id, &gone).await
        {
            self.note_thrown(folder, names, thrown);
        }
        if (made || new_password)
            && let Some(since) = password_since
        {
            self.keep_password_moment(&answer, since).await;
        }
        self.renamed_by(model, &answer, row.as_ref());
        if let Some(id) = &id {
            self.saved.push((Some(model), super::write::lean(id.clone())));
        }
        let after = answer.get("data").and_then(Bson::as_document);
        let mut warnings = Vec::new();
        for name in names {
            let stem = self.stem_in(&at(name), name);
            let told = after.and_then(|after| super::unused::warning(model, &stem, &said, row.as_ref(), after));
            warnings.extend(told.map(|told| (name.clone(), told)));
        }
        if let Saves::InPlace(place) = &mut self.saves {
            place.warnings.extend(warnings);
        }
        let named = after.map(super::sent::names_of).unwrap_or_default();
        self.item_done(kind, names, id, named, made);
    }

    /// Notes an item whose files gave a guid it does not keep (the one of another item, or of none when its row has its
    /// own) : its files are written again with the one it has ([`Renewed`]).
    fn guid_not_kept(&mut self, folder: &str, names: &[String], before: String, now: &Bson) {
        let item = names.first().cloned().unwrap_or_default();
        self.renewed.push(Renewed { part: folder.to_owned(), item, before, now: to_text(now) });
    }

    /// Whether an API user read from its files gives another password than the one its row keeps : the files give it
    /// encrypted for the way ([`Reader::password_for_the_way`]), the row for the database. None given is no other one.
    fn password_is_another(&self, item: &Document, row: &Document) -> bool {
        let Some(given) = item.get("password").filter(|password| is_truthy(password)).map(to_text) else {
            return false;
        };
        let settings = &self.app.settings.am;
        let given =
            am_crypto::passphrase::decrypt(am_crypto::passphrase::Cipher::Aes, &given, &settings.pass_communication);
        let kept = row
            .get("password")
            .filter(|password| is_truthy(password))
            .map(|kept| am_crypto::fixed_iv::decrypt(&to_text(kept), &settings.pass_db_encrypt_decrypt));
        !matches!((given, kept), (Ok(given), Some(Ok(kept))) if given == kept)
    }

    /// Whether no item of the account has the guid of an item which is made, and it has one.
    async fn guid_is_free(&self, model: Model, item: &Document) -> bool {
        let Some(guid) = item.get_str("guid").ok().filter(|guid| !guid.trim().is_empty()) else { return false };
        let filter = doc! { "guid": guid, "user": given(&self.user, "_id") };
        matches!(generic::find_one(self.app, model, &filter, None).await, Ok(None))
    }

    /// Takes values out of a row : the keys the YAML of its item names no more.
    async fn take_out(&self, model: Model, id: &Bson, keys: &[String]) -> Result<(), Thrown> {
        let filter = generic::cast_filter(model, &doc! { "_id": super::write::lean(id.clone()) })?;
        let unset: Document = keys.iter().map(|key| (key.clone(), Bson::String(String::new()))).collect();
        let documents = generic::documents(self.app, model).await;
        documents.update_one(filter, doc! { "$unset": unset }).await.map_err(crate::engine::mongo::exception)?;
        generic::written(self.app, model).await;
        Ok(())
    }

    /// Notes what was thrown for an item under each of its folders.
    fn note_thrown(&mut self, folder: &str, names: &[String], thrown: Thrown) {
        let errors: Vec<Bson> = match thrown {
            Thrown::Errors(errors) => errors.into_iter().map(Bson::Document).collect(),
            Thrown::Exception(exception) => vec![error_of(&exception.message)],
            Thrown::NotDone(what) => vec![error_of(what)],
        };
        for name in names {
            self.note(folder, name, errors.clone());
        }
    }

    /// Notes an item which was saved where it is, or checked.
    fn item_done(&mut self, kind: SyncType, folders: &[String], id: Option<Bson>, names: Document, made: bool) {
        if let Saves::InPlace(place) = &mut self.saves {
            let id = id.map(super::write::lean);
            place.done.push(SavedItem { kind, folders: folders.to_vec(), id, names, made });
        }
    }

    /// The tokens of an API user are the ones of its password : a token says since when its password is what it is
    /// (`apiUserPasswordChangedAt`), and is refused once that moment moved. A save with a password moves it to now,
    /// which is right for a password somebody typed. An API user read from the repository is saved with the
    /// password the repository keeps for it, and the repository says since when that is its password : that moment
    /// is the one which is stored. So a pull does not end every token of the account each time it runs (the password
    /// did not change), the account and its branch are the same after it, and a password which did change comes
    /// with the moment it changed.
    async fn keep_password_moment(&self, answer: &Document, since: Bson) {
        let Some(saved) = answer.get("data").and_then(Bson::as_document) else { return };
        let Some(id) = saved.get("_id").cloned() else { return };
        let Ok(filter) = generic::cast_filter(Model::ApiUsers, &doc! { "_id": id }) else { return };
        let documents = generic::documents(self.app, Model::ApiUsers).await;
        match documents.update_one(filter, doc! { "$set": { "apiUserPasswordChangedAt": since } }).await {
            Ok(_) => generic::written(self.app, Model::ApiUsers).await,
            Err(error) => tracing::warn!(%error, "the moment the password of an API user was set could not be kept"),
        }
    }

    /// `revertMainConfigYAML` of most parts : the item `only` names read back from the folder of its part.
    pub(crate) async fn revert_items(&mut self, kind: SyncType, model: Model, only: Document) {
        let previous = self.revert_only.replace(only);
        self.read_items(model, kind).await;
        self.revert_only = previous;
    }

    /// `saveEntryInDatabase` : the save of the panel (`POST`), as a pull saves (`isComingFromGitPull`).
    async fn save(&self, model: Model, body: Bson) -> Document {
        let mut call = Call::new(model, Operation::Create);
        call.body = body;
        call.origin = Origin::GitPull;
        generic::run(self.app, &mut call).await
    }

    /// `dataModifiedByLocalClientPostHook` : a saved item whose name or path changed, a row of hooks one of whose
    /// hooks was renamed or taken away (the folders of its hooks are named by them).
    fn renamed_by(&mut self, model: Model, answer: &Document, old: Option<&Document>) {
        if !answer.get("success").is_some_and(is_truthy) {
            return;
        }
        let (Some(new), Some(old)) = (answer.get("data").and_then(Bson::as_document), old) else { return };
        if super::hooks::is_model(model) && super::hooks::renames_or_removes(&lean_document(old.clone()), new) {
            self.renamed = true;
        }
        let changed = |key: &str| {
            let (Some(before), Some(after)) =
                (old.get(key).filter(|value| is_truthy(value)), new.get(key).filter(|value| is_truthy(value)))
            else {
                return false;
            };
            to_text(before) != to_text(after)
        };
        if changed("name") || changed("path") {
            self.renamed = true;
        }
    }

    /// The `preProcessItem` of each reader : the code of the files put back into the item.
    pub(super) fn before(&self, model: Model, main: &str, name: &str, item: &mut Document) -> Result<(), Bson> {
        let path = join(&[main, name]);
        let stem = self.stem_in(&path, name);
        let file = |suffix: &str| join(&[&path, &format!("{stem}{suffix}")]);
        // The file of the settings of the item, without its extension : settings are TypeScript (`.config.ts`).
        let config = file(kinds::CONFIG);
        match model {
            Model::Schemas => self.put_settings(item, "propertiesCode", &config),
            Model::CustomApis => {
                self.put_settings(item, "functionBasicInfo", &config);
                // An API without documentation has no file of it. A repository written before has one which says
                // `undefined` (or `null`) : that was never the documentation of an API.
                let docs = self.file(&file(DOCS_JSON));
                let none = matches!(&docs, Bson::String(text) if matches!(text.trim(), "undefined" | "null"));
                item.insert("apiDocs", if none { Bson::Undefined } else { docs });
                let item_name = given(item, "name");
                self.read_versions(&path, item, Some(&item_name))?;
            }
            Model::UtilityClasses | Model::Schedulers => {
                let item_name = given(item, "name");
                self.read_versions(&path, item, Some(&item_name))?;
            }
            Model::AmTestCases => self.put_code(item, "testCaseCode", &file("")),
            Model::AmApiTestingStates => {
                item.insert("code", self.file(&file(kinds::API_TESTING_STATE_CODE)));
                let mut response = match item.get("response") {
                    Some(Bson::Document(response)) => response.clone(),
                    Some(value) if is_truthy(value) => {
                        return Err(error_of(&format!(
                            "Cannot create property 'head' on {} '{}'",
                            am_value::js::value::type_of(value),
                            to_text(value)
                        )));
                    }
                    _ => Document::new(),
                };
                response.insert("head", self.file(&file(kinds::API_TESTING_STATE_RESPONSE)));
                item.insert("response", response);
            }
            Model::AmEvents => {
                let Some(Bson::Array(listeners)) = item.get("eventListeners").cloned() else {
                    return Err(error_of("obj.eventListeners is not iterable"));
                };
                let mut read = Vec::with_capacity(listeners.len());
                for listener in listeners {
                    let mut listener = listener.as_document().cloned().unwrap_or_default();
                    let listener_name = path_text(&given(&listener, "name"))?;
                    let base = self.folder_of(&join(&[&path, kinds::LISTENERS]), &listener_name);
                    let item_name = given(&listener, "name");
                    self.read_versions(&base, &mut listener, Some(&item_name))?;
                    read.push(Bson::Document(listener));
                }
                item.insert("eventListeners", read);
            }
            Model::WebSocketEvents => {
                self.read_versions(&path, item, None)?;
                // The code of the event (who may connect) is the code of its version in use : the writer keeps it in
                // the files of the versions only. Without it the save takes the event for one which has no code :
                // nothing would be compiled, and nobody would be checked any more when it connects.
                if let Some(code) = code_in_use(item) {
                    item.insert("canUserConnectViaWSCode", code);
                }
            }
            Model::InstanceApiSettings => self.put_settings(item, "instanceApiSettingCode", &config),
            Model::InstanceApiHooks
            | Model::InstanceHooks
            | Model::DatabaseHooks
            | Model::CollectionHooks
            | Model::SystemApiHooks => {
                self.read_hooks(item, &path, None)?;
            }
            Model::SystemApiSettings => self.put_settings(item, "sysApiSettingCode", &config),
            Model::ApiUsers => self.password_for_the_way(item)?,
            Model::TokenGenerators => {
                // What the generator is (its Basic Info) is TypeScript. Its functions are in the language of the
                // generator.
                self.put_settings(item, "dbTokenGeneratorCode", &file(""));
                // A part which has no code has an empty file (the place to write it) : it is no code, the generator
                // keeps no empty text for it.
                for (part, key) in [
                    (".tg", "customTokenGeneratorFunCode"),
                    (".tv", "customTokenValidatorFunCode"),
                    (".fg", "fieldsGeneratorFunCode"),
                ] {
                    let (path, found) = self.code_file(&file(part));
                    if found && let Some(code) = self.fs.read_text(&path).filter(|code| !code.is_empty()) {
                        item.insert(key, code);
                    }
                }
            }
            Model::DatabasesMigrations => self.put_code(item, "dbMigrationScriptCode", &file("")),
            Model::ProcessInitializers => self.put_code(item, "processInitializerCode", &file("")),
            // Groups, log profiles, instances : the YAML is the item.
            _ => {}
        }
        Ok(())
    }

    /// `decryptAndEncryptUserPassBeforeSendingToUser` : the password of an API user, kept encrypted for the
    /// database in the repository, encrypted for the way as the panel sends it (the save encrypts it for the
    /// database again).
    fn password_for_the_way(&self, item: &mut Document) -> Result<(), Bson> {
        let Some(stored) = item.get("password").filter(|password| is_truthy(password)).map(to_text) else {
            return Ok(());
        };
        let settings = &self.app.settings.am;
        let decrypted = am_crypto::fixed_iv::decrypt(&stored, &settings.pass_db_encrypt_decrypt);
        if decrypted.is_err() && self.without_secrets {
            item.insert("password", Bson::Null);
            item.insert("enablePasswordPath", true);
            item.insert("apiUserPasswordPath", "common.apiUserPasswords.default");
            return Ok(());
        }
        let plain = decrypted.map_err(|_| {
            error_of(&format!(
                "Unable to decrypt password of user '{}' with username '{}'. Value of 'passDBEncryptDecrypt' from .env/package.json is not same for this installation and used in this git repository. You can remove --default flag from install command use value of 'passDBEncryptDecrypt' which is used in older installation.",
                to_text(&given(item, "name")),
                to_text(&given(item, "username")),
            ))
        })?;
        let sent =
            am_crypto::passphrase::encrypt(am_crypto::passphrase::Cipher::Aes, &plain, &settings.pass_communication)
                .map_err(|error| error_of(&error.to_string()))?;
        item.insert("password", sent);
        Ok(())
    }

    /// `writeVersionsToDB` : the code of the versions of an item put back, from the file next to the YAML (one
    /// version of the new way) or from the folders of the versions.
    fn read_versions(&self, base: &str, item: &mut Document, item_name: Option<&Bson>) -> Result<(), Bson> {
        let mut versions: Vec<Bson> = match item.get("versions") {
            Some(Bson::Array(versions)) => versions.clone(),
            Some(value) if is_truthy(value) => return Err(error_of("obj.versions is not iterable")),
            _ => Vec::new(),
        };
        let item_name = match item_name.filter(|name| is_truthy(name)) {
            Some(name) => to_text(name),
            None => basename(base).to_owned(),
        };
        let is_single = versions.len() == 1
            && versions[0].as_document().and_then(|version| version.get("version")).and_then(Bson::as_str)
                == Some("-1");
        for version in &mut versions {
            let Some(version) = version.as_document_mut() else { continue };
            let number = version.get("version").filter(|value| is_truthy(value)).map(to_text);
            let name = version.get("name").filter(|value| is_truthy(value)).map(to_text);
            if is_single {
                let (direct, found) = self.code_file(&join(&[base, &item_name]));
                if found {
                    version.insert("apiCodeStr", self.file(&direct));
                    self.read_hooks(version, base, None)?;
                } else {
                    if let (Some(number), Some(name)) = (&number, &name) {
                        let (path, _) = self.code_file(&join(&[base, kinds::VERSIONS, number, name]));
                        version.insert("apiCodeStr", self.file(&path));
                    }
                    self.read_hooks(version, base, Some(true))?;
                }
            } else {
                if let (Some(number), Some(name)) = (&number, &name) {
                    let (mut path, found) = self.code_file(&join(&[base, kinds::VERSIONS, number, name]));
                    if name == "Original" && !found {
                        (path, _) = self.code_file(&join(&[base, kinds::VERSIONS, number, &item_name]));
                    }
                    version.insert("apiCodeStr", self.file(&path));
                }
                self.read_hooks(version, base, Some(true))?;
            }
        }
        item.insert("versions", versions);
        Ok(())
    }

    /// `readPreHooksAndPostHooks` : the code of the hooks of an item or of a version put back, from
    /// `pre-hooks/<name>.<extension>` and `post-hooks/<name>.<extension>` (`of_version` : in the folder of the
    /// version), the extension of the language of each hook.
    fn read_hooks(&self, item: &mut Document, base: &str, of_version: Option<bool>) -> Result<(), Bson> {
        for (key, folder) in [("preHooks", kinds::PRE_HOOKS), ("postHooks", kinds::POST_HOOKS)] {
            let mut hooks: Vec<Bson> = match item.get(key) {
                Some(Bson::Array(hooks)) => hooks.clone(),
                Some(value) if is_truthy(value) => return Err(error_of(&format!("item.{key} is not iterable"))),
                _ => Vec::new(),
            };
            for hook in &mut hooks {
                let Some(hook) = hook.as_document_mut() else {
                    return Err(error_of("Cannot read properties of null (reading 'name')"));
                };
                let hook_name = path_text(&given(hook, "name"))?;
                let stem = if of_version.is_some() {
                    let number = path_text(&given(item, "version"))?;
                    join(&[base, kinds::VERSIONS, &number, folder, &hook_name])
                } else {
                    join(&[base, folder, &hook_name])
                };
                let (path, _) = self.code_file(&stem);
                hook.insert("hookCode", self.file(&path));
            }
            item.insert(key, hooks);
        }
        Ok(())
    }

    /// The Dockerfiles of the sandboxes of the families of languages put back into the environments of the settings,
    /// from `sandbox/<family>/Dockerfile` next to the YAML of the user. An environment without such a file uses the
    /// Dockerfile of its runtime; a file for a family the YAML names no environment of makes one.
    pub(super) fn dockerfiles_of_environments(&self, folder: &str, settings: &mut Document) {
        let mut sandbox = match settings.get("sandbox") {
            Some(Bson::Document(sandbox)) => sandbox.clone(),
            Some(value) if is_truthy(value) => return,
            _ => Document::new(),
        };
        let mut environments = match sandbox.get("environments") {
            Some(Bson::Document(environments)) => environments.clone(),
            Some(value) if is_truthy(value) => return,
            _ => Document::new(),
        };
        let mut changed = false;
        for family in Family::ALL {
            let path = join(&[folder, kinds::SANDBOX, family.name(), kinds::DOCKERFILE]);
            let file = self.fs.read_text(&path).filter(|text| !text.trim().is_empty());
            match environments.get_mut(family.name()) {
                Some(Bson::Document(environment)) => {
                    environment.insert("dockerfile", file.unwrap_or_default());
                    changed = true;
                }
                Some(_) => {}
                None => {
                    if let Some(file) = file {
                        environments.insert(family.name(), doc! { "dockerfile": file });
                        changed = true;
                    }
                }
            }
        }
        if changed {
            sandbox.insert("environments", environments);
            settings.insert("sandbox", sandbox);
        }
    }

    /// `writeAdminOrDeveloperUserInfoToDB` : the settings of the user from `Admin user/data.yaml` and its sandbox
    /// files, saved as the settings (`isUserFileOfGit`).
    async fn read_user(&mut self) -> Result<(), Thrown> {
        let folder = join(&[REPO, SRC, kinds::folder_in(&self.fs, SyncType::AdminUser)]);
        let mut paths = [
            join(&[&folder, &format!("{}{}", kinds::DATA, kinds::YAML)]),
            join(&[&folder, "Dockerfile"]),
            join(&[&folder, "Dockerfile.base"]),
            join(&[&folder, "Dockerfile.extended-base"]),
            join(&[&folder, "pnpm-workspace.yaml"]),
        ];
        if !self.fs.exists(&paths[0]) {
            // The old layout : `src/<apiPath>/Admin user/<name>/<name>.yaml`.
            let Some((admin_path, name)) = self.admin_path_of_old_layout() else {
                return Err(crate::sites::hooks::common::read_of_nothing("undefined", "adminPath"));
            };
            let old = join(&[REPO, SRC, &admin_path, SyncType::AdminUser.name(), &name]);
            paths = [
                join(&[&old, &format!("{name}{}", kinds::YAML)]),
                join(&[&old, "Dockerfile"]),
                join(&[&old, "Dockerfile.base"]),
                join(&[&old, "Dockerfile.extended-base"]),
                join(&[&old, "pnpm-workspace.yaml"]),
            ];
        }
        let Some(text) = self.fs.read_text(&paths[0]) else {
            return Err(Thrown::exception("Admin user does not exist in git repository."));
        };
        let from_git = am_value::yaml_parse::parse_or_empty(&text);
        let mut user = self.user.clone();
        let settings = match &from_git {
            Bson::Document(from_git) => from_git.get("settings").cloned().unwrap_or(Bson::Undefined),
            Bson::Null => return Err(crate::sites::hooks::common::read_of_nothing("null", "settings")),
            _ => Bson::Undefined,
        };
        let mut settings = match settings {
            Bson::Document(settings) => settings,
            // `userCloneForUpdate.settings.dockerFile = …` of what is no object.
            other => {
                return Err(crate::sites::hooks::common::js_error(
                    "TypeError",
                    format!("Cannot set properties of {} (setting 'dockerFile')", to_text(&other)),
                ));
            }
        };
        let text_or_empty = |path: &str| self.fs.read_text(path).filter(|text| !text.is_empty()).unwrap_or_default();
        settings.insert("dockerFile", self.file(&paths[1]));
        settings.insert("dockerFileBase", text_or_empty(&paths[2]));
        settings.insert("dockerFileExtendedBase", text_or_empty(&paths[3]));
        settings.insert("pnpmWorkspaceYaml", text_or_empty(&paths[4]));
        settings.remove("allowedOriginsMap");
        self.dockerfiles_of_environments(parent(&paths[0]), &mut settings);
        user.insert("settings", settings);
        for key in [
            "password",
            "mfa",
            "productTour",
            "appearance",
            "mustChangePassword",
            "gitUrlWithCredentials",
            "executedMigrationScripts",
            "gitCommitUserEmail",
            "gitBranch",
            "gitBranchLastPull",
            "userType",
            "user",
        ] {
            user.remove(key);
        }
        let id = user.get("_id").map(to_text);
        let mut call = Call::new(Model::Users, Operation::Change);
        call.id = id;
        call.body = Bson::Document(user);
        call.user_file_of_git = true;
        if let Saves::InPlace(place) = &self.saves {
            // As the settings page saves them. The steps of a save of the account write, so a check stops here : the
            // files are read.
            if place.check {
                self.item_done(SyncType::AdminUser, &[], self.user.get("_id").cloned(), Document::new(), false);
                return Ok(());
            }
            call.person = Some(place.person.clone());
            call.origin = place.origin;
        } else if self.pulling {
            call.origin = Origin::GitPull;
        } else if self.from_local_client {
            // The other local clients get it with the items of the change, from who sent it.
            call.origin = Origin::LocalClient;
        }
        let answer = generic::run(self.app, &mut call).await;
        match answer.get("errors").and_then(Bson::as_array) {
            Some(errors) if !errors.is_empty() => {
                Err(Thrown::Errors(errors.iter().filter_map(|error| error.as_document().cloned()).collect()))
            }
            _ => {
                if let Some(id) = self.user.get("_id").cloned() {
                    self.saved.push((Some(Model::Users), id.clone()));
                    self.item_done(SyncType::AdminUser, &[], Some(id), Document::new(), false);
                }
                Ok(())
            }
        }
    }
}

/// Some hooks of a row put into the row : the others of the row stay, so does what the row says when the hooks do not.
fn hooks_in_row(row: &Document, item: &Document) -> Document {
    let mut merged = lean_document(row.clone());
    super::hooks::merge_into(&mut merged, item);
    for (key, value) in item {
        if !matches!(key.as_str(), "preHooks" | "postHooks") {
            merged.insert(key.clone(), value.clone());
        }
    }
    for key in ["_id", "createdAt", "updatedAt", "__v"] {
        merged.remove(key);
    }
    merged
}

/// The keys the YAML of an item names no more (`gone`), which its model gives a value of its own when an item is made
/// without them (a default) : the item gets that value, as it would when made from these files, and the key stays out
/// of `gone`. The others go out of the row. Nothing changes when the model refuses the item as it is.
fn defaults_of_gone_keys(model: Model, item: &mut Document, gone: &mut Vec<String>) {
    if gone.is_empty() {
        return;
    }
    let Ok(made) = generic::new_document(model, &Bson::Document(item.clone())) else { return };
    gone.retain(|key| match made.get(key) {
        Some(value) => {
            item.insert(key.clone(), value.clone());
            false
        }
        None => true,
    });
}

/// The reader of an account, for the folders the local client sent : its settings and its websites, which are saved
/// where they are by themselves. The items are saved where they are too ([`for_project`]).
#[must_use]
pub fn for_local_client<'a>(app: &'a Arc<App>, fs: MemFs, user: &Document) -> Reader<'a> {
    Reader {
        app,
        fs,
        user: lean_document(user.clone()),
        errors: Document::new(),
        from_local_client: true,
        renamed: false,
        delete_all: false,
        pulling: false,
        without_secrets: false,
        revert_only: None,
        taken: Vec::new(),
        guids: HashSet::new(),
        renewed: Vec::new(),
        saved: Vec::new(),
        saves: Saves::Again,
    }
}

/// The reader of a pull of git : every row of a kind goes before the items of the branch are saved.
#[must_use]
pub fn for_pull<'a>(app: &'a Arc<App>, fs: MemFs, user: &Document, without_secrets: bool) -> Reader<'a> {
    Reader {
        app,
        fs,
        user: lean_document(user.clone()),
        errors: Document::new(),
        from_local_client: false,
        renamed: false,
        delete_all: true,
        pulling: true,
        without_secrets,
        revert_only: None,
        taken: Vec::new(),
        guids: HashSet::new(),
        renewed: Vec::new(),
        saved: Vec::new(),
        saves: Saves::Again,
    }
}

/// The reader of a revert of the Git page : the item a change names is read back from the tree, the others stay as
/// they are.
#[must_use]
pub fn for_revert<'a>(app: &'a Arc<App>, fs: MemFs, user: &Document) -> Reader<'a> {
    Reader {
        app,
        fs,
        user: lean_document(user.clone()),
        errors: Document::new(),
        from_local_client: false,
        renamed: false,
        delete_all: false,
        pulling: false,
        without_secrets: false,
        revert_only: None,
        taken: Vec::new(),
        guids: HashSet::new(),
        renewed: Vec::new(),
        saved: Vec::new(),
        saves: Saves::Again,
    }
}

/// The reader of a save of items where they are ([`super::in_place`]).
#[must_use]
pub fn for_in_place<'a>(app: &'a Arc<App>, fs: MemFs, user: &Document, place: InPlace) -> Reader<'a> {
    Reader { saves: Saves::InPlace(Box::new(place)), ..for_local_client(app, fs, user) }
}

/// The reader of the folder of a project ([`crate::project_files`]) and of the folders a local client sent
/// ([`super::local`]), whose files are the truth : each item is saved where it is, with the checks of a pull (nothing
/// is deleted to be made again) : the row `rows` names for its folder (`/repo/src/<part>/<item>`) is changed, with
/// `keys` the keys its YAML had, else the item is made.
#[must_use]
pub fn for_project<'a>(
    app: &'a Arc<App>,
    fs: MemFs,
    user: &Document,
    rows: HashMap<String, Bson>,
    keys: HashMap<String, Vec<String>>,
) -> Reader<'a> {
    let place = InPlace { origin: Origin::GitPull, files_are_the_truth: true, rows, keys, ..InPlace::default() };
    Reader { saves: Saves::InPlace(Box::new(place)), ..for_local_client(app, fs, user) }
}
