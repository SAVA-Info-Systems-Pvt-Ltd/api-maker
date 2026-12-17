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
    let gone = gone_of(&on_disk, &folders_of_rendered(rendered.keys()));
    assert_eq!(gone.len(), 1, "{gone:?}");
    assert_eq!(gone.get(&SyncType::Groups), Some(&BTreeSet::from(["src/groups/old".to_owned()])));
}

/// An account of a scratch installation, and a project folder of its own.
struct Project {
    app: Arc<App>,
    root: tempfile::TempDir,
    folder: tempfile::TempDir,
    user: Arc<Document>,
    files: Arc<Files>,
    id: String,
}

impl Project {
    async fn new(name: &str) -> Option<Self> {
        let (app, root) = crate::testing::installation(name).await?;
        Some(Self::of(app, root, name).await)
    }

    /// [`Project::new`] on a store of its own in a file ([`STORE`] in the folder of the installation), which the test
    /// reads too ([`Writes`]).
    async fn in_file(name: &str) -> Option<Self> {
        let (installed, root) = crate::testing::installation(name).await?;
        let url = format!("sqlite:{}", root.path().join(STORE).display());
        let options = am_internal_db::StoreOptions { create: true, ..am_internal_db::StoreOptions::default() };
        let meta = Arc::new(am_meta::MetaStore::connect(&url, &options).await.expect("a store in a file"));
        let app = App::new(Arc::clone(&installed.settings), meta);
        crate::sites::settings::ensure(&app).await.expect("the settings of the root user");
        Some(Self::of(app, root, name).await)
    }

    async fn of(app: Arc<App>, root: tempfile::TempDir, name: &str) -> Self {
        let person = crate::testing::person(&app, "ADMIN", &format!("{name}@example.com"), "the password").await;
        let id = person.get_str("_id").expect("an id").to_owned();
        let oid = bson::oid::ObjectId::parse_str(&id).expect("an id");
        let users = app.meta.database().collection::<Document>(collection::USERS);
        let user = Arc::new(users.find_one(doc! { "_id": oid }).await.expect("read").expect("there"));
        let folder = tempfile::tempdir().expect("a folder");
        let files = Arc::new(Files::new(folder.path()));
        Self { app, root, folder, user, files, id }
    }

    /// The triggers which count what the store of a [`Project::in_file`] writes from now on.
    fn writes(&self) -> Writes {
        Writes::count(&self.root.path().join(STORE))
    }

    /// The folder read by another process of the app which starts its engine : a reader which knows none of its files.
    async fn load_anew(&self) -> Report {
        Files::new(self.folder.path()).load(&self.app, &self.user, &self.user).await
    }

    /// The rows of the groups and the instances, by their names : the id of each.
    async fn ids(&self) -> BTreeMap<String, Bson> {
        let mut ids = BTreeMap::new();
        for model in [Model::Groups, Model::Instances] {
            let rows = generic::find(&self.app, model, &doc! { "user": &self.id }, None, None, None, None)
                .await
                .expect("read");
            for row in rows {
                let name = row.get_str("name").expect("a name");
                ids.insert(format!("{model:?} {name}"), row.get("_id").cloned().expect("an id"));
            }
        }
        ids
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

/// The file of the store of a [`Project::in_file`], in the folder of its installation.
const STORE: &str = "store.db";

/// What the store of a [`Project::in_file`] writes into the tables of the items, counted by triggers of SQLite in its
/// file : each row made, changed or deleted, whoever asks it.
struct Writes {
    connection: rusqlite::Connection,
}

impl Writes {
    /// The triggers, made in the file of the store for the tables of the items which are there.
    fn count(file: &std::path::Path) -> Self {
        let connection = rusqlite::Connection::open(file).expect("the file of the store");
        connection.busy_timeout(std::time::Duration::from_secs(20)).expect("a wait for the store");
        connection
            .execute_batch("CREATE TABLE IF NOT EXISTS probe_writes (collection TEXT NOT NULL, write TEXT NOT NULL);")
            .expect("the table of the counts");
        for kind in ORDER {
            let Some(model) = crate::git::model_of(kind) else { continue };
            let name = model.spec().collection;
            let table: Option<String> = connection
                .query_row("SELECT tbl FROM am_store_collections WHERE name = ?1", [name], |row| row.get(0))
                .ok();
            let Some(table) = table else { continue };
            for (write, event) in [("made", "INSERT"), ("changed", "UPDATE"), ("deleted", "DELETE")] {
                connection
                    .execute_batch(&format!(
                        "CREATE TRIGGER IF NOT EXISTS \"probe_{write}_{table}\" AFTER {event} ON \"{table}\" \
                         BEGIN INSERT INTO probe_writes VALUES ('{name}', '{write}'); END;"
                    ))
                    .expect("a trigger");
            }
        }
        Self { connection }
    }

    /// The writes since the last call, by table and kind (`am_groups deleted`) : each count, then they are forgotten.
    fn taken(&self) -> BTreeMap<String, i64> {
        let mut said = self
            .connection
            .prepare("SELECT collection || ' ' || write, count(*) FROM probe_writes GROUP BY 1")
            .expect("a count");
        let counted: BTreeMap<String, i64> = said
            .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?)))
            .expect("counted")
            .map(|counted| counted.expect("a count"))
            .collect();
        self.connection.execute("DELETE FROM probe_writes", []).expect("forgotten");
        counted
    }
}

