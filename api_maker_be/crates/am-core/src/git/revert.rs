//! Changes of the Git page taken back (`GitRevertUtils`, `SortGitStatusObjectsForRevert`,
//! `DBObjectCompareUtils`).
//!
//! A change is a status of the Git page : the file, what it was written from and what the branch has. The code of an
//! item (a version, a hook, a file of its own) is put back into its row and saved as the panel saves it; the YAML of
//! an item is read back from the tree of the branch by the readers of a pull, only for the item it names. A tree
//! can be handed in : the history puts an older version of a folder into it first.

use std::sync::Arc;

use bson::{Bson, Document, doc};

use am_value::js::value::{is_truthy, strict_equals, to_text, type_of};

use super::kinds::{SyncType, sub};
use super::memfs::MemFs;
use super::read::{self, Reader};
use super::status::{ADDED, DELETED, MODIFIED};
use super::write::{lean, lean_document};
use crate::app::App;
use crate::error::Thrown;
use crate::sites::generic::{self, Call, Operation};
use crate::sites::hooks::common::{js_error, read_of_nothing};
use crate::sites::models::Model;

/// `SortGitStatusObjectsForRevert.main` : the changes the page sent, in the order a revert takes them (the items
/// others refer to first).
///
/// # Errors
///
/// The `TypeError` of what is no list of changes.
pub fn sorted(body: &Bson) -> Result<Vec<Document>, Thrown> {
    let items: Vec<Bson> = match body {
        Bson::Array(items) => items.clone(),
        Bson::String(text) => match text.chars().next() {
            None => Vec::new(),
            Some(first) => {
                return Err(js_error(
                    "TypeError",
                    format!("Cannot create property 'revertPriority' on string '{first}'"),
                ));
            }
        },
        _ => return Err(js_error("TypeError", "gitStatusObjects is not iterable")),
    };
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let mut status = match item {
            Bson::Document(status) => status,
            // A list takes the property as an object does, and has none of a change.
            Bson::Array(_) => Document::new(),
            Bson::Null => return Err(read_of_nothing("null", "gitSyncTypeMain")),
            Bson::Undefined => return Err(read_of_nothing("undefined", "gitSyncTypeMain")),
            other => {
                return Err(js_error(
                    "TypeError",
                    format!("Cannot create property 'revertPriority' on {} '{}'", type_of(&other), to_text(&other)),
                ));
            }
        };
        let kind = status.get("gitSyncTypeMain").map_or_else(|| "undefined".to_owned(), to_text);
        status.insert("revertPriority", super::status::revert_priority(&kind));
        out.push(status);
    }
    // Within a part, what goes before what comes back : both sides of a rename are one item with two names, whose
    // guid the row of the new name still holds.
    out.sort_by_key(|status| {
        let comes_back = status.get("gitStatus").and_then(Bson::as_str) == Some(DELETED);
        (status.get_i32("revertPriority").unwrap_or(100), comes_back)
    });
    Ok(out)
}

/// `revertGitChanges` : the changes of the body taken back, from the tip of the branch of the user of the path.
///
/// # Errors
///
/// What the sort, the clone and the revert throw.
pub async fn revert_changes(app: &Arc<App>, user: Option<Document>, body: &Bson) -> Result<Bson, Thrown> {
    let statuses = sorted(body)?;
    let Some(user) = user else { return Err(read_of_nothing("null", "userType")) };
    let admin = crate::sites::hooks::local_client::admin_of(app, &Arc::new(user.clone())).await?;
    let admin = admin.map(|admin| Document::clone(&admin)).unwrap_or_default();
    revert(app, &user, &admin, statuses, None).await?;
    Ok(Bson::Undefined)
}

/// The model a change of a part is taken back into (`revertController`), `None` for the parts it leaves.
fn model_of(kind: SyncType) -> Option<Model> {
    match kind {
        SyncType::AuthProviders | SyncType::SecurityReport => None,
        _ => super::model_of(kind),
    }
}

