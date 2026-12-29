//! The items of an account written as the files of its repository (`GitUtilsHelper.write…ToGit`,
//! `GitUtilsHelper2.writeDBItemsToGit`, `GitDeleteProps`).
//!
//! Every item is a folder of the folder of its kind : a YAML file of the item without its code, and a file for each
//! piece of code (settings, versions, hooks, listeners). The hooks of instances, databases, tables, APIs of tables and
//! system APIs are a folder each ([`super::hooks`]). Next to every file the writer notes what it was written from (the
//! status map) : the item, the part of it, and when the item was last changed.

use std::collections::HashMap;
use std::sync::Arc;

use bson::{Bson, Document, doc};
use futures_util::TryStreamExt as _;

use am_value::js::value::{is_truthy, to_text};

use super::kinds::{self, DOCS_JSON, REPO, SRC, SyncType, sub};
use super::memfs::{MemFs, basename, join};
use crate::app::App;
use crate::error::Thrown;
use crate::sites::models::Model;

/// The writer of the files of one account into one tree.
pub struct Writer<'a> {
    /// The application.
    pub app: &'a Arc<App>,
    /// The tree the files are written into.
    pub fs: MemFs,
    /// What every file was written from, by its path (`statusMap`).
    pub status: HashMap<String, Document>,
    /// Who the files are written for (`user`), as it was read.
    pub user: Document,
    /// The administrator of the account (`adminUser`).
    pub admin: Document,
    /// The user as the repository had it (`src/Admin user/data.yaml` read before the files were written again),
    /// `None` when it had none (`oldAdminUserOfGitFS`).
    pub old_admin_user: Option<Bson>,
}

/// A writer of the files of an account into an empty tree : the parts are written from the database, nothing is cloned.
///
/// # Errors
///
/// What the database says.
pub(crate) async fn writer_of<'a>(app: &'a Arc<App>, user: &Document) -> Result<Writer<'a>, Thrown> {
    let account = Arc::new(user.clone());
    let admin = crate::sites::hooks::local_client::admin_of(app, &account)
        .await?
        .map_or_else(|| user.clone(), |admin| Document::clone(&admin));
    let mut writer = Writer {
        app,
        fs: MemFs::new(),
        status: HashMap::new(),
        user: lean_document(user.clone()),
        admin: lean_document(admin),
        old_admin_user: None,
    };
    writer.fs.mkdir_all(REPO);
    Ok(writer)
}

/// A row as `lean({ getters: true })` reads it : the ids are texts.
#[must_use]
pub fn lean(value: Bson) -> Bson {
    match value {
        Bson::ObjectId(id) => Bson::String(id.to_hex()),
        Bson::Document(document) => Bson::Document(lean_document(document)),
        Bson::Array(items) => Bson::Array(items.into_iter().map(lean).collect()),
        other => other,
    }
}

/// [`lean`] of a document.
#[must_use]
pub fn lean_document(document: Document) -> Document {
    document.into_iter().map(|(key, value)| (key, lean(value))).collect()
}

/// `commonDataProcessing` : what never goes into the repository.
fn common_data_processing(row: &mut Document) {
    for key in ["__v", "createdAt", "updatedAt", "user", "_id"] {
        row.remove(key);
    }
}

/// `YamlUtils.getYaml` : the YAML of an object without its `logs`, or of an error when it can not be written.
#[must_use]
pub fn yaml_of(value: Bson) -> String {
    let value = match value {
        Bson::Document(mut object) => {
            object.remove("logs");
            Bson::Document(object)
        }
        other => other,
    };
    am_value::yaml::write(&value).unwrap_or_else(|_| {
        let failed =
            doc! { "success": false, "data": Bson::Null, "errors": [{ "message": "Error while generating yaml." }] };
        am_value::yaml::write(&Bson::Document(failed)).unwrap_or_default()
    })
}

/// `getTimeOfDate` : the milliseconds of a date the database returned, which is a date, its text once it went
/// through a cache, or a number.
fn time_of(date: Option<&Bson>) -> Bson {
    match date {
        Some(Bson::DateTime(date)) => Bson::Int64(date.timestamp_millis()),
        Some(Bson::String(text)) => am_value::js::date::parse(text).map_or(Bson::Undefined, Bson::Int64),
        Some(Bson::Int32(number)) => Bson::Int64(i64::from(*number)),
        Some(Bson::Int64(number)) => Bson::Int64(*number),
        Some(Bson::Double(value)) if value.is_finite() => {
            #[expect(clippy::cast_possible_truncation, reason = "milliseconds of a date")]
            let millis = value.trunc() as i64;
            Bson::Int64(millis)
        }
        _ => Bson::Undefined,
    }
}

/// `getDefaultGitStatusObj` : what a file of an item was written from.
#[must_use]
pub fn status_of(row: &Document, kind: SyncType, sub1: Option<&str>, id_sub1: Bson, config: &str) -> Document {
    doc! {
        "itemObjectIdMain": row.get("_id").cloned().unwrap_or(Bson::Undefined),
        "gitSyncTypeMain": kind.name(),
        "gitSyncSub1": sub1.map_or(Bson::Null, Bson::from),
        "itemObjectIdSub1": id_sub1,
        "gitSyncSub2": Bson::Null,
        "itemObjectIdSub2": Bson::Null,
        "gitSyncSub3": Bson::Null,
        "itemObjectIdSub3": Bson::Null,
        "configTSProperty": config,
        "itemUpdatedAtMain": time_of(row.get("updatedAt")),
    }
}

