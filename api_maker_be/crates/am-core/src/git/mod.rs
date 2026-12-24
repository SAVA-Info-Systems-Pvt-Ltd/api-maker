//! The git integration (`GitUtils`, `GitUtilsHelper`, `GitUtilsHelper2`, `LocalClientWebSocketUtils`) : the items of
//! an account as the files of a repository, for the local client and for the Git page.
//!
//! The repository of the account is cloned into memory ([`clone`], `am-git` over HTTPS), what the items were is
//! taken out of its `src` folder, and every item is written again from the database ([`write`], [`common`]). What
//! differs from the commit of the branch is what changed since; the files themselves are what the local client
//! works on.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use bson::{Bson, Document};

pub mod agents_md;
pub mod batch;
pub mod clone;
pub mod code_files;
pub mod common;
pub mod files;
pub mod history;
pub mod hooks;
pub mod kinds;
pub mod local;
pub mod memfs;
pub mod pull;
pub mod read;
pub mod revert;
pub mod routes;
mod sent;
pub mod status;
mod unused;
pub mod webhooks;
pub mod write;

#[cfg(test)]
mod admin_user_tests;
#[cfg(test)]
mod hooks_tests;
#[cfg(test)]
mod kept_answers_tests;
#[cfg(test)]
mod language_files_tests;
#[cfg(test)]
mod native_languages_tests;
#[cfg(test)]
mod sent_tests;
#[cfg(test)]
mod skills_tests;

use self::kinds::{REPO, SRC, SyncType};
use self::memfs::join;
use self::write::Writer;
use crate::app::App;
use crate::error::Thrown;
use crate::sites::models::Model;

/// The accounts a pull of git is writing right now (`DH.isGitPullStarted` with `DH.gitPullUserId`).
static PULLING: std::sync::LazyLock<parking_lot::Mutex<std::collections::HashSet<String>>> =
    std::sync::LazyLock::new(|| parking_lot::Mutex::new(std::collections::HashSet::new()));

/// Whether a pull of git is writing the items of an account : the declarations of its code are not made then.
#[must_use]
pub fn is_pulling(user_id: &str) -> bool {
    PULLING.lock().contains(user_id)
}

/// Whether a pull of git runs in this process, of any account (`DH.isGitPullStarted`).
#[must_use]
pub fn is_any_pulling() -> bool {
    !PULLING.lock().is_empty()
}

/// Notes that a pull of git writes the items of an account (`true`), or that it ended (`false`).
pub fn set_pulling(user_id: &str, pulling: bool) {
    let mut accounts = PULLING.lock();
    if pulling {
        accounts.insert(user_id.to_owned());
    } else {
        accounts.remove(user_id);
    }
}

/// A pull of git which writes the items of an account, for as long as this value lives : the process says so
/// ([`is_pulling`]) until the value goes, however the pull ends. A note which stayed after a pull which panicked
/// would refuse every later pull of the process (`Git pull process is already in progress.`).
#[derive(Debug)]
pub(crate) struct Pulling(String);

impl Pulling {
    /// Notes that a pull writes the items of the account.
    pub(crate) fn of(user_id: &str) -> Self {
        set_pulling(user_id, true);
        Self(user_id.to_owned())
    }
}

impl Drop for Pulling {
    fn drop(&mut self) {
        set_pulling(&self.0, false);
    }
}

/// The parts of the repository a commit is about (`getCommitItemObject`) : all of them for an empty list, else the
/// parts the keys of the enum name (a value of the enum names none).
#[must_use]
pub fn items_of(keys: &[String]) -> BTreeSet<SyncType> {
    if keys.is_empty() {
        return SyncType::ALL.into_iter().collect();
    }
    keys.iter().filter_map(|key| SyncType::of_key(key)).collect()
}

/// `makeRepoReadyWithCurrentChanges` : the repository of the user cloned (its branch, one commit deep), the folders
/// of the parts in `items` taken out of `src` (with whatever `src` holds which is no part), and those parts written
/// again from the database. A developer never writes the folder of the administrator.
///
/// # Errors
///
/// What the clone throws (`Invalid git url provided.`), and what a writer throws.
pub async fn make_ready<'a>(
    app: &'a Arc<App>,
    user: &Document,
    admin: &Document,
    items: &BTreeSet<SyncType>,
) -> Result<(Writer<'a>, clone::Clone), Thrown> {
    let url = clone::url_of(user, &app.settings.am.pass_db_encrypt_decrypt);
    let branch = user.get("gitBranch").and_then(Bson::as_str).filter(|branch| !branch.is_empty()).map(str::to_owned);
    let cloned = clone::clone(url.as_deref(), branch.as_deref(), false, 1).await?;
    let mut writer = Writer {
        app,
        fs: cloned.fs.clone(),
        status: HashMap::new(),
        user: write::lean_document(user.clone()),
        admin: write::lean_document(admin.clone()),
        old_admin_user: None,
    };
    // The user as the repository has it, before its folder goes.
    let data = join(&[
        REPO,
        SRC,
        kinds::folder_in(&writer.fs, SyncType::AdminUser),
        &format!("{}{}", kinds::DATA, kinds::YAML),
    ]);
    writer.old_admin_user = writer.fs.read_text(&data).map(|text| am_value::yaml_parse::parse_or_empty(&text));
    remove_previous(&mut writer, items);
    write_parts(&mut writer, items).await?;
    Ok((writer, cloned))
}