/// `revertController` : every change taken back, in the tree `fs` (the tip of the branch when none is given). What
/// went wrong with the items read back is thrown at the end, all of it.
///
/// # Errors
///
/// A change which can not be taken back, what a step throws, the errors of the items.
pub async fn revert(
    app: &Arc<App>,
    user: &Document,
    admin: &Document,
    statuses: Vec<Document>,
    fs: Option<MemFs>,
) -> Result<(), Thrown> {
    let fs = match fs {
        Some(fs) => fs,
        None => {
            let url = super::clone::url_of(user, &app.settings.am.pass_db_encrypt_decrypt);
            let branch = user.get("gitBranch").and_then(Bson::as_str).filter(|branch| !branch.is_empty());
            super::clone::clone(url.as_deref(), branch, false, 1).await?.fs
        }
    };
    let mut reader = read::for_revert(app, fs, user);
    let kind_of = |status: &Document| status.get("gitSyncTypeMain").and_then(Bson::as_str).and_then(SyncType::of_name);
    let mut done = Ok(());
    for status in &statuses {
        if !status.get("isRevertSupported").is_some_and(is_truthy) {
            let file = status.get("filePathOriginal").map_or_else(|| "undefined".to_owned(), to_text);
            done = Err(Thrown::Errors(vec![
                doc! { "code": 400, "message": format!("Revert operation is not supported for file '{file}'.") },
            ]));
            break;
        }
        let Some(kind) = kind_of(status) else { continue };
        if kind == SyncType::SsrWebsites {
            if let Err(thrown) = crate::ssr::git::revert(&mut reader, status).await {
                done = Err(thrown);
                break;
            }
            continue;
        }
        let Some(model) = model_of(kind) else { continue };
        if let Err(thrown) = revert_one(&mut reader, status, kind, model).await {
            done = Err(thrown);
            break;
        }
    }
    // What was kept of the answers which are made with these items goes, whatever became of the others.
    crate::sites::definitions::parts_saved(app, user, statuses.iter().filter_map(kind_of)).await;
    if reader.renamed {
        // `dataModifiedByLocalClientPostHook` : an item whose name changed, the local client gets everything again.
        let user = Arc::new(user.clone());
        super::files::send_everything_to_listeners(
            app,
            &user,
            &Arc::new(admin.clone()),
            super::files::origin("git-revert"),
        )
        .await;
    }
    done?;
    let mut errors: Vec<Document> = Vec::new();
    for (_, items) in &reader.errors {
        for item in items.as_array().into_iter().flatten() {
            let listed = item.as_document().and_then(|item| item.get_array("errors").ok()).cloned().unwrap_or_default();
            errors.extend(listed.into_iter().map(|error| match error {
                Bson::Document(error) => error,
                other => doc! { "message": to_text(&other) },
            }));
        }
    }
    if errors.is_empty() { Ok(()) } else { Err(Thrown::Errors(errors)) }
}

/// `YamlUtils.getJSON` of a value which may be no text.
fn yaml_value(value: Option<&Bson>) -> Bson {
    match value {
        Some(Bson::String(text)) => am_value::yaml_parse::parse_or_empty(text),
        _ => Bson::Document(Document::new()),
    }
}

/// `object.key` in JavaScript : the `TypeError` of nothing, `undefined` for what has no such property.
fn property(object: &Bson, key: &str) -> Result<Bson, Thrown> {
    match object {
        Bson::Null => Err(read_of_nothing("null", key)),
        Bson::Undefined => Err(read_of_nothing("undefined", key)),
        Bson::Document(object) => Ok(object.get(key).cloned().unwrap_or(Bson::Undefined)),
        _ => Ok(Bson::Undefined),
    }
}

/// A truthy text of a change.
fn part<'a>(status: &'a Document, key: &str) -> Option<&'a Bson> {
    status.get(key).filter(|value| is_truthy(value))
}

/// Whether a change is one of the YAML of a hook, which is an item of its own in the repository
/// ([`super::hooks`]) : a YAML the writer wrote for a hook (`hookList`), or a YAML of a hook the branch has and the
/// account no longer makes. The YAML of a row of hooks of a repository written before is not.
fn is_hook_yaml_change(model: Model, status: &Document) -> bool {
    if !super::hooks::is_model(model) || status.get("monacoLanguage").and_then(Bson::as_str) != Some("yaml") {
        return false;
    }
    if status.get("hookList").is_some_and(is_truthy) {
        return true;
    }
    matches!(yaml_value(status.get("oldContent")), Bson::Document(old) if super::hooks::is_hook_yaml(&old))
}

/// A change of the YAML of a hook taken back : the hook becomes what the branch has (its code too) in the row of its
/// place, wherever the account has it now; a hook the branch does not have goes, and its row with it when it was its
/// last hook. The branch can have the hook in a folder of its own, or in the folder of its row (a repository written
/// before) : a hook which only moved stays what it is.
async fn restore_hook(reader: &mut Reader<'_>, status: &Document, kind: SyncType, model: Model) -> Result<(), Thrown> {
    let old = match yaml_value(status.get("oldContent")) {
        Bson::Document(old) => old,
        _ => Document::new(),
    };
    let hook_id = status
        .get("itemObjectIdSub1")
        .filter(|id| is_truthy(id))
        .map(|id| to_text(&lean(id.clone())))
        .or_else(|| old.get("_id").filter(|id| is_truthy(id)).map(to_text))
        .unwrap_or_default();
    // What else names the hook, for a hook without an id : its place, its list and its name.
    let named = super::hooks::ReadHook::of_yaml(model, "", old);
    restore_hook_by(reader, kind, model, &hook_id, named.as_ref()).await
}