/// The key of a count of [`Writes::taken`].
fn write_of(model: Model, write: &str) -> String {
    format!("{} {write}", model.spec().collection)
}

/// Another process of an app which starts its engine finds the items of the folder in the store all of them share : it
/// writes nothing, so no process ever finds one missing (an item deleted to be made again : `Instance with name
/// 'supabase' does not exist.`). An item whose file changed is changed where it is, a folder which went still deletes its
/// item.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_start_which_finds_the_items_as_they_were_writes_nothing() {
    let Some(project) = Project::in_file("project_files_restart").await else { return };
    project.put("src/groups/anon/anon.yaml", &group_yaml("anon", "HASH_DATA"));
    project.put("src/groups/staff/staff.yaml", &group_yaml("staff", "HASH_DATA"));
    project.put("src/instances/supabase/supabase.yaml", &crate::supabase::importer::instance_yaml());
    let first = project.load().await;
    assert!(first.errors.is_empty(), "{:?}", first.errors);
    assert_eq!(first.written.get("groups"), Some(&2), "{first:?}");
    assert_eq!(first.written.get("instances"), Some(&1), "{first:?}");
    let ids = project.ids().await;
    assert_eq!(ids.len(), 3, "{ids:?}");
    let writes = project.writes();
    // The engine starts again : the folder is as the account has it.
    let again = project.load_anew().await;
    assert_eq!(writes.taken(), BTreeMap::new(), "nothing of the items is written");
    assert!(again.errors.is_empty(), "{:?}", again.errors);
    assert!(again.written.is_empty(), "{again:?}");
    assert!(again.deleted.is_empty(), "{again:?}");
    assert_eq!(again.saved.get("groups"), Some(&2), "every item of the folder is read : {again:?}");
    assert_eq!(project.ids().await, ids);
    // A YAML written otherwise which says the same (its keys in another order, a comment) is as the account has it.
    let text = project.read("src/groups/staff/staff.yaml").expect("there");
    let read = am_value::yaml_parse::parse(&text).expect("a YAML");
    let mut keys: Vec<(String, Bson)> = read.as_document().expect("an object").clone().into_iter().collect();
    keys.reverse();
    let reversed = am_value::yaml::write(&Bson::Document(keys.into_iter().collect())).expect("a YAML");
    assert_ne!(reversed, text);
    project.put("src/groups/staff/staff.yaml", &format!("# The staff.\n{reversed}"));
    let reordered = project.load_anew().await;
    assert!(reordered.written.is_empty(), "{reordered:?}");
    assert_eq!(writes.taken(), BTreeMap::new());
    // A changed file : its item is changed where it is.
    let text = project.read("src/groups/anon/anon.yaml").expect("there");
    project.put("src/groups/anon/anon.yaml", &text.replace("HASH_DATA", "ENCRYPT_DATA"));
    let changed = project.load_anew().await;
    assert!(changed.errors.is_empty(), "{:?}", changed.errors);
    assert_eq!(changed.written, BTreeMap::from([("groups".to_owned(), 1)]), "{changed:?}");
    let counted = writes.taken();
    assert!(counted.get(&write_of(Model::Groups, "changed")).is_some_and(|count| *count >= 1), "{counted:?}");
    for write in ["made", "deleted"] {
        assert_eq!(counted.get(&write_of(Model::Groups, write)), None, "{counted:?}");
    }
    assert_eq!(counted.get(&write_of(Model::Instances, "deleted")), None, "{counted:?}");
    assert_eq!(project.ids().await, ids, "the same rows");
    assert_eq!(reaches(&project.group("anon").await.expect("there")), ["ENCRYPT_DATA"]);
    // A folder which went : its item is deleted, and nothing else.
    std::fs::remove_dir_all(project.folder.path().join("src/groups/staff")).expect("removed");
    let gone = project.load_anew().await;
    assert_eq!(gone.deleted.get("groups"), Some(&1), "{gone:?}");
    assert!(gone.written.is_empty(), "{gone:?}");
    let counted = writes.taken();
    assert_eq!(counted.get(&write_of(Model::Groups, "deleted")), Some(&1), "{counted:?}");
    assert_eq!(counted.get(&write_of(Model::Groups, "made")), None, "{counted:?}");
    assert_eq!(project.groups().await, ["anon"]);
}