/// `getDefaultGitStatusObjOnlySyncType` : what a file of the repository which is no item was written for.
#[must_use]
pub fn status_of_kind(kind: SyncType) -> Document {
    doc! {
        "itemObjectIdMain": Bson::Null,
        "gitSyncTypeMain": kind.name(),
        "gitSyncSub1": Bson::Null,
        "itemObjectIdSub1": Bson::Null,
        "gitSyncSub2": Bson::Null,
        "itemObjectIdSub2": Bson::Null,
        "gitSyncSub3": Bson::Null,
        "itemObjectIdSub3": Bson::Null,
    }
}

/// The first of `gitSyncSub1`…`gitSyncSub3` which is empty gets the part, and its id (`writeVersionsToGit`,
/// `writePrePostHooksToGit`). `levels` is how many of them may be taken.
fn with_part(status: &Document, part: &str, id: Bson, levels: usize) -> Document {
    let mut status = status.clone();
    for level in 1..=levels {
        let name = format!("gitSyncSub{level}");
        if !status.get(&name).is_some_and(is_truthy) {
            status.insert(name, part);
            status.insert(format!("itemObjectIdSub{level}"), id);
            break;
        }
    }
    status
}

/// A value of a row, `undefined` when it has none.
fn given(row: &Document, key: &str) -> Bson {
    row.get(key).cloned().unwrap_or(Bson::Undefined)
}

/// `row[key] || ''`
fn or_empty(row: &Document, key: &str) -> Bson {
    row.get(key).filter(|value| is_truthy(value)).cloned().unwrap_or_else(|| Bson::String(String::new()))
}

/// `String(value)` of a value which may be no text : what `writeFileSync` writes of it.
fn text_of(value: &Bson) -> String {
    to_text(value)
}

/// What JavaScript throws when it walks what is no list (`for (const x of value)`).
fn not_iterable(what: &str) -> Thrown {
    crate::sites::hooks::common::js_error("TypeError", format!("{what} is not iterable"))
}

/// The items of a list of a row, `for (const item of row[key] || [])`.
fn items_or_none(row: &Document, key: &str, name: &str) -> Result<Vec<Document>, Thrown> {
    match row.get(key) {
        Some(Bson::Array(items)) => {
            Ok(items.iter().map(|item| item.as_document().cloned().unwrap_or_default()).collect())
        }
        Some(value) if is_truthy(value) => Err(not_iterable(name)),
        _ => Ok(Vec::new()),
    }
}

/// `path.join` of a part which must be a text : what Node.js throws for anything else.
fn path_part(value: &Bson) -> Result<String, Thrown> {
    match value {
        Bson::String(text) => Ok(text.clone()),
        other => Err(Thrown::Errors(vec![doc! {
            "code": "ERR_INVALID_ARG_TYPE",
            "message": format!("The \"path\" argument must be of type string. Received {}", received(other)),
        }])),
    }
}

/// How Node.js names a value which is not what an argument should be.
fn received(value: &Bson) -> String {
    match value {
        Bson::Undefined => "undefined".to_owned(),
        Bson::Null => "null".to_owned(),
        Bson::Int32(_) | Bson::Int64(_) | Bson::Double(_) => format!("type number ({})", to_text(value)),
        Bson::Boolean(flag) => format!("type boolean ({flag})"),
        Bson::Array(_) => "an instance of Array".to_owned(),
        _ => "an instance of Object".to_owned(),
    }
}