/// A hook made what the tree of the reader has ([`restore_hook`]), by its id : the version of a hook the history
/// takes it back to.
///
/// # Errors
///
/// What a save of the rows throws.
pub(super) async fn restore_hook_of(
    reader: &mut Reader<'_>,
    kind: SyncType,
    model: Model,
    hook_id: &str,
) -> Result<(), Thrown> {
    restore_hook_by(reader, kind, model, hook_id, None).await
}

/// The hooks of the place of a row made what the tree of the reader has of that place : the row keeps its id, its
/// lists are the ones of the tree (none when the tree has no hook there : the row goes).
///
/// # Errors
///
/// What a save of the row throws.
pub(super) async fn restore_place(
    reader: &mut Reader<'_>,
    kind: SyncType,
    model: Model,
    row: &Document,
) -> Result<(), Thrown> {
    use super::hooks::{self, List};
    let main = super::memfs::join(&[super::kinds::REPO, super::kinds::SRC, super::kinds::folder_in(&reader.fs, kind)]);
    let place = hooks::place_of(model, row);
    let of_tree = reader
        .hook_rows_in(model, kind.name(), &main)
        .into_iter()
        .find(|(of_tree, _, _)| hooks::place_of(model, of_tree) == place)
        .map(|(of_tree, _, _)| of_tree);
    let mut row = lean_document(row.clone());
    for list in List::ALL {
        let hooks: Vec<Bson> = of_tree
            .as_ref()
            .map(|of_tree| hooks::hooks_of(of_tree, list))
            .unwrap_or_default()
            .into_iter()
            .map(Bson::Document)
            .collect();
        row.insert(list.key(), hooks);
    }
    hooks::without_orders(&mut row);
    if let Some(active) = of_tree.as_ref().and_then(|of_tree| of_tree.get("active")) {
        row.insert("active", active.clone());
    }
    save_or_remove(reader.app, model, row).await
}

/// [`restore_hook`] of the hook of an id, or, without one, of the place, the list and the name `named` gives.
async fn restore_hook_by(
    reader: &mut Reader<'_>,
    kind: SyncType,
    model: Model,
    hook_id: &str,
    named: Option<&super::hooks::ReadHook>,
) -> Result<(), Thrown> {
    use super::hooks::{self, List};
    let app = reader.app;
    let same_hook = |row: &Document, list: List, hook: &Document| {
        if !hook_id.is_empty() {
            return hooks::id_of(hook) == hook_id;
        }
        named.is_some_and(|named| {
            named.list == list
                && hooks::place_of(model, &named.row) == hooks::place_of(model, row)
                && named.hook.get("name") == hook.get("name")
        })
    };

    // The hook as the branch has it.
    let main = super::memfs::join(&[super::kinds::REPO, super::kinds::SRC, super::kinds::folder_in(&reader.fs, kind)]);
    let of_branch = reader.hook_rows_in(model, kind.name(), &main).into_iter().find_map(|(row, _, _)| {
        List::ALL.into_iter().find_map(|list| {
            hooks::hooks_of(&row, list)
                .into_iter()
                .enumerate()
                .find(|(_, hook)| same_hook(&row, list, hook))
                .map(|(position, hook)| (row.clone(), list, position, hook))
        })
    });

    // The rows of the account, and the one which has the hook now.
    let user_id = reader.user.get("_id").cloned().unwrap_or(Bson::Null);
    let rows: Vec<Document> = generic::find(app, model, &doc! { "user": user_id.clone() }, None, None, None, None)
        .await?
        .into_iter()
        .map(lean_document)
        .collect();
    let holder = rows.iter().find(|row| {
        List::ALL.into_iter().any(|list| hooks::hooks_of(row, list).iter().any(|hook| same_hook(row, list, hook)))
    });
    let without_hook = |row: &Document| -> Document {
        let mut row = row.clone();
        for list in List::ALL {
            let kept: Vec<Bson> = hooks::hooks_of(&row, list)
                .into_iter()
                .filter(|hook| !same_hook(&row, list, hook))
                .map(Bson::Document)
                .collect();
            row.insert(list.key(), kept);
        }
        row
    };

    let Some((branch_row, list, position, mut hook)) = of_branch else {
        // The branch does not have the hook : it goes.
        if let Some(holder) = holder {
            save_or_remove(app, model, without_hook(holder)).await?;
        }
        return Ok(());
    };
    let place = hooks::place_of(model, &branch_row);
    let target = rows.iter().find(|row| hooks::place_of(model, row) == place);
    // A hook which is in the row of another place now leaves it.
    if let Some(holder) = holder
        && target.is_none_or(|target| hooks::id_of(target) != hooks::id_of(holder))
    {
        save_or_remove(app, model, without_hook(holder)).await?;
    }
    let mut row = match target {
        Some(target) => without_hook(target),
        None => {
            let mut made = branch_row.clone();
            for list in List::ALL {
                made.insert(list.key(), Vec::<Bson>::new());
            }
            made.insert("user", user_id);
            made
        }
    };
    hooks::without_order(&mut hook);
    let mut of_list: Vec<Bson> = hooks::hooks_of(&row, list).into_iter().map(Bson::Document).collect();
    of_list.insert(position.min(of_list.len()), Bson::Document(hook));
    row.insert(list.key(), of_list);
    if target.is_some() {
        update_by_id(app, model, Bson::Document(row)).await
    } else {
        let mut call = Call::new(model, Operation::Create);
        call.body = Bson::Document(row);
        fail_on_errors(&generic::run(app, &mut call).await)
    }
}