/// A folder renamed with the name its YAML gives, the guid kept : the same row, renamed where it is.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_renamed_folder_is_its_item_renamed_where_it_is() {
    let Some(project) = Project::in_file("project_files_rename").await else { return };
    project.put("src/groups/anon/anon.yaml", &group_yaml("anon", "HASH_DATA"));
    project.put("src/groups/staff/staff.yaml", &group_yaml("staff", "HASH_DATA"));
    assert!(project.load().await.errors.is_empty());
    let id = project.group("anon").await.expect("there").get("_id").cloned();
    let text = project.read("src/groups/anon/anon.yaml").expect("there");
    std::fs::remove_dir_all(project.folder.path().join("src/groups/anon")).expect("removed");
    project.put("src/groups/visitors/visitors.yaml", &text.replace("name: anon", "name: visitors"));
    let writes = project.writes();
    let report = project.load_anew().await;
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert!(report.deleted.is_empty(), "{report:?}");
    assert_eq!(project.groups().await, ["staff", "visitors"]);
    assert_eq!(project.group("visitors").await.expect("there").get("_id").cloned(), id, "the same row");
    let counted = writes.taken();
    for write in ["made", "deleted"] {
        assert_eq!(counted.get(&write_of(Model::Groups, write)), None, "{counted:?}");
    }
    let written = project.read("src/groups/visitors/visitors.yaml").expect("written");
    assert!(written.contains("name: visitors"), "{written}");
}

/// A file the watcher sees changed : its item is changed where it is.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_change_the_watcher_sees_is_saved_where_its_item_is() {
    let Some(project) = Project::in_file("project_files_watched").await else { return };
    project.put("src/groups/anon/anon.yaml", &group_yaml("anon", "HASH_DATA"));
    project.put("src/groups/staff/staff.yaml", &group_yaml("staff", "HASH_DATA"));
    assert!(project.load().await.errors.is_empty());
    let id = project.group("anon").await.expect("there").get("_id").cloned();
    let writes = project.writes();
    let text = project.read("src/groups/anon/anon.yaml").expect("there");
    project.put("src/groups/anon/anon.yaml", &text.replace("HASH_DATA", "ENCRYPT_DATA"));
    let said = project.look().await;
    assert_eq!(said.len(), 1, "{said:?}");
    assert_eq!(said[0]["saved"], serde_json::json!(["src/groups/anon"]), "{said:?}");
    let counted = writes.taken();
    assert!(counted.get(&write_of(Model::Groups, "changed")).is_some_and(|count| *count >= 1), "{counted:?}");
    for write in ["made", "deleted"] {
        assert_eq!(counted.get(&write_of(Model::Groups, write)), None, "{counted:?}");
    }
    let row = project.group("anon").await.expect("there");
    assert_eq!(row.get("_id").cloned(), id);
    assert_eq!(reaches(&row), ["ENCRYPT_DATA"]);
}