impl Writer<'_> {
    /// The id of the user, as the rows name it.
    fn user_id(&self) -> Bson {
        self.user.get("_id").cloned().unwrap_or(Bson::Undefined)
    }

    /// `writeAndAddToGit` : a file of the repository, and what it was written from.
    pub fn write_and_add(&mut self, fields: Document, path_from_repo: &str, content: impl Into<Vec<u8>>) {
        let path = join(&[REPO, path_from_repo]);
        let mut common = doc! { "filePath": path.as_str() };
        common.extend(fields);
        match self.status.get_mut(&path) {
            Some(status) => {
                for (key, value) in common {
                    status.insert(key, value);
                }
            }
            None => {
                self.status.insert(path.clone(), common);
            }
        }
        self.fs.write(&path, content);
    }

    /// The rows of a model `findFromDB` reads for the writers : the newest first, as `lean` reads them.
    ///
    /// # Errors
    ///
    /// What the database throws, and a filter which can not be cast.
    pub async fn rows(&self, model: Model, filter: &Document) -> Result<Vec<Document>, Thrown> {
        let filter = crate::sites::generic::cast_filter(model, filter)?;
        let rows: Vec<Document> = self
            .app
            .meta
            .database()
            .collection::<Document>(model.spec().collection)
            .find(filter)
            .sort(doc! { "_id": -1 })
            .await
            .map_err(crate::engine::mongo::exception)?
            .try_collect()
            .await
            .map_err(crate::engine::mongo::exception)?;
        Ok(rows.into_iter().map(lean_document).collect())
    }

    /// `getFolderAndYamlNameOfDBRow` : the folder of a row inside the folder of its kind, and the name of its YAML
    /// file when it is not the name of the folder.
    ///
    /// # Errors
    ///
    /// What naming a web socket event throws, and a row whose name is no text where it must be one.
    pub async fn folder_and_yaml_name(
        &self,
        model: Model,
        row: &mut Document,
    ) -> Result<(String, Option<String>), Thrown> {
        let (name, yaml) = self.name_and_yaml_name(model, row).await?;
        Ok((kinds::folder_name(&name), yaml))
    }

    /// The name [`Writer::folder_and_yaml_name`] makes the folder of a row from : the folder itself in a repository
    /// written before the folders were named as every tool takes them. A row of hooks is written as a folder per hook
    /// ([`super::hooks`]) : its name here is the folder the row had in repositories written before (its `name`, else
    /// its `guid`), where its history and the folders of the local client still are.
    ///
    /// # Errors
    ///
    /// See [`Writer::folder_and_yaml_name`].
    pub async fn name_and_yaml_name(
        &self,
        model: Model,
        row: &mut Document,
    ) -> Result<(String, Option<String>), Thrown> {
        let name_or_guid =
            |row: &Document| row.get("name").filter(|name| is_truthy(name)).or_else(|| row.get("guid")).cloned();
        let (name, yaml): (Option<Bson>, Option<String>) = match model {
            Model::Schemas
            | Model::InstanceApiSettings
            | Model::InstanceApiHooks
            | Model::InstanceHooks
            | Model::DatabaseHooks
            | Model::CollectionHooks => (name_or_guid(row), None),
            Model::SystemApiSettings | Model::SystemApiHooks => (row.get("apiId").cloned(), None),
            Model::AmSecurityReports => (Some(Bson::String(String::new())), Some("report".to_owned())),
            Model::Users => (Some(Bson::String(String::new())), Some(kinds::DATA.to_owned())),
            Model::UtilityClasses => {
                (Some(Bson::String(utility_class_folder_of(row)?)), Some(to_text(&given(row, "name"))))
            }
            Model::AmEvents => match row.get("name") {
                Some(Bson::String(name)) => (Some(Bson::String(name.replace('/', " - "))), None),
                Some(other) if !matches!(other, Bson::Null | Bson::Undefined) => {
                    return Err(crate::sites::hooks::common::js_error(
                        "TypeError",
                        "dbRowTemp.name.replace is not a function",
                    ));
                }
                _ => {
                    return Err(crate::sites::hooks::common::read_of_nothing(
                        if row.get("name").is_some_and(|name| matches!(name, Bson::Null)) {
                            "null"
                        } else {
                            "undefined"
                        },
                        "replace",
                    ));
                }
            },
            Model::WebSocketEvents => {
                let user = self.user_id();
                let mut events = [std::mem::take(row)];
                crate::sites::instances::ws_events::with_names(self.app, &mut events, &user).await?;
                let [event] = events;
                *row = lean_document(event);
                (row.get("idGit").cloned(), None)
            }
            _ => (row.get("name").cloned(), None),
        };
        // `(nameOfFolder || '').replace(/[@\/]/gm, '')`
        let name = name.filter(is_truthy).map(|name| to_text(&name)).unwrap_or_default();
        Ok((name.replace(['@', '/'], ""), yaml))
    }

    /// The writer of a part of items (`write…ToGit`) : the rows of the user, or the ones `filter` names. The states
    /// of the API testing page are the shared saved ones only, the user is the user itself.
    ///
    /// # Errors
    ///
    /// What the database and the writer throw.
    pub async fn write_kind(&mut self, kind: SyncType, filter: Option<Document>) -> Result<(), Thrown> {
        let Some(model) = super::model_of(kind) else { return Ok(()) };
        let filter = match kind {
            SyncType::ApiTestingStates => {
                let mut shared = filter.unwrap_or_default();
                shared.insert("user", self.user_id());
                shared.insert("kind", "SAVED");
                shared.insert("scope", "SHARED");
                Some(shared)
            }
            SyncType::AdminUser => Some(doc! { "_id": self.user_id() }),
            _ => filter,
        };
        self.write_items(kind, model, kind.folder(), filter).await
    }

    /// `writeDBItemsToGit` : every row of a kind (the rows of the user, or the ones `filter` names) as its folder.
    async fn write_items(
        &mut self,
        kind: SyncType,
        model: Model,
        folder: &str,
        filter: Option<Document>,
    ) -> Result<(), Thrown> {
        if super::hooks::is_model(model) {
            return self.write_hooks_of_rows(kind, model, folder, filter).await;
        }
        // Inactive rows too : what refers to them is pulled back with them.
        let filter = filter.unwrap_or_else(|| doc! { "user": self.user_id() });
        let rows = self.rows(model, &filter).await?;
        for mut row in rows {
            let clone = row.clone();
            let (name_of_folder, yaml_name) = self.folder_and_yaml_name(model, &mut row).await?;
            let dir =
                if name_of_folder.is_empty() { join(&[SRC, folder]) } else { join(&[SRC, folder, &name_of_folder]) };
            self.fs.mkdir_all(&join(&[REPO, &dir]));
            crate::boxed(self.process_item(kind, model, &dir, &mut row, &name_of_folder, &clone)).await?;
            common_data_processing(&mut row);
            let sorted = crate::sorting::sorted(&Bson::Document(row), None);
            let file = format!("{}{}", yaml_name.unwrap_or(name_of_folder), kinds::YAML);
            self.write_and_add(
                status_of(&clone, kind, Some(sub::CONFIG_MAIN_YAML), Bson::Null, ""),
                &join(&[&dir, &file]),
                yaml_of(sorted),
            );
        }
        Ok(())
    }

    /// The hooks of the rows of a part of hooks (the rows of the user, or the ones `filter` names), one folder each
    /// ([`super::hooks`]) : `<folder>/<folder>.<extension>`, the code in the language of the hook, and
    /// `<folder>/<folder>.yaml`, the hook without its code with what tells its row and its place in it. The folders are
    /// named among all the hooks of the part of the account, also when one row is written alone (the local client is
    /// sent the files of a row which was saved) : a hook has the same folder whatever is written with it. A row
    /// without hooks has no file.
    async fn write_hooks_of_rows(
        &mut self,
        kind: SyncType,
        model: Model,
        folder: &str,
        filter: Option<Document>,
    ) -> Result<(), Thrown> {
        use super::hooks::{self, List};
        let all = self.rows(model, &doc! { "user": self.user_id() }).await?;
        let wanted: Option<std::collections::HashSet<String>> = match filter {
            Some(filter) => Some(self.rows(model, &filter).await?.iter().map(hooks::id_of).collect()),
            None => None,
        };
        let names = hooks::folders(model, &all);
        for (at, row) in all.iter().enumerate() {
            if wanted.as_ref().is_some_and(|wanted| !wanted.contains(&hooks::id_of(row))) {
                continue;
            }
            for list in List::ALL {
                // What JavaScript throws when it walks a list which is no list.
                items_or_none(row, list.key(), "hooks")?;
                for (position, hook) in hooks::hooks_of(row, list).iter().enumerate() {
                    let Some(name) = names.of_hook(at, list, position) else { continue };
                    let dir = join(&[SRC, folder, name]);
                    self.fs.mkdir_all(&join(&[REPO, &dir]));
                    let hook_id = given(hook, "_id");
                    self.write_and_add(
                        status_of(row, kind, Some(list.sub()), hook_id.clone(), ""),
                        &code_path(&dir, name, kinds::code_extension(hook)),
                        text_of(&given(hook, "hookCode")),
                    );
                    let yaml = hooks::hook_document(model, row, list, position, hook);
                    let mut status = status_of(row, kind, Some(sub::CONFIG_MAIN_YAML), hook_id, "");
                    status.insert("hookList", list.key());
                    self.write_and_add(
                        status,
                        &join(&[&dir, &format!("{name}{}", kinds::YAML)]),
                        yaml_of(crate::sorting::sorted(&Bson::Document(yaml), None)),
                    );
                }
            }
        }
        Ok(())
    }

    /// A file of code of an item, next to its YAML.
    fn write_code(&mut self, clone: &Document, kind: SyncType, part: &str, config: &str, path: &str, content: &Bson) {
        self.write_and_add(status_of(clone, kind, Some(part), Bson::Null, config), path, text_of(content));
    }

    /// The `processItem` of each writer : the files of the code of the row, and the code taken out of the row.
    #[expect(clippy::too_many_lines, reason = "one arm per kind of item, as the writers of the Node.js backend")]
    pub(crate) async fn process_item(
        &mut self,
        kind: SyncType,
        model: Model,
        dir: &str,
        row: &mut Document,
        folder: &str,
        clone: &Document,
    ) -> Result<(), Thrown> {
        let plain = status_of(clone, kind, None, Bson::Null, "");
        match model {
            Model::Schemas => {
                // Settings are TypeScript : `<name>.config.ts`, for a schema as for the settings of an API below.
                let path = code_path(dir, &format!("{folder}{}", kinds::CONFIG), kinds::SETTINGS_EXTENSION);
                self.write_code(clone, kind, sub::CONFIG_TS, "propertiesCode", &path, &given(row, "propertiesCode"));
                remove(row, &["calculated", "properties", "propertiesCode", "propertiesCodeJS", "propertiesCodeMap"]);
            }
            Model::CustomApis => {
                // The settings (the Basic Info) are TypeScript, next to the code of the API, whatever that is written in.
                let settings = code_path(dir, &format!("{folder}{}", kinds::CONFIG), kinds::SETTINGS_EXTENSION);
                self.write_code(
                    clone,
                    kind,
                    sub::CONFIG_TS,
                    "functionBasicInfo",
                    &settings,
                    &given(row, "functionBasicInfo"),
                );
                // An API without documentation has no file of it : written as it is, what is not there would be the
                // text `undefined`, which a pull would then store as the documentation.
                if !matches!(row.get("apiDocs"), None | Some(Bson::Undefined | Bson::Null)) {
                    self.write_code(
                        clone,
                        kind,
                        sub::DOCS_JSON,
                        "apiDocs",
                        &join(&[dir, &format!("{folder}{DOCS_JSON}")]),
                        &given(row, "apiDocs"),
                    );
                }
                let item_name = given(row, "name");
                self.write_versions(kind, &plain, dir, row, "versions", Some(&item_name))?;
                remove(
                    row,
                    &[
                        "functionCode",
                        "functionCodeJS",
                        "functionCodeMap",
                        "functionBasicInfo",
                        "functionBasicInfoJS",
                        "functionBasicInfoMap",
                        "enableCaching",
                        "apiAccessType",
                        "authProviders",
                        "requestMethod",
                        "reqBodySchema",
                        "reqQueryParametersSchema",
                        "publicAccess",
                        "apiDocs",
                    ],
                );
            }
            Model::UtilityClasses => {
                let item_name = given(row, "name");
                self.write_versions(kind, &plain, dir, row, "versions", Some(&item_name))?;
                remove(row, &["utilityClassCode", "utilityClassCodeTD", "utilityClassCodeJS", "utilityClassCodeMap"]);
            }
            Model::AmEvents => {
                let Some(Bson::Array(listeners)) = row.get("eventListeners").cloned() else {
                    return Err(not_iterable("obj.eventListeners"));
                };
                let mut written = Vec::with_capacity(listeners.len());
                for listener in listeners {
                    let mut listener = listener.as_document().cloned().unwrap_or_default();
                    let name = kinds::folder_name(&path_part(&given(&listener, "name"))?);
                    let dir_listener = join(&[dir, kinds::LISTENERS, &name]);
                    self.fs.mkdir_all(&join(&[REPO, &dir_listener]));
                    let status = status_of(clone, kind, Some(sub::EVENT_LISTENER), given(&listener, "_id"), "");
                    let item_name = given(&listener, "name");
                    self.write_versions(kind, &status, &dir_listener, &mut listener, "versions", Some(&item_name))?;
                    written.push(Bson::Document(listener));
                }
                row.insert("eventListeners", written);
                if let Some(Bson::Array(triggers)) = row.get_mut("triggerOnApis") {
                    for trigger in triggers.iter_mut().filter_map(|trigger| trigger.as_document_mut()) {
                        for key in ["instanceApiName", "databaseName", "collectionName"] {
                            if matches!(trigger.get(key), Some(Bson::Null)) {
                                trigger.remove(key);
                            }
                        }
                    }
                }
                if let Some(Bson::Array(listeners)) = row.get_mut("eventListeners") {
                    for listener in listeners.iter_mut().filter_map(|listener| listener.as_document_mut()) {
                        remove(listener, &["apiCodeStr", "apiCodeStrJS", "apiCodeStrMap"]);
                    }
                }
            }
            Model::AmTestCases => {
                let path = code_path(dir, folder, kinds::code_extension(row));
                self.write_code(
                    clone,
                    kind,
                    sub::TEST_CASE_CODE,
                    "testCaseCode",
                    &path,
                    &or_empty(row, "testCaseCode"),
                );
                remove(row, &["testCaseCode", "testCaseCodeJS", "testCaseCodeMap"]);
            }
            Model::WebSocketEvents => {
                self.write_versions(kind, &plain, dir, row, "versions", None)?;
                remove(
                    row,
                    &[
                        "idGit",
                        "id",
                        "text",
                        "nameUI",
                        "categoryUI",
                        "instanceNameUI",
                        "apiNameUI",
                        "treeValueObj",
                        "saveResponseInLog",
                        "canUserConnectViaWSCode",
                        "canUserConnectViaWSCodeJS",
                        "canUserConnectViaWSCodeMap",
                    ],
                );
            }
            Model::Schedulers => {
                let item_name = given(row, "name");
                self.write_versions(kind, &plain, dir, row, "versions", Some(&item_name))?;
                remove(row, &["schedulerCode", "schedulerCodeJS", "schedulerCodeMap", "isDevUserItem", "isRunning"]);
            }
            Model::InstanceApiSettings => {
                let path = code_path(dir, &format!("{folder}{}", kinds::CONFIG), kinds::SETTINGS_EXTENSION);
                self.write_code(
                    clone,
                    kind,
                    sub::CONFIG_TS,
                    "instanceApiSettingCode",
                    &path,
                    &or_empty(row, "instanceApiSettingCode"),
                );
                remove(
                    row,
                    &[
                        "instanceApiSettingCode",
                        "instanceApiSettingCodeJS",
                        "instanceApiSettingCodeMap",
                        "enableCaching",
                        "apiAccessType",
                        "authProviders",
                        // (They are in the code of the settings, and only there.)
                        "rowAccess",
                        "rowOwner",
                        "personsMayWrite",
                        "serverWrites",
                        "databasePurpose",
                    ],
                );
            }
            // The hooks of instances, databases, tables and APIs are a folder each, not a folder of their row :
            // [`Writer::write_hooks_of_rows`].
            Model::SystemApiSettings => {
                let path = code_path(dir, &format!("{folder}{}", kinds::CONFIG), kinds::SETTINGS_EXTENSION);
                self.write_code(
                    clone,
                    kind,
                    sub::CONFIG_TS,
                    "sysApiSettingCode",
                    &path,
                    &or_empty(row, "sysApiSettingCode"),
                );
                remove(row, &["sysApiSettingCode", "sysApiSettingCodeJS", "sysApiSettingCodeMap"]);
            }
            Model::Groups => {
                crate::sites::hooks::groups::set_empty_objects(row);
                remove(row, &["queryParamsMap"]);
            }
            Model::TokenGenerators => {
                // What the generator is (its Basic Info) is TypeScript : `x.ts`. Its functions are in the language of
                // the generator, next to it : `x.tg.ts`, `x.tv.ts`, `x.fg.ts`.
                let extension = kinds::code_extension(row);
                let file = |part: &str| code_path(dir, &format!("{folder}{part}"), extension);
                let basic_info = code_path(dir, folder, kinds::SETTINGS_EXTENSION);
                self.write_code(
                    clone,
                    kind,
                    sub::TOKEN_GENERATOR_BASIC_INFO_TS,
                    "dbTokenGeneratorCode",
                    &basic_info,
                    &or_empty(row, "dbTokenGeneratorCode"),
                );
                if row.get("generatorType").and_then(Bson::as_str) == Some("CUSTOM_TOKEN_GENERATOR") {
                    self.write_code(
                        clone,
                        kind,
                        sub::CUSTOM_TOKEN_GENERATOR_TS,
                        "customTokenGeneratorFunCode",
                        &file(".tg"),
                        &or_empty(row, "customTokenGeneratorFunCode"),
                    );
                    self.write_code(
                        clone,
                        kind,
                        sub::CUSTOM_TOKEN_VALIDATOR_TS,
                        "customTokenValidatorFunCode",
                        &file(".tv"),
                        &or_empty(row, "customTokenValidatorFunCode"),
                    );
                    if row.get("fieldsGeneratorFunCode").is_some_and(is_truthy) {
                        self.write_code(
                            clone,
                            kind,
                            sub::TOKEN_GENERATOR_FIELDS_GENERATOR_TS,
                            "fieldsGeneratorFunCode",
                            &file(".fg"),
                            &given(row, "fieldsGeneratorFunCode"),
                        );
                    }
                } else {
                    self.write_code(
                        clone,
                        kind,
                        sub::TOKEN_GENERATOR_FIELDS_GENERATOR_TS,
                        "fieldsGeneratorFunCode",
                        &file(".fg"),
                        &or_empty(row, "fieldsGeneratorFunCode"),
                    );
                }
                remove(
                    row,
                    &[
                        "dbTokenGeneratorCode",
                        "dbTokenGeneratorJS",
                        "dbTokenGeneratorMap",
                        "fieldsGeneratorFunCode",
                        "fieldsGeneratorFunJS",
                        "fieldsGeneratorFunMap",
                        "customTokenGeneratorFunCode",
                        "customTokenGeneratorFunJS",
                        "customTokenGeneratorFunMap",
                        "customTokenValidatorFunCode",
                        "customTokenValidatorFunJS",
                        "customTokenValidatorFunMap",
                    ],
                );
            }
            Model::DatabasesMigrations => {
                let path = code_path(dir, folder, kinds::code_extension(row));
                self.write_code(
                    clone,
                    kind,
                    sub::DB_MIGRATIONS_TS,
                    "dbMigrationScriptCode",
                    &path,
                    &or_empty(row, "dbMigrationScriptCode"),
                );
                remove(row, &["dbMigrationScriptCode", "dbMigrationScriptCodeJS", "dbMigrationScriptCodeMap"]);
            }
            Model::ProcessInitializers => {
                let path = code_path(dir, folder, kinds::code_extension(row));
                self.write_code(
                    clone,
                    kind,
                    sub::PROCESS_INITIALIZERS_TS,
                    "processInitializerCode",
                    &path,
                    &or_empty(row, "processInitializerCode"),
                );
                remove(row, &["processInitializerCode", "processInitializerCodeJS", "processInitializerCodeMap"]);
            }
            Model::AmApiTestingStates => {
                let code = join(&[dir, &format!("{folder}{}", kinds::API_TESTING_STATE_CODE)]);
                self.write_code(clone, kind, sub::API_TESTING_STATE_CODE, "code", &code, &or_empty(row, "code"));
                let head = row
                    .get("response")
                    .and_then(|response| response.as_document())
                    .and_then(|response| response.get("head"))
                    .filter(|head| is_truthy(head))
                    .cloned()
                    .unwrap_or_else(|| Bson::String(String::new()));
                let response = join(&[dir, &format!("{folder}{}", kinds::API_TESTING_STATE_RESPONSE)]);
                self.write_code(clone, kind, sub::API_TESTING_STATE_RESPONSE, "response.head", &response, &head);
                row.remove("code");
                if let Some(Bson::Document(response)) = row.get_mut("response") {
                    response.remove("head");
                    response.remove("tail");
                }
            }
            Model::AmSecurityReports => {
                use crate::security::{render, report_files};
                let files = report_files::of(clone).map_err(|_| Thrown::exception("Error while generating yaml."))?;
                for (file, content) in files {
                    let part = match file.as_str() {
                        render::README => "SECURITY_REPORT_README",
                        render::ACTIONS_YAML => "SECURITY_REPORT_ACTIONS",
                        _ => "SECURITY_REPORT_MD",
                    };
                    let path = join(&[dir, &file]);
                    self.write_and_add(status_of(clone, kind, Some(part), Bson::Null, ""), &path, content);
                }
                *row = report_files::yaml_row(clone);
            }
            Model::Users => self.process_user(kind, dir, row, clone)?,
            // Instances, API users, log profiles : the row is all there is.
            _ => {}
        }
        Ok(())
    }

    /// `writeAdminOrDeveloperUserInfoToGit` : the user as the repository had it (or as its administrator is), with
    /// the settings of the user, and the files of its sandbox.
    fn process_user(&mut self, kind: SyncType, dir: &str, row: &mut Document, clone: &Document) -> Result<(), Thrown> {
        let old = self.old_admin_user.clone().unwrap_or_else(|| Bson::Document(json_copy(&self.admin)));
        assign(row, &old);
        let mut settings = match self.user.get("settings") {
            Some(Bson::Document(settings)) => settings.clone(),
            Some(value) if is_truthy(value) => {
                let message = format!(
                    "Cannot create property 'sandbox' on {} '{}'",
                    am_value::js::value::type_of(value),
                    to_text(value)
                );
                return Err(crate::sites::hooks::common::js_error("TypeError", message));
            }
            _ => Document::new(),
        };
        let mut sandbox = settings.get_document("sandbox").cloned().unwrap_or_default();
        let mut dependencies = sandbox.get_document("dependencies").cloned().unwrap_or_default();
        if !dependencies.get("nodeJS").is_some_and(is_truthy) {
            dependencies.insert("nodeJS", Bson::Array(Vec::new()));
        }
        // The Dockerfile the account wrote for the sandboxes of a family of languages is a file of its own
        // (`sandbox/<family>/Dockerfile`); the rest of the environment (runtime, version, packages) stays in
        // the YAML. The Dockerfile in three parts of api_maker_be (`settings.dockerFile`, `dockerFileBase`,
        // `dockerFileExtendedBase`, `pnpmWorkspaceYaml`) makes no sandbox here : it is not written.
        let mut dockerfiles: Vec<(String, String)> = Vec::new();
        if let Ok(environments) = sandbox.get_document_mut("environments") {
            for (family, environment) in environments.iter_mut() {
                let Some(environment) = environment.as_document_mut() else { continue };
                if let Some(Bson::String(dockerfile)) = environment.remove("dockerfile")
                    && !dockerfile.trim().is_empty()
                {
                    dockerfiles.push((family.clone(), dockerfile));
                }
            }
        }
        sandbox.insert("dependencies", dependencies);
        settings.insert("sandbox", sandbox);
        for (family, dockerfile) in dockerfiles {
            let config = format!("settings.sandbox.environments.{family}.dockerfile");
            let path = join(&[dir, kinds::SANDBOX, &family, kinds::DOCKERFILE]);
            self.write_code(clone, kind, sub::SANDBOX_DOCKERFILE, &config, &path, &Bson::String(dockerfile));
        }
        // `removeUserProps`
        remove(
            &mut settings,
            &[
                "dockerFile",
                "dockerFileBase",
                "dockerFileExtendedBase",
                "pnpmWorkspaceYaml",
                "hashOfDockerfile",
                "hashOfDockerfileBase",
                "hashOfDockerfileExtendedBase",
                "hashOfPnpmWorkspaceYaml",
                "hashOfRunCommand",
                "allowedOriginsMap",
            ],
        );
        if let Some(Bson::Array(packages)) = settings
            .get_document_mut("sandbox")
            .ok()
            .and_then(|sandbox| sandbox.get_document_mut("dependencies").ok())
            .and_then(|dependencies| dependencies.get_mut("nodeJS"))
        {
            for package in packages.iter_mut().filter_map(|package| package.as_document_mut()) {
                package.remove("_id");
            }
        }
        row.insert("settings", settings);
        remove(
            row,
            &[
                "gitUrlWithCredentials",
                "gitUrlWithCredentialsDecrypted",
                "gitCommitUserEmail",
                "gitBranch",
                "gitBranchLastPull",
                "executedMigrationScripts",
                "userType",
                "password",
                // The second factor of the person (its TOTP secret, its recovery codes) stays on this server.
                "mfa",
                // What the person did of the product tour is no change of the account.
                "productTour",
                // Nor the light or dark mode, the colours and the font the person sees the panel in.
                "appearance",
                // Whether the person still has its first password : of this server, as the password is.
                "mustChangePassword",
                "apiPath",
                "email",
                "name",
                "_idOriginal",
            ],
        );
        Ok(())
    }

    /// `writeVersionsToGit` : the code of the versions of an item (and their hooks); one version of the new way
    /// (`-1`) is written next to the YAML. The versions keep what is not their code. The files are named for the
    /// language of the item (`.ts`, `.py`…).
    fn write_versions(
        &mut self,
        kind: SyncType,
        status: &Document,
        base: &str,
        row: &mut Document,
        key: &str,
        item_name: Option<&Bson>,
    ) -> Result<(), Thrown> {
        let item_name = match item_name.filter(|name| is_truthy(name)) {
            Some(name) => to_text(name),
            None => basename(base).to_owned(),
        };
        let extension = kinds::code_extension(row);
        let versions = match row.get(key) {
            Some(Bson::Array(versions)) => versions.clone(),
            Some(value) if is_truthy(value) => return Err(not_iterable("versions")),
            _ => Vec::new(),
        };
        let is_single = versions.len() == 1
            && versions[0].as_document().and_then(|version| version.get("version")).and_then(Bson::as_str)
                == Some("-1");
        let mut written = Vec::with_capacity(versions.len());
        for version in versions {
            let mut version = version.as_document().cloned().unwrap_or_default();
            let status_version = with_part(status, sub::VERSIONS, given(&version, "_id"), 2);
            let dir = if is_single {
                base.to_owned()
            } else {
                let number = match version.get("version") {
                    None | Some(Bson::Undefined) => {
                        return Err(crate::sites::hooks::common::read_of_nothing("undefined", "toString"));
                    }
                    Some(Bson::Null) => return Err(crate::sites::hooks::common::read_of_nothing("null", "toString")),
                    Some(number) => to_text(number),
                };
                let dir = join(&[base, kinds::VERSIONS, &number]);
                self.fs.mkdir_all(&join(&[REPO, &dir]));
                dir
            };
            let stem = if is_single || version.get("version").and_then(Bson::as_str) == Some("-1") {
                kinds::folder_name(&item_name)
            } else {
                kinds::folder_name(&version.get("name").map_or_else(|| "undefined".to_owned(), to_text))
            };
            self.write_and_add(
                status_version.clone(),
                &code_path(&dir, &stem, extension),
                text_of(&given(&version, "apiCodeStr")),
            );
            self.write_hooks(kind, &status_version, &dir, kinds::PRE_HOOKS, &mut version, "preHooks", sub::PRE_HOOKS)?;
            self.write_hooks(
                kind,
                &status_version,
                &dir,
                kinds::POST_HOOKS,
                &mut version,
                "postHooks",
                sub::POST_HOOKS,
            )?;
            // `removeVersionProps`
            remove(&mut version, &["_id", "apiCodeStr", "apiCodeStrJS", "apiCodeStrMap"]);
            remove_from_hooks(&mut version);
            written.push(Bson::Document(version));
        }
        if row.get(key).is_some_and(|versions| matches!(versions, Bson::Array(_))) {
            row.insert(key, written);
        }
        Ok(())
    }

    /// `writePrePostHooksToGit` : the code of every hook of a list in its folder, in a file named for the language of
    /// the hook; the hooks keep what is not their code.
    #[expect(clippy::too_many_arguments, reason = "the arguments of writePrePostHooksToGit")]
    fn write_hooks(
        &mut self,
        kind: SyncType,
        status: &Document,
        base: &str,
        folder: &str,
        row: &mut Document,
        key: &str,
        part: &str,
    ) -> Result<(), Thrown> {
        let _ = kind;
        let hooks = items_or_none(row, key, "hooks")?;
        if hooks.is_empty() {
            return Ok(());
        }
        let dir = join(&[base, folder]);
        let mut written = Vec::with_capacity(hooks.len());
        for mut hook in hooks {
            self.fs.mkdir_all(&join(&[REPO, &dir]));
            let status_hook = with_part(status, part, given(&hook, "_id"), 3);
            // The hooks of a list share its folder.
            let stem = kinds::folder_name(&hook.get("name").map_or_else(|| "undefined".to_owned(), to_text));
            self.write_and_add(
                status_hook,
                &code_path(&dir, &stem, kinds::code_extension(&hook)),
                text_of(&given(&hook, "hookCode")),
            );
            remove(&mut hook, &["hookCode", "hookCodeJS", "hookCodeMap"]);
            written.push(Bson::Document(hook));
        }
        row.insert(key, written);
        Ok(())
    }
}