/// A row of hooks saved as the panel saves it, or removed when it has no hook left.
async fn save_or_remove(app: &Arc<App>, model: Model, row: Document) -> Result<(), Thrown> {
    if !super::hooks::is_empty(&row) {
        return update_by_id(app, model, Bson::Document(row)).await;
    }
    let mut call = Call::new(model, Operation::Remove);
    call.id = Some(super::hooks::id_of(&row));
    fail_on_errors(&generic::run(app, &mut call).await)
}

/// `revertGeneric` : one change.
async fn revert_one(reader: &mut Reader<'_>, status: &Document, kind: SyncType, model: Model) -> Result<(), Thrown> {
    if is_hook_yaml_change(model, status) {
        return restore_hook(reader, status, kind, model).await;
    }
    let app = reader.app;
    let id = status.get("itemObjectIdMain").cloned().unwrap_or(Bson::Undefined);
    // The row as it is (a change of an item which is there), or the item as it was (a deleted one). The row is one
    // of the account the changes are taken back for : the page names it by its id, and the id of a row of another
    // account finds none (the Node.js backend reads, changes and removes any row).
    let row = if is_truthy(&id) {
        match own_row(&reader.user, model, id) {
            Some(filter) => generic::find_one(app, model, &filter, None)
                .await?
                .map_or(Bson::Null, |row| Bson::Document(lean_document(row))),
            None => Bson::Null,
        }
    } else {
        yaml_value(status.get("oldContent"))
    };
    let state = status.get("gitStatus").and_then(Bson::as_str).unwrap_or_default();
    let sub_text = |key: &str| status.get(key).and_then(Bson::as_str).unwrap_or_default().to_owned();
    if state == ADDED {
        if status.get("gitSyncSub1").and_then(Bson::as_str) == Some(sub::CONFIG_MAIN_YAML) {
            let id = property(&row, "_id")?;
            let mut call = Call::new(model, Operation::Remove);
            call.id = (!matches!(id, Bson::Undefined)).then(|| to_text(&lean(id)));
            let answer = generic::run(app, &mut call).await;
            fail_on_errors(&answer)?;
        }
    } else if state == DELETED {
        if status.get("monacoLanguage").and_then(Bson::as_str) == Some("yaml") {
            main_yaml(reader, status, kind, model).await?;
        }
    } else if state == MODIFIED {
        let old = status.get("oldContent").cloned().unwrap_or(Bson::Undefined);
        let id_of = |key: &str| status.get(key).cloned().unwrap_or(Bson::Undefined);
        if part(status, "gitSyncSub3").is_some() {
            match sub_text("gitSyncSub3").as_str() {
                sub::PRE_HOOKS => {
                    hook_of_version(
                        app,
                        model,
                        row,
                        &id_of("itemObjectIdSub2"),
                        &id_of("itemObjectIdSub3"),
                        "preHooks",
                        old,
                    )
                    .await?;
                }
                sub::POST_HOOKS => {
                    hook_of_version(
                        app,
                        model,
                        row,
                        &id_of("itemObjectIdSub2"),
                        &id_of("itemObjectIdSub3"),
                        "postHooks",
                        old,
                    )
                    .await?;
                }
                _ => {}
            }
        } else if part(status, "gitSyncSub2").is_some() {
            match sub_text("gitSyncSub2").as_str() {
                sub::PRE_HOOKS => {
                    hook_of_version(
                        app,
                        model,
                        row,
                        &id_of("itemObjectIdSub1"),
                        &id_of("itemObjectIdSub2"),
                        "preHooks",
                        old,
                    )
                    .await?;
                }
                sub::POST_HOOKS => {
                    hook_of_version(
                        app,
                        model,
                        row,
                        &id_of("itemObjectIdSub1"),
                        &id_of("itemObjectIdSub2"),
                        "postHooks",
                        old,
                    )
                    .await?;
                }
                sub::VERSIONS => version_code(app, model, row, &id_of("itemObjectIdSub2"), old).await?,
                _ => {}
            }
        } else if part(status, "gitSyncSub1").is_some() {
            match sub_text("gitSyncSub1").as_str() {
                sub::VERSIONS => version_code(app, model, row, &id_of("itemObjectIdSub1"), old).await?,
                sub::CONFIG_MAIN_YAML => main_yaml(reader, status, kind, model).await?,
                sub::CONFIG_TS
                | sub::DOCS_JSON
                | sub::DOCKER_FILE
                | sub::DOCKER_FILE_BASE
                | sub::DOCKER_FILE_EXTENDED_BASE
                | sub::PNPM_WORKSPACE_YAML
                | sub::SANDBOX_DOCKERFILE
                | sub::DB_MIGRATIONS_TS
                | sub::PROCESS_INITIALIZERS_TS
                | sub::TEST_CASE_CODE => {
                    // `revertMainConfigTS` : `_.set(dbObj, gso.configTSProperty, gso.oldContent)`
                    let mut row = row;
                    lodash_set(&mut row, status.get("configTSProperty").unwrap_or(&Bson::Undefined), old);
                    update_by_id(app, model, row).await?;
                }
                sub::PRE_HOOKS => hook_code(app, model, row, &id_of("itemObjectIdSub1"), "preHooks", old).await?,
                sub::POST_HOOKS => hook_code(app, model, row, &id_of("itemObjectIdSub1"), "postHooks", old).await?,
                _ => {}
            }
        }
    }
    Ok(())
}