/// A part in the folder of the name a repository written before gave it is moved to its folder of today : the engine
/// compares the items and writes them back there. Beside the folder of today, its item folders go into it, but one it
/// has already.
#[test]
fn a_part_in_its_folder_of_before_moves_to_its_folder_of_today() {
    let folder = tempfile::tempdir().expect("a folder");
    let put = |path: &str, text: &str| {
        let path = folder.path().join(path);
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("made");
        std::fs::write(path, text).expect("written");
    };
    let names = |path: &str| -> Vec<String> { names_in(&folder.path().join(path)).into_keys().collect() };
    let read = |path: &str| std::fs::read_to_string(folder.path().join(path)).expect("there");
    // Alone : renamed, where the names of files do not tell cases apart too (`Groups` and `groups`).
    put("src/Groups/anon/anon.yaml", "name: anon");
    put("src/Custom APIs/orders/orders.yaml", "name: orders of before");
    put("src/Custom APIs/users/users.yaml", "name: users");
    put("src/custom_apis/orders/orders.yaml", "name: orders");
    let files = Files::new(folder.path());
    let seen = Seen { len: 10, modified: None, digest: [0; 32] };
    files.known.lock().insert("src/Groups/anon/anon.yaml".to_owned(), seen);
    let (said, left) = files.to_folders_of_today(None);
    assert_eq!(names("src"), ["Custom APIs", "custom_apis", "groups"]);
    assert_eq!(read("src/groups/anon/anon.yaml"), "name: anon");
    assert_eq!(names("src/custom_apis"), ["orders", "users"]);
    assert_eq!(read("src/custom_apis/orders/orders.yaml"), "name: orders", "the folder of today stays as it is");
    assert_eq!(names("src/Custom APIs"), ["orders"], "the item it has already stays where it was");
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].contains("`src/Custom APIs/orders` stays where it is"), "{said:?}");
    assert_eq!(left, BTreeSet::from([SyncType::CustomApis]));
    assert_eq!(files.known.lock().get("src/groups/anon/anon.yaml"), Some(&seen), "a move is no change");
    // Once that item went, the folder of before goes too.
    std::fs::remove_dir_all(folder.path().join("src/Custom APIs/orders")).expect("removed");
    let (said, left) = files.to_folders_of_today(None);
    assert!(said.is_empty() && left.is_empty(), "{said:?} {left:?}");
    assert_eq!(names("src"), ["custom_apis", "groups"]);
    // A folder written a moment ago may still be being copied : the watcher waits for it.
    put("src/Schedulers/daily/daily.yaml", "name: daily");
    let (said, left) = files.to_folders_of_today(Some(SystemTime::now()));
    assert!(said.is_empty(), "{said:?}");
    assert_eq!(left, BTreeSet::from([SyncType::Schedulers]));
    assert_eq!(names("src"), ["Schedulers", "custom_apis", "groups"]);
    let (_, left) = files.to_folders_of_today(Some(SystemTime::now() + SETTLING * 2));
    assert!(left.is_empty(), "{left:?}");
    assert_eq!(read("src/schedulers/daily/daily.yaml"), "name: daily");
}

/// A folder of an item which went, while the item has a folder of the other name of its part (one of before left
/// beside the one of today) : its item is there, nothing is deleted.
#[test]
fn an_item_with_a_folder_of_the_other_name_of_its_part_is_there() {
    let scanned: BTreeMap<String, ()> = [("src/custom_apis/orders/orders.yaml".to_owned(), ())].into();
    assert!(in_other_folder("src/Custom APIs/orders", &scanned));
    assert!(!in_other_folder("src/custom_apis/orders", &scanned), "its own folder is not another one");
    assert!(!in_other_folder("src/Custom APIs/users", &scanned));
    assert!(!in_other_folder("src/admin_user", &scanned), "the settings of the account are no item folder");
    let before: BTreeMap<String, ()> = [("src/Custom APIs/orders/orders.yaml".to_owned(), ())].into();
    assert!(in_other_folder("src/custom_apis/orders", &before));
}

/// A project folder whose part is in the folder of the name a repository written before gave it (`src/Groups`) : its
/// items are read, kept (they were deleted again at the end of each start, the account's items being compared with the
/// folders of today) and the part moves to its folder of today. A start after writes nothing.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_items_of_a_part_in_its_folder_of_before_are_kept() {
    let Some(project) = Project::in_file("project_files_before").await else { return };
    project.put("src/Groups/anon/anon.yaml", &group_yaml("anon", "HASH_DATA"));
    project.put("src/Groups/staff/staff.yaml", &group_yaml("staff", "HASH_DATA"));
    let first = project.load().await;
    assert!(first.errors.is_empty(), "{:?}", first.errors);
    assert!(first.deleted.is_empty(), "nothing is deleted : {first:?}");
    assert_eq!(project.groups().await, ["anon", "staff"]);
    let parts: Vec<String> = names_in(&project.folder.path().join(SRC)).into_keys().collect();
    assert_eq!(parts, ["groups"], "the part is in its folder of today");
    let text = project.read("src/groups/anon/anon.yaml").expect("there");
    assert!(text.lines().any(|line| line.starts_with("guid:")), "its guid written back : {text}");
    let ids = project.ids().await;
    let writes = project.writes();
    let again = project.load_anew().await;
    assert_eq!(writes.taken(), BTreeMap::new(), "a start after writes nothing");
    assert!(again.errors.is_empty() && again.deleted.is_empty() && again.written.is_empty(), "{again:?}");
    assert_eq!(project.ids().await, ids);
}