/// The path of a file of code in the folder `dir` : `<stem><extension>`.
#[must_use]
pub fn code_path(dir: &str, stem: &str, extension: &str) -> String {
    join(&[dir, &format!("{stem}{extension}")])
}

/// `removePropertyFromHooks` : the compiled code of the hooks of an item.
fn remove_from_hooks(row: &mut Document) {
    for key in ["preHooks", "postHooks"] {
        if let Some(Bson::Array(hooks)) = row.get_mut(key) {
            for hook in hooks.iter_mut().filter_map(|hook| hook.as_document_mut()) {
                hook.remove("hookCodeJS");
                hook.remove("hookCodeMap");
            }
        }
    }
}

fn remove(row: &mut Document, keys: &[&str]) {
    for key in keys {
        row.remove(*key);
    }
}

/// `getUtilityClassFolderName` : `<folder path, / as ' - '> -- <name>`.
pub(crate) fn utility_class_folder_of(row: &Document) -> Result<String, Thrown> {
    let folder = match row.get("folderPath") {
        Some(Bson::String(folder)) => folder.replace('/', " - "),
        Some(Bson::Null) => return Err(crate::sites::hooks::common::read_of_nothing("null", "replace")),
        None | Some(Bson::Undefined) => {
            return Err(crate::sites::hooks::common::read_of_nothing("undefined", "replace"));
        }
        Some(_) => {
            return Err(crate::sites::hooks::common::js_error(
                "TypeError",
                "dbRowTemp.folderPath.replace is not a function",
            ));
        }
    };
    Ok(format!("{folder} -- {}", row.get("name").map_or_else(|| "undefined".to_owned(), to_text)))
}

/// `JSON.parse(JSON.stringify(value))` : dates as their text, ids as their hex, nothing `undefined`.
#[must_use]
pub fn json_copy(value: &Document) -> Document {
    match am_value::json::parse(&am_value::json::document_to_string(value)) {
        Ok(Bson::Document(copy)) => copy,
        _ => Document::new(),
    }
}

/// `Object.assign(target, source)` of what YAML or JSON made of a file : the keys of an object, the positions of a
/// list or of a text.
fn assign(target: &mut Document, source: &Bson) {
    match source {
        Bson::Document(source) => {
            for (key, value) in source {
                target.insert(key.clone(), value.clone());
            }
        }
        Bson::Array(items) => {
            for (index, item) in items.iter().enumerate() {
                target.insert(index.to_string(), item.clone());
            }
        }
        Bson::String(text) => {
            for (index, unit) in text.encode_utf16().enumerate() {
                target.insert(index.to_string(), String::from_utf16_lossy(&[unit]));
            }
        }
        _ => {}
    }
}