/// The filter of the row with an id among the rows of the account a revert works for : the rows whose `user` it is,
/// and among the users the user itself. `None` for the id of another user.
fn own_row(user: &Document, model: Model, id: Bson) -> Option<Document> {
    let own = user.get("_id").cloned().unwrap_or(Bson::Null);
    if model == Model::Users {
        return (to_text(&lean(id.clone())) == to_text(&lean(own))).then(|| doc! { "_id": id });
    }
    Some(doc! { "_id": id, "user": own })
}

/// What a save or a delete of the panel answered with errors, thrown.
fn fail_on_errors(answer: &Document) -> Result<(), Thrown> {
    match answer.get("errors") {
        Some(Bson::Array(errors)) if !errors.is_empty() => {
            Err(Thrown::Errors(errors.iter().filter_map(|error| error.as_document().cloned()).collect()))
        }
        _ => Ok(()),
    }
}

/// `updateItemById` : the row saved as the panel saves it (`PUT`).
async fn update_by_id(app: &Arc<App>, model: Model, row: Bson) -> Result<(), Thrown> {
    let id = property(&row, "_id")?;
    let mut call = Call::new(model, Operation::Change);
    call.id = (!matches!(id, Bson::Undefined)).then(|| to_text(&id));
    call.body = row;
    let answer = generic::run(app, &mut call).await;
    fail_on_errors(&answer)
}

/// `o._id.toString() === id` of `_.find`
fn has_id(object: &Bson, id: &Bson) -> Result<bool, Thrown> {
    let own = property(object, "_id")?;
    if matches!(own, Bson::Null | Bson::Undefined) {
        return Err(read_of_nothing(if matches!(own, Bson::Null) { "null" } else { "undefined" }, "toString"));
    }
    Ok(matches!(id, Bson::String(id) if *id == to_text(&own)))
}

/// The position of the first item of a list with an id (`_.find(list, o => o._id.toString() === id)`).
fn position_of(list: Option<&Bson>, id: &Bson) -> Result<Option<usize>, Thrown> {
    let Some(Bson::Array(items)) = list else { return Ok(None) };
    for (at, item) in items.iter().enumerate() {
        if has_id(item, id)? {
            return Ok(Some(at));
        }
    }
    Ok(None)
}