/// A part written back whole removes the item folders of the part it did not write, in the folder of today of the part
/// only : one of before left beside it stays (where the names of files do not tell cases apart, it would be the folder
/// just written).
#[tokio::test]
async fn a_part_written_back_whole_leaves_its_folder_of_before() {
    let folder = tempfile::tempdir().expect("a folder");
    let put = |path: &str, text: &str| {
        let path = folder.path().join(path);
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("made");
        std::fs::write(path, text).expect("written");
    };
    put("src/Custom APIs/orders/orders.yaml", "name: orders of before");
    put("src/custom_apis/stray/stray.yaml", "name: stray");
    let files = Files::new(folder.path());
    let rendered = doc! {
        "/repo/src/custom_apis/orders/orders.yaml": { "content": am_value::base64::encode(b"name: orders\n") },
    };
    files.write(&rendered, Some(&BTreeSet::from([SyncType::CustomApis]))).await;
    let there = |path: &str| folder.path().join(path).exists();
    assert!(there("src/custom_apis/orders/orders.yaml"), "written");
    assert!(!there("src/custom_apis/stray"), "an item folder of today it did not write goes");
    assert!(there("src/Custom APIs/orders/orders.yaml"), "the folder of before stays");
}

/// A part written back whole into a folder whose name differs from the one wanted by its case only (`Staff` for
/// `staff`) : where the names of files do not tell cases apart they are one folder, which keeps its files and takes the
/// name wanted.
#[tokio::test]
async fn a_folder_written_back_under_another_case_keeps_its_files() {
    let folder = tempfile::tempdir().expect("a folder");
    let path = folder.path().join("src/groups/Staff/Staff.yaml");
    std::fs::create_dir_all(path.parent().expect("a folder")).expect("made");
    std::fs::write(&path, "name: Staff\n").expect("written");
    let files = Files::new(folder.path());
    let rendered = doc! {
        "/repo/src/groups/staff/staff.yaml": { "content": am_value::base64::encode(b"name: staff\n") },
    };
    files.write(&rendered, Some(&BTreeSet::from([SyncType::Groups]))).await;
    let names = |path: &str| -> Vec<String> { names_in(&folder.path().join(path)).into_keys().collect() };
    assert_eq!(names("src/groups"), ["staff"]);
    assert_eq!(names("src/groups/staff"), ["staff.yaml"]);
    let text = std::fs::read_to_string(folder.path().join("src/groups/staff/staff.yaml")).expect("there");
    assert_eq!(text, "name: staff\n");
}

/// An item whose folder is not the one the engine writes for it (named otherwise, or by another case) : it is saved,
/// moved to its folder with its files as the server writes them, and kept. It was deleted at the end of each start
/// (its folder of the engine missing from the disk). A start after writes nothing.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_item_in_a_folder_of_another_name_moves_to_its_folder() {
    let Some(project) = Project::in_file("project_files_named_otherwise").await else { return };
    project.put("src/groups/admins/admins.yaml", &group_yaml("administrators", "HASH_DATA"));
    project.put("src/groups/Staff/Staff.yaml", &group_yaml("staff", "HASH_DATA"));
    let first = project.load().await;
    assert!(first.errors.is_empty(), "{:?}", first.errors);
    assert!(first.deleted.is_empty(), "nothing is deleted : {first:?}");
    assert_eq!(project.groups().await, ["administrators", "staff"]);
    let names = |path: &str| -> Vec<String> { names_in(&project.folder.path().join(path)).into_keys().collect() };
    assert_eq!(names("src/groups"), ["administrators", "staff"], "each item in its folder");
    for name in ["administrators", "staff"] {
        assert_eq!(names(&format!("src/groups/{name}")), [format!("{name}.yaml")], "as the server writes it");
        let text = project.read(&format!("src/groups/{name}/{name}.yaml")).expect("there");
        assert!(text.lines().any(|line| line.starts_with("guid:")), "{text}");
    }
    let ids = project.ids().await;
    let writes = project.writes();
    let again = project.load_anew().await;
    assert_eq!(writes.taken(), BTreeMap::new(), "a start after writes nothing");
    assert!(again.errors.is_empty() && again.deleted.is_empty() && again.written.is_empty(), "{again:?}");
    assert_eq!(project.ids().await, ids);
}

