//! The files of a project folder are the items of its account : read at start, watched, written back.
//!
//! The live tests need a Redis (`AM_TEST_REDIS`, see [`crate::testing::installation`]) : they do nothing without it.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use bson::{Bson, Document, doc};

use super::*;
use crate::app::{App, collection};
use crate::sites::generic::{self, Call, Operation};
use crate::sites::models::Model;

#[test]
fn only_paths_of_src_are_written() {
    assert!(is_safe("src/groups/anon/anon.yaml"));
    assert!(is_safe("src/custom_apis/x/pre-hooks/check.ts"));
    for wrong in [
        "groups/anon/anon.yaml",
        "src/",
        "src//anon.yaml",
        "src/../config.toml",
        "src/groups/../../x",
        "src/groups/./a",
        "src/groups/a\\b",
        "src/groups/a\u{0}b",
        "tsconfig.json",
    ] {
        assert!(!is_safe(wrong), "{wrong}");
    }
}

#[test]
fn a_path_names_its_part_and_its_item() {
    assert_eq!(part_of("src/groups/anon/anon.yaml"), Some(SyncType::Groups));
    assert_eq!(part_of("src/web_socket_events/x/x.yaml"), Some(SyncType::EventsWs));
    assert_eq!(
        part_of("src/Groups/anon/anon.yaml"),
        Some(SyncType::Groups),
        "the folders of repositories written before"
    );
    assert_eq!(part_of("src/types/db-interfaces.d.ts"), None, "written by API Maker, never read");
    assert_eq!(part_of("src/api_security_report/x.yaml"), None);
    assert_eq!(part_of("migrations/1_a.sql"), None);
    assert_eq!(item_folder("src/groups/anon/anon.yaml").as_deref(), Some("src/groups/anon"));
    assert_eq!(item_folder("src/custom_apis/hello/pre-hooks/check.ts").as_deref(), Some("src/custom_apis/hello"));
    assert_eq!(item_folder("src/admin_user/data.yaml").as_deref(), Some("src/admin_user"));
    assert_eq!(item_folder("src/admin_user/sandbox/python/Dockerfile").as_deref(), Some("src/admin_user"));
    assert_eq!(item_folder("src/groups/loose.yaml").as_deref(), Some("src/groups"), "a file of the part itself");
    assert!(in_folder("src/groups/anon/anon.yaml", "src/groups/anon"));
    assert!(!in_folder("src/groups/anonymous/anonymous.yaml", "src/groups/anon"), "a folder is not a prefix of a name");
}

#[test]
fn the_items_of_a_part_the_folder_has_and_does_not_list_are_gone() {
    let files: BTreeMap<String, Vec<u8>> =
        [("src/groups/anon/anon.yaml", "name: anon"), ("src/schedulers/daily/daily.yaml", "name: daily")]
            .into_iter()
            .map(|(path, text)| (path.to_owned(), text.as_bytes().to_vec()))
            .collect();
    let on_disk = by_part(&files);
    assert_eq!(on_disk.get(&SyncType::Groups).map(BTreeSet::len), Some(1));
    let rendered = doc! {
        "/repo/src/groups/anon/anon.yaml": { "content": "" },
        "/repo/src/groups/old/old.yaml": { "content": "" },
        "/repo/src/custom_apis/kept/kept.yaml": { "content": "" },
        "/repo/src/admin_user/data.yaml": { "content": "" },
    };
    let gone = gone_items(&on_disk, &rendered);
    assert_eq!(gone.len(), 1, "{gone:?}");
    assert_eq!(gone.get(&SyncType::Groups), Some(&BTreeSet::from(["src/groups/old".to_owned()])));
}

/// An account of a scratch installation, and a project folder of its own.
struct Project {
    app: Arc<App>,
    _root: tempfile::TempDir,
    folder: tempfile::TempDir,
    user: Arc<Document>,
    files: Arc<Files>,
    id: String,
}

impl Project {
    async fn new(name: &str) -> Option<Self> {
        let (app, root) = crate::testing::installation(name).await?;
        let person = crate::testing::person(&app, "ADMIN", &format!("{name}@example.com"), "the password").await;
        let id = person.get_str("_id").expect("an id").to_owned();
        let oid = bson::oid::ObjectId::parse_str(&id).expect("an id");
        let users = app.meta.database().collection::<Document>(collection::USERS);
        let user = Arc::new(users.find_one(doc! { "_id": oid }).await.expect("read").expect("there"));
        let folder = tempfile::tempdir().expect("a folder");
        let files = Arc::new(Files::new(folder.path()));
        Some(Self { app, _root: root, folder, user, files, id })
    }

    fn put(&self, path: &str, text: &str) {
        let path = self.folder.path().join(path);
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("made");
        std::fs::write(path, text).expect("written");
    }

    fn read(&self, path: &str) -> Option<String> {
        std::fs::read_to_string(self.folder.path().join(path)).ok()
    }