/// Where a version is in a row (`getVersionFromId`) : the list of an event listener for an event, the versions of
/// the row for the others.
fn version_path(model: Model, row: &Bson, id: &Bson) -> Result<Option<(Option<usize>, usize)>, Thrown> {
    if model == Model::AmEvents {
        let listeners = property(row, "eventListeners")?;
        let Bson::Array(listeners) = listeners else {
            return Err(js_error("TypeError", "eventObj.eventListeners is not iterable"));
        };
        for (at, listener) in listeners.iter().enumerate() {
            let versions = property(listener, "versions")?;
            if let Some(found) = position_of(Some(&versions), id)? {
                return Ok(Some((Some(at), found)));
            }
        }
        return Ok(None);
    }
    let versions = property(row, "versions")?;
    Ok(position_of(Some(&versions), id)?.map(|found| (None, found)))
}

/// The version at a place of [`version_path`].
fn version_at(row: &mut Bson, (listener, at): (Option<usize>, usize)) -> Option<&mut Document> {
    let row = row.as_document_mut()?;
    let versions = match listener {
        Some(listener) => row
            .get_array_mut("eventListeners")
            .ok()?
            .get_mut(listener)?
            .as_document_mut()?
            .get_array_mut("versions")
            .ok()?,
        None => row.get_array_mut("versions").ok()?,
    };
    versions.get_mut(at)?.as_document_mut()
}

/// `revertVersionCode` : the code of a version put back.
async fn version_code(app: &Arc<App>, model: Model, mut row: Bson, version: &Bson, old: Bson) -> Result<(), Thrown> {
    let Some(place) = version_path(model, &row, version)? else {
        return Err(js_error("TypeError", "Cannot set properties of undefined (setting 'apiCodeStr')"));
    };
    if let Some(version) = version_at(&mut row, place) {
        version.insert("apiCodeStr", old);
    }
    update_by_id(app, model, row).await
}

/// `revertHookCodeAfterVersion` : the code of a hook of a version put back.
async fn hook_of_version(
    app: &Arc<App>,
    model: Model,
    mut row: Bson,
    version: &Bson,
    hook: &Bson,
    list: &str,
    old: Bson,
) -> Result<(), Thrown> {
    let Some(place) = version_path(model, &row, version)? else {
        return Err(read_of_nothing("undefined", list));
    };
    let Some(version) = version_at(&mut row, place) else { return Ok(()) };
    let hooks = version.get(list).cloned().filter(is_truthy);
    let Some(at) = position_of(hooks.as_ref(), hook)? else {
        return Err(js_error("TypeError", "Cannot set properties of undefined (setting 'hookCode')"));
    };
    if let Ok(hooks) = version.get_array_mut(list)
        && let Some(hook) = hooks.get_mut(at).and_then(Bson::as_document_mut)
    {
        hook.insert("hookCode", old);
    }
    update_by_id(app, model, row).await
}

/// `revertHookCode` : the code of a hook of the row put back.
async fn hook_code(
    app: &Arc<App>,
    model: Model,
    mut row: Bson,
    hook: &Bson,
    list: &str,
    old: Bson,
) -> Result<(), Thrown> {
    let hooks = property(&row, list)?;
    let hooks = Some(hooks).filter(is_truthy);
    let Some(at) = position_of(hooks.as_ref(), hook)? else {
        return Err(js_error("TypeError", "Cannot set properties of undefined (setting 'hookCode')"));
    };
    if let Some(hook) = row
        .as_document_mut()
        .and_then(|row| row.get_array_mut(list).ok())
        .and_then(|hooks| hooks.get_mut(at))
        .and_then(Bson::as_document_mut)
    {
        hook.insert("hookCode", old);
    }
    update_by_id(app, model, row).await
}

/// `revertMainConfigYAML` : the item the YAML names read back from the tree, as a pull reads it.
async fn main_yaml(reader: &mut Reader<'_>, status: &Document, kind: SyncType, model: Model) -> Result<(), Thrown> {
    let old = yaml_value(status.get("oldContent"));
    let mut only = match old {
        Bson::Document(only) => only,
        Bson::Array(_) => Document::new(),
        Bson::Null => return Err(js_error("TypeError", "Cannot set properties of null (setting '_id')")),
        other => {
            return Err(js_error(
                "TypeError",
                format!("Cannot create property '_id' on {} '{}'", type_of(&other), to_text(&other)),
            ));
        }
    };
    only.insert("_id", status.get("itemObjectIdMain").cloned().unwrap_or(Bson::Undefined));
    match model {
        Model::Users => reader.read_kind(SyncType::AdminUser).await,
        _ => {
            reader.revert_items(kind, model, only).await;
            Ok(())
        }
    }
}