/// A name changed in the YAML of an item, its folder kept : the item is renamed where it is and its folder moves to the
/// new name, at a start and when the watcher sees it. It was deleted at the end of the start.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_name_changed_in_a_yaml_renames_the_item_and_moves_its_folder() {
    let Some(project) = Project::in_file("project_files_renamed_in_yaml").await else { return };
    project.put("src/groups/anon/anon.yaml", &group_yaml("anon", "HASH_DATA"));
    project.put("src/groups/staff/staff.yaml", &group_yaml("staff", "HASH_DATA"));
    assert!(project.load().await.errors.is_empty());
    let id = project.group("anon").await.expect("there").get("_id").cloned();
    let names = || -> Vec<String> { names_in(&project.folder.path().join("src/groups")).into_keys().collect() };
    // At a start.
    let text = project.read("src/groups/anon/anon.yaml").expect("there");
    project.put("src/groups/anon/anon.yaml", &text.replace("name: anon", "name: visitors"));
    let writes = project.writes();
    let report = project.load_anew().await;
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert!(report.deleted.is_empty(), "{report:?}");
    assert_eq!(project.groups().await, ["staff", "visitors"]);
    assert_eq!(project.group("visitors").await.expect("there").get("_id").cloned(), id, "the same row");
    let counted = writes.taken();
    for write in ["made", "deleted"] {
        assert_eq!(counted.get(&write_of(Model::Groups, write)), None, "{counted:?}");
    }
    assert_eq!(names(), ["staff", "visitors"]);
    // Seen by the watcher.
    let watcher = Files::new(project.folder.path());
    assert!(watcher.load(&project.app, &project.user, &project.user).await.written.is_empty());
    let text = project.read("src/groups/visitors/visitors.yaml").expect("there");
    project.put("src/groups/visitors/visitors.yaml", &text.replace("name: visitors", "name: guests"));
    tokio::time::sleep(SETTLING + std::time::Duration::from_millis(50)).await;
    let said = watcher.look(&project.app, &project.user, &project.user).await;
    assert!(said.iter().all(|what| what.get("deleted").is_none()), "{said:?}");
    assert_eq!(project.groups().await, ["guests", "staff"]);
    assert_eq!(project.group("guests").await.expect("there").get("_id").cloned(), id, "the same row");
    assert_eq!(names(), ["guests", "staff"]);
    tokio::time::sleep(SETTLING + std::time::Duration::from_millis(50)).await;
    assert!(watcher.look(&project.app, &project.user, &project.user).await.is_empty(), "a move is no change");
    let again = project.load_anew().await;
    assert!(again.deleted.is_empty() && again.written.is_empty(), "{again:?}");
}

/// A folder renamed whose item can not be saved (it names a system API which is not there) : the item stays as it was,
/// it is not deleted for its folder of the engine being missing.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_item_whose_save_fails_stays_whatever_its_folder() {
    let Some(project) = Project::in_file("project_files_refused").await else { return };
    project.put("src/groups/anon/anon.yaml", &group_yaml("anon", "HASH_DATA"));
    assert!(project.load().await.errors.is_empty());
    let id = project.group("anon").await.expect("there").get("_id").cloned();
    let text = project.read("src/groups/anon/anon.yaml").expect("there");
    std::fs::remove_dir_all(project.folder.path().join("src/groups/anon")).expect("removed");
    project.put("src/groups/visitors/visitors.yaml", &text.replace("HASH_DATA", "NOT_A_SYSTEM_API"));
    let report = project.load_anew().await;
    assert!(!report.errors.is_empty(), "the save is refused : {report:?}");
    assert!(report.deleted.is_empty(), "{report:?}");
    let row = project.group("anon").await.expect("there");
    assert_eq!(row.get("_id").cloned(), id);
    assert_eq!(reaches(&row), ["HASH_DATA"], "as it was");
}