    async fn groups(&self) -> Vec<String> {
        let rows = generic::find(&self.app, Model::Groups, &doc! { "user": &self.id }, None, None, None, None)
            .await
            .expect("read");
        let mut names: Vec<String> =
            rows.iter().filter_map(|row| row.get_str("name").ok().map(str::to_owned)).collect();
        names.sort();
        names
    }

    async fn group(&self, name: &str) -> Option<Document> {
        generic::find_one(&self.app, Model::Groups, &doc! { "user": &self.id, "name": name }, None).await.expect("read")
    }

    /// A look of the watcher, once what was written is older than a file being written.
    async fn look(&self) -> Vec<serde_json::Value> {
        tokio::time::sleep(SETTLING + std::time::Duration::from_millis(50)).await;
        self.files.look(&self.app, &self.user, &self.user).await
    }

    async fn load(&self) -> Report {
        self.files.load(&self.app, &self.user, &self.user).await
    }
}

fn group_yaml(name: &str, system_api: &str) -> String {
    format!("name: {name}\nactive: true\nqueryParams:\n  systemApiNames:\n    - {system_api}\n")
}

fn reaches(group: &Document) -> Vec<String> {
    group
        .get_document("queryParams")
        .and_then(|params| params.get_array("systemApiNames"))
        .map(|names| names.iter().filter_map(Bson::as_str).map(str::to_owned).collect())
        .unwrap_or_default()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_folder_is_read_into_the_account_at_start() {
    let Some(project) = Project::new("project_files_load").await else { return };
    project.put("src/groups/anon/anon.yaml", &group_yaml("anon", "HASH_DATA"));
    project.put("src/groups/authenticated/authenticated.yaml", &group_yaml("authenticated", "ENCRYPT_DATA"));
    project.put("src/types/db-interfaces.d.ts", "// written by API Maker, never read");
    let report = project.load().await;
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert_eq!(report.saved.get("groups"), Some(&2));
    assert_eq!(project.groups().await, ["anon", "authenticated"]);
    assert_eq!(reaches(&project.group("anon").await.expect("there")), ["HASH_DATA"]);
    assert!(report.loaded_at > 0);
    assert!(project.look().await.is_empty(), "nothing changed since");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_changed_file_is_saved_and_a_folder_which_went_is_deleted() {
    let Some(project) = Project::new("project_files_watch").await else { return };
    project.put("src/groups/anon/anon.yaml", &group_yaml("anon", "HASH_DATA"));
    project.put("src/groups/staff/staff.yaml", &group_yaml("staff", "HASH_DATA"));
    assert!(project.load().await.errors.is_empty());
    // The engine gave the new items their guid in their files.
    let text = project.read("src/groups/anon/anon.yaml").expect("there");
    assert!(text.lines().any(|line| line.starts_with("guid:")), "{text}");
    // A changed file : the item is saved again.
    project.put("src/groups/anon/anon.yaml", &text.replace("HASH_DATA", "ENCRYPT_DATA"));
    let said = project.look().await;
    assert_eq!(said.len(), 1, "{said:?}");
    assert_eq!(said[0]["part"], "groups");
    assert_eq!(reaches(&project.group("anon").await.expect("there")), ["ENCRYPT_DATA"]);
    // A new folder : a new item.
    project.put("src/groups/guests/guests.yaml", &group_yaml("guests", "HASH_DATA"));
    project.look().await;
    assert_eq!(project.groups().await, ["anon", "guests", "staff"]);
    // A folder which went : its item is deleted.
    std::fs::remove_dir_all(project.folder.path().join("src/groups/staff")).expect("removed");
    let said = project.look().await;
    assert_eq!(said[0]["deleted"], serde_json::json!(["src/groups/staff"]), "{said:?}");
    assert_eq!(project.groups().await, ["anon", "guests"]);
    // The same bytes written again (an editor which saves without a change) : nothing to save.
    let text = project.read("src/groups/anon/anon.yaml").expect("there");
    project.put("src/groups/anon/anon.yaml", &text);
    assert!(project.look().await.is_empty());
    assert_eq!(project.groups().await, ["anon", "guests"], "no item twice");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_item_the_folder_has_not_is_deleted_at_start_for_the_parts_it_has() {
    let Some(project) = Project::new("project_files_gone").await else { return };
    project.put("src/groups/anon/anon.yaml", &group_yaml("anon", "HASH_DATA"));
    assert!(project.load().await.errors.is_empty());
    // An item made while the engine was not running, which the folder does not have.
    let mut call = Call::new(Model::Groups, Operation::Create);
    call.body = Bson::Document(doc! { "name": "stray", "active": true, "user": &project.id });
    let answer = generic::run(&project.app, &mut call).await;
    assert!(answer.get_document("data").is_ok(), "{answer}");
    assert_eq!(project.groups().await, ["anon", "stray"]);
    let report = project.load().await;
    assert_eq!(report.deleted.get("groups"), Some(&1), "{report:?}");
    assert_eq!(project.groups().await, ["anon"]);
}

/// The reading of the folder never writes an item the folder has not : the account's own items of a part the folder
/// has (its `Default` group) are deleted, not written into the folder of the app.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_reading_writes_no_item_the_folder_has_not() {
    let Some(project) = Project::new("project_files_no_stray").await else { return };
    let mut call = Call::new(Model::Groups, Operation::Create);
    call.body = Bson::Document(doc! { "name": "stray", "active": true, "user": &project.id });
    assert!(generic::run(&project.app, &mut call).await.get_document("data").is_ok());
    project.put("src/groups/anon/anon.yaml", &group_yaml("anon", "HASH_DATA"));
    project.put("src/groups/staff/staff.yaml", &group_yaml("staff", "HASH_DATA"));
    let report = project.load().await;
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert!(!project.groups().await.contains(&"stray".to_owned()), "deleted from the account");
    let folders: Vec<String> = std::fs::read_dir(project.folder.path().join("src/groups"))
        .expect("read")
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    assert_eq!(folders, ["anon", "staff"], "nothing of the account written into the folder");
    // The items of the folder got their guids.
    assert!(project.read("src/groups/anon/anon.yaml").expect("there").contains("guid:"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_save_of_the_panel_is_written_back_and_not_read_again() {
    let Some(project) = Project::new("project_files_back").await else { return };
    project.put("src/groups/anon/anon.yaml", &group_yaml("anon", "HASH_DATA"));
    assert!(project.load().await.errors.is_empty());
    let row = project.group("anon").await.expect("there");
    let id = row.get("_id").cloned().expect("an id");
    // The panel changes the group.
    let mut call = Call::new(Model::Groups, Operation::Change);
    call.id = Some(crate::sites::id_of(Some(&id)).expect("an id").to_hex());
    call.body = Bson::Document(doc! { "queryParams": { "systemApiNames": ["ENCRYPT_DATA"] } });
    let answer = generic::run(&project.app, &mut call).await;
    assert!(answer.get_document("data").is_ok(), "{answer}");
    super::written_back(&project.app, &project.files, Model::Groups, &project.user, &project.user, Some(&id), false)
        .await;
    let text = project.read("src/groups/anon/anon.yaml").expect("written");
    assert!(text.contains("ENCRYPT_DATA"), "{text}");
    assert!(!text.contains("HASH_DATA"), "{text}");
    // What the engine wrote is not a change of the folder.
    assert!(project.look().await.is_empty());
    // A removal in the panel : every part again, the folder of the group goes.
    let mut call = Call::new(Model::Groups, Operation::Remove);
    call.id = Some(crate::sites::id_of(Some(&id)).expect("an id").to_hex());
    let answer = generic::run(&project.app, &mut call).await;
    assert!(answer.get("success").is_some(), "{answer}");
    super::written_back(&project.app, &project.files, Model::Groups, &project.user, &project.user, None, true).await;
    assert!(project.read("src/groups/anon/anon.yaml").is_none(), "the folder of the removed group went");
    assert!(project.look().await.iter().all(|said| said.get("deleted").is_none()), "nothing deleted twice");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_account_is_found_by_its_path_or_made() {
    let Some((app, _root)) = crate::testing::installation("project_files_account").await else { return };
    // The first admin of the installation is there : another path is made.
    crate::testing::person(&app, "ADMIN", "first@example.com", "the password").await;
    let made = ensure_account(&app, "teamboard", "TeamBoard").await.expect("made");
    assert_eq!(made.get_str("apiPath").ok(), Some("teamboard"));
    assert_eq!(made.get_str("userType").ok(), Some("ADMIN"));
    assert_eq!(made.get_str("email").ok(), Some("teamboard@project.local"));
    let found = ensure_account(&app, "teamboard", "TeamBoard").await.expect("found");
    assert_eq!(found.get("_id"), made.get("_id"), "made once");
    // No sample data : the items of the project's account are the files of the app.
    let id = made.get_object_id("_id").expect("an id").to_hex();
    for model in [Model::CustomApis, Model::UtilityClasses, Model::WebSocketEvents] {
        let rows = generic::find(&app, model, &doc! { "user": &id }, None, None, None, None).await.expect("read");
        assert!(rows.is_empty(), "{model:?} : {rows:?}");
    }
}

/// The instance the importer writes is an item the account takes as it is : its connection string the name of a secret
/// of the environment.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_instance_of_the_importer_is_saved() {
    let Some(project) = Project::new("project_files_instance").await else { return };
    project.put("src/instances/supabase/supabase.yaml", &crate::supabase::importer::instance_yaml());
    let report = project.load().await;
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    let saved =
        generic::find_one(&project.app, Model::Instances, &doc! { "user": &project.id, "name": "supabase" }, None)
            .await
            .expect("read")
            .expect("saved");
    assert_eq!(saved.get_str("type").ok(), Some("POSTGRE_SQL_DB"));
    assert_eq!(saved.get_str("connectionString").ok(), Some("SUPABASE_DB_URL"));
    let text = project.read("src/instances/supabase/supabase.yaml").expect("there");
    assert!(text.lines().any(|line| line.starts_with("guid:")), "its guid written back : {text}");
}