/// `compareObjects` : whether two items of a model are the same item, by what names it.
#[must_use]
pub fn same_item(model: Model, left: &Document, right: &Document) -> bool {
    let same = |keys: &[&str]| {
        keys.iter().all(|key| {
            strict_equals(left.get(*key).unwrap_or(&Bson::Undefined), right.get(*key).unwrap_or(&Bson::Undefined))
        })
    };
    match model {
        Model::AmEvents
        | Model::CustomApis
        | Model::Instances
        | Model::Groups
        | Model::Schedulers
        | Model::AmTestCases
        | Model::AmApiTestingStates
        | Model::LogProfiles
        | Model::DatabasesMigrations => same(&["name"]),
        Model::Users => same(&["email"]),
        Model::UtilityClasses => same(&["name", "folderPath"]),
        Model::WebSocketEvents => {
            if !same(&["apiCategory"]) {
                return false;
            }
            match left.get("apiCategory").and_then(Bson::as_str) {
                Some("INSTANCES") => same(&["instanceName", "databaseName", "collectionName", "instanceApiName"]),
                Some("CUSTOM_APIS") => same(&["customApiName"]),
                Some("SYSTEM_APIS") => same(&["systemApiName"]),
                _ => false,
            }
        }
        Model::Schemas | Model::CollectionHooks => same(&["instanceName", "databaseName", "collectionName"]),
        Model::InstanceApiSettings | Model::InstanceApiHooks => {
            same(&["instanceName", "databaseName", "collectionName", "apiId"])
        }
        Model::InstanceHooks => same(&["instanceName"]),
        Model::DatabaseHooks => same(&["instanceName", "databaseName"]),
        Model::SystemApiSettings | Model::SystemApiHooks => same(&["apiId"]),
        Model::ApiUsers => same(&["username"]),
        // Process initializers, auth providers … : `undefined`, never the same.
        _ => false,
    }
}

/// `decideProceedOrNotForRevertObject` : whether an item of the tree is not the one a revert takes back.
#[must_use]
pub fn skipped_by_revert(model: Model, only: &Document, item: &Document) -> bool {
    !same_item(model, item, only)
}

/// lodash `_.set(object, path, value)` : the objects on the way are made, a list where the next step is an index.
fn lodash_set(target: &mut Bson, path: &Bson, value: Bson) {
    if !matches!(target, Bson::Document(_) | Bson::Array(_)) {
        return;
    }
    let steps: Vec<String> = match path {
        Bson::String(path) => {
            let plain =
                !path.contains(['.', '[']) || target.as_document().is_some_and(|object| object.contains_key(path));
            if plain { vec![path.clone()] } else { am_value::js::value::path_steps(path).map(str::to_owned).collect() }
        }
        Bson::Array(steps) => steps.iter().map(to_text).collect(),
        other => vec![to_text(other)],
    };
    set_steps(target, &steps, value);
}

/// Whether a step of a path is an index of a list (`isIndex`).
fn is_index(step: &str) -> bool {
    step == "0"
        || (step.starts_with(|c: char| c.is_ascii_digit() && c != '0')
            && step.chars().all(|c| c.is_ascii_digit())
            && step.len() < 16)
}

fn set_steps(target: &mut Bson, steps: &[String], value: Bson) {
    let Some((first, rest)) = steps.split_first() else { return };
    if matches!(first.as_str(), "__proto__" | "constructor" | "prototype") {
        return;
    }
    if rest.is_empty() {
        assign(target, first, value);
        return;
    }
    let child = match target {
        Bson::Document(object) => object.get_mut(first.as_str()),
        Bson::Array(items) => first.parse::<usize>().ok().and_then(|at| items.get_mut(at)),
        _ => None,
    };
    match child {
        Some(child) if matches!(child, Bson::Document(_) | Bson::Array(_)) => set_steps(child, rest, value),
        _ => {
            let mut made = if is_index(&rest[0]) { Bson::Array(Vec::new()) } else { Bson::Document(Document::new()) };
            set_steps(&mut made, rest, value);
            assign(target, first, made);
        }
    }
}