/// `removeAllPreviousDataFromFS` : the folders of `src` of the parts to write again, and what is no part. The folder
/// a part had in a repository written before (`Custom APIs`) goes with it : the part is written into its folder of
/// today (`custom_apis`).
fn remove_previous(writer: &mut Writer<'_>, items: &BTreeSet<SyncType>) {
    let src = join(&[REPO, SRC]);
    writer.fs.mkdir_all(&src);
    let is_developer = writer.user.get("userType").and_then(Bson::as_str) == Some("DEVELOPER");
    for entry in writer.fs.read_dir(&src) {
        let path = join(&[&src, &entry.name]);
        match SyncType::of_folder(&entry.name).filter(|_| entry.is_folder) {
            Some(kind) => {
                if is_developer && kind == SyncType::AdminUser {
                    continue;
                }
                if items.contains(&kind) {
                    writer.fs.remove_all(&path);
                }
            }
            None => writer.fs.remove_all(&path),
        }
    }
}

/// The writers of the parts, in the order of the Node.js backend.
#[am_boxed::boxed]
pub(crate) async fn write_parts(writer: &mut Writer<'_>, items: &BTreeSet<SyncType>) -> Result<(), Thrown> {
    let has = |kind: SyncType| items.contains(&kind);
    for kind in [SyncType::CustomApis, SyncType::AuthProviders, SyncType::Instances, SyncType::UtilityClasses] {
        if has(kind) {
            writer.write_kind(kind, None).await?;
        }
    }
    let second = [
        SyncType::Schemas,
        SyncType::TestCases,
        SyncType::ApiTestingStates,
        SyncType::SecurityReport,
        SyncType::Events,
        SyncType::EventsWs,
        SyncType::Schedulers,
        SyncType::InstanceApiSettings,
        SyncType::InstanceApiHooks,
        SyncType::InstanceHooks,
        SyncType::DatabaseHooks,
        SyncType::CollectionHooks,
        SyncType::SystemApiSettings,
        SyncType::SystemApiHooks,
        SyncType::Groups,
        SyncType::LogProfiles,
        SyncType::DbMigrations,
        SyncType::ProcessInitializers,
        SyncType::AdminUser,
    ];
    for kind in second {
        if has(kind) {
            writer.write_kind(kind, None).await?;
        }
    }
    if has(SyncType::SsrWebsites) {
        crate::ssr::git::write(writer).await?;
    }
    if has(SyncType::DbInterfaces) {
        writer.write_db_interfaces().await?;
    }
    if has(SyncType::EditorConfigFile) {
        writer.write_editor_config();
    }
    if has(SyncType::GitIgnoreFile) {
        writer.write_git_ignore();
    }
    if has(SyncType::TsConfig) {
        writer.write_ts_config().await?;
    }
    if has(SyncType::PackageJson) {
        writer.write_package_json().await?;
    }
    if has(SyncType::AutoIncrements) {
        writer.write_auto_increments().await?;
    }
    if has(SyncType::AmTypes) {
        writer.write_am_types();
    }
    if has(SyncType::LocalClient) {
        writer.write_local_client().await?;
    }
    if has(SyncType::LocalClientConfigSample) {
        writer.write_local_client_sample().await?;
    }
    if has(SyncType::AgentsMd) {
        writer.write_agents_md();
    }
    // The skills for AI agents, in the two folders the tools read : after the map which names them.
    for kind in [SyncType::AgentsSkills, SyncType::ClaudeSkills] {
        if has(kind) {
            writer.write_skills(kind);
        }
    }
    if has(SyncType::ApiUsers) {
        writer.write_kind(SyncType::ApiUsers, None).await?;
    }
    Ok(())
}

/// The model and the folder of the items of a part (`EGitSyncType` → the class `writeDBItemsToGit` reads).
#[must_use]
pub fn model_of(kind: SyncType) -> Option<Model> {
    Some(match kind {
        SyncType::AdminUser => Model::Users,
        SyncType::ApiTestingStates => Model::AmApiTestingStates,
        SyncType::ApiUsers => Model::ApiUsers,
        SyncType::CustomApis => Model::CustomApis,
        SyncType::AuthProviders => Model::TokenGenerators,
        SyncType::SecurityReport => Model::AmSecurityReports,
        SyncType::DbMigrations => Model::DatabasesMigrations,
        SyncType::ProcessInitializers => Model::ProcessInitializers,
        SyncType::Events => Model::AmEvents,
        SyncType::Groups => Model::Groups,
        SyncType::Instances => Model::Instances,
        SyncType::InstanceApiHooks => Model::InstanceApiHooks,
        SyncType::InstanceHooks => Model::InstanceHooks,
        SyncType::DatabaseHooks => Model::DatabaseHooks,
        SyncType::CollectionHooks => Model::CollectionHooks,
        SyncType::InstanceApiSettings => Model::InstanceApiSettings,
        SyncType::LogProfiles => Model::LogProfiles,
        SyncType::Schedulers => Model::Schedulers,
        SyncType::Schemas => Model::Schemas,
        SyncType::SystemApiHooks => Model::SystemApiHooks,
        SyncType::SystemApiSettings => Model::SystemApiSettings,
        SyncType::TestCases => Model::AmTestCases,
        SyncType::UtilityClasses => Model::UtilityClasses,
        SyncType::EventsWs => Model::WebSocketEvents,
        _ => return None,
    })
}

/// The part a model is written as (the writer `dataModifiedPostHook` calls for a saved item).
#[must_use]
pub fn kind_of(model: Model) -> Option<SyncType> {
    SyncType::ALL.into_iter().find(|kind| model_of(*kind) == Some(model))
}

/// The files of the items of an account as the repository keeps them, written into an empty tree : no repository is
/// cloned (the account of a project folder has none, [`crate::project_files`]). `/repo/src/…` → `{ encoding,
/// content }`.
///
/// # Errors
///
/// What a writer throws.
pub async fn rendered(
    app: &Arc<App>,
    user: &Document,
    admin: &Document,
    items: &BTreeSet<SyncType>,
) -> Result<Document, Thrown> {
    Ok(files::serialized(&written(app, user, admin, items).await?.fs))
}

/// [`rendered`], as the writer leaves it : every file by its path in [`Writer::fs`] (`/repo/src/…`), and what each one
/// was written from in [`Writer::status`] (the row of an item : `itemObjectIdMain`).
///
/// # Errors
///
/// What a writer throws.
pub async fn written<'a>(
    app: &'a Arc<App>,
    user: &Document,
    admin: &Document,
    items: &BTreeSet<SyncType>,
) -> Result<Writer<'a>, Thrown> {
    let mut writer = Writer {
        app,
        fs: memfs::MemFs::new(),
        status: HashMap::new(),
        user: write::lean_document(user.clone()),
        admin: write::lean_document(admin.clone()),
        old_admin_user: None,
    };
    writer.fs.mkdir_all(REPO);
    writer.old_admin_user = Some(Bson::Document(write::json_copy(&writer.admin)));
    remove_previous(&mut writer, items);
    write_parts(&mut writer, items).await?;
    Ok(writer)
}

/// The files of an account for its local client (`getAllDataForLocalClient`) : the repository with every item
/// written again, each file dated with the item it was written from. The SSR websites are in it too
/// (`src/ssr/<website>`), each file dated with itself : the local client saves them back as it saves the items.
/// The folders of the skills for AI agents are left out : the local client keeps `src/` and `tsconfig.json` only, and
/// they come to a folder with the commits of the branch, as `AGENTS.md` does.
///
/// # Errors
///
/// What [`make_ready`] throws.
pub async fn local_client_data(app: &Arc<App>, user: &Document, admin: &Document) -> Result<Document, Thrown> {
    let (writer, _) = make_ready(app, user, admin, &items_of(&[])).await?;
    let mut data = Document::new();
    for (path, content) in writer.fs.walked() {
        if crate::skills::is_in_a_skills_folder(path) {
            continue;
        }
        let mut file = bson::doc! { "encoding": "base64", "content": am_value::base64::encode(content) };
        if let Some(updated) = writer
            .status
            .get(path)
            .and_then(|status| status.get("itemUpdatedAtMain"))
            .filter(|updated| am_value::js::value::is_truthy(updated))
        {
            file.insert("updatedAt", updated.clone());
        }
        data.insert(path.clone(), file);
    }
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pull_is_noted_until_it_ends_however_it_ends() {
        let account = "the account of the test of the note of a pull";
        assert!(!is_pulling(account));
        let pulling = Pulling::of(account);
        assert!(is_pulling(account));
        drop(pulling);
        assert!(!is_pulling(account));
        // A pull which panics is noted no longer : the pulls after it are not told that one is in progress.
        let panicked = std::panic::catch_unwind(|| {
            let _pulling = Pulling::of(account);
            assert!(is_pulling(account));
            panic!("on purpose");
        });
        assert!(panicked.is_err());
        assert!(!is_pulling(account));
    }
}