/// `object[key] = value`
fn assign(target: &mut Bson, key: &str, value: Bson) {
    match target {
        Bson::Document(object) => {
            object.insert(key, value);
        }
        Bson::Array(items) if is_index(key) => {
            let Ok(at) = key.parse::<usize>() else { return };
            if at >= items.len() {
                items.resize(at + 1, Bson::Null);
            }
            items[at] = value;
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_is_taken_back_into_a_row_of_the_account_only() {
        let (mine, other) = ("6c00000000000000000000a1", "6c00000000000000000000a2");
        let row = "6c00000000000000000000b9";
        // The user of a revert is read as JSON has it (`lean`) ; a row is named by the id the page sent.
        let user = doc! { "_id": mine, "userType": "ADMIN" };
        assert_eq!(
            own_row(&user, Model::CustomApis, Bson::String(row.to_owned())),
            Some(doc! { "_id": row, "user": mine })
        );
        assert_eq!(
            own_row(&user, Model::Groups, Bson::String(row.to_owned())),
            Some(doc! { "_id": row, "user": mine })
        );
        // Among the users the row is the user itself : the id of another user names none.
        assert_eq!(own_row(&user, Model::Users, Bson::String(mine.to_owned())), Some(doc! { "_id": mine }));
        assert_eq!(own_row(&user, Model::Users, Bson::String(other.to_owned())), None);
        let id = bson::oid::ObjectId::parse_str(mine).expect("an id");
        assert_eq!(
            own_row(&doc! { "_id": id }, Model::Users, Bson::String(mine.to_owned())),
            Some(doc! { "_id": mine }),
            "an id as it is kept"
        );
        // A user without an id reaches no row.
        assert_eq!(own_row(&doc! {}, Model::Users, Bson::String(mine.to_owned())), None);
        assert_eq!(
            own_row(&doc! {}, Model::Groups, Bson::String(row.to_owned())),
            Some(doc! { "_id": row, "user": Bson::Null })
        );
    }

    #[test]
    fn changes_are_sorted_for_a_revert() {
        let body = Bson::Array(vec![
            Bson::Document(doc! { "gitSyncTypeMain": "API users", "n": 1 }),
            Bson::Document(doc! { "gitSyncTypeMain": "Custom APIs", "n": 2 }),
            Bson::Document(doc! { "n": 3 }),
            Bson::Document(doc! { "gitSyncTypeMain": "Custom APIs", "n": 4 }),
        ]);
        let order: Vec<i32> =
            sorted(&body).expect("sorted").iter().map(|status| status.get_i32("n").unwrap_or_default()).collect();
        assert_eq!(order, [2, 4, 1, 3]);
        let rename = Bson::Array(vec![
            Bson::Document(doc! { "gitSyncTypeMain": "Groups", "gitStatus": DELETED, "n": 1 }),
            Bson::Document(doc! { "gitSyncTypeMain": "Custom APIs", "gitStatus": DELETED, "n": 2 }),
            Bson::Document(doc! { "gitSyncTypeMain": "Groups", "gitStatus": ADDED, "n": 3 }),
            Bson::Document(doc! { "gitSyncTypeMain": "Custom APIs", "gitStatus": ADDED, "n": 4 }),
        ]);
        let order: Vec<i32> =
            sorted(&rename).expect("sorted").iter().map(|status| status.get_i32("n").unwrap_or_default()).collect();
        assert_eq!(order, [4, 2, 3, 1], "what goes before what comes back, within a part");
        assert!(sorted(&Bson::Null).is_err());
        assert!(sorted(&Bson::Array(vec![Bson::Int32(5)])).is_err());
        assert_eq!(sorted(&Bson::String(String::new())).map(|list| list.len()).ok(), Some(0));
    }

    #[test]
    fn paths_are_set_as_lodash_sets_them() {
        let mut row = Bson::Document(doc! { "settings": { "a": 1 } });
        lodash_set(&mut row, &Bson::String("settings.dockerFile".to_owned()), Bson::String("FROM x".to_owned()));
        lodash_set(&mut row, &Bson::String("list[1].x".to_owned()), Bson::Int32(1));
        lodash_set(&mut row, &Bson::Undefined, Bson::Int32(2));
        assert_eq!(
            row,
            Bson::Document(
                doc! { "settings": { "a": 1, "dockerFile": "FROM x" }, "list": [Bson::Null, { "x": 1 }], "undefined": 2 }
            )
        );
    }

    #[test]
    fn items_are_named_as_the_node_backend_names_them() {
        let class = doc! { "name": "a", "folderPath": "b" };
        assert!(same_item(Model::UtilityClasses, &class, &class.clone()));
        assert!(!same_item(Model::UtilityClasses, &class, &doc! { "name": "a", "folderPath": "c" }));
        assert!(!same_item(Model::ProcessInitializers, &doc! { "name": "a" }, &doc! { "name": "a" }));
        assert!(!skipped_by_revert(Model::CustomApis, &doc! { "name": "a", "_id": "x" }, &doc! { "name": "a" }));
        assert!(skipped_by_revert(Model::CustomApis, &doc! { "name": "a" }, &doc! { "name": "b" }));
        assert!(!skipped_by_revert(
            Model::Schemas,
            &doc! { "instanceName": "i", "databaseName": "d", "collectionName": "c", "_id": "x" },
            &doc! {
                "instanceName": "i", "databaseName": "d", "collectionName": "c"
            }
        ));
    }
}
