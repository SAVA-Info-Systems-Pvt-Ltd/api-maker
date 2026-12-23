//! Kept answers and what an account defines in files : what a pull of its repository saves, what its local client sends, what
//! somebody changes in the folder of a project, a change of the Git page which is taken back. What was kept with the old definition is not given any more
//! ([`crate::sites::definitions`]).
//!
//! The tests need a MongoDB and a Redis (`AM_TEST_MONGODB`, `AM_TEST_REDIS`) : else they do nothing.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use bson::{Document, doc};

use super::kinds::{self, REPO, SRC, SyncType};
use super::memfs::{MemFs, join};
use super::read;
use super::write::{Writer, lean_document};
use crate::app::collection;
use crate::instance::kept_deep_tests::{Keeping, Shop};
use crate::project_files::Files;

/// The account of a shop, as the parts of its repository are written and read.
async fn account_of(shop: &Shop) -> Document {
    let account = shop.app.find_one(collection::USERS, doc! { "_id": shop.account }).await.expect("read");
    account.expect("the account").as_ref().clone()
}

/// The schemas of the account get their names and their code, as the panel saves them : a repository has these.
async fn write_as_code(shop: &Shop) {
    let stored = shop.app.meta.database().collection::<Document>(collection::SCHEMAS);
    let schemas = shop.app.find(collection::SCHEMAS, doc! { "user": shop.account }).await.expect("read");
    for schema in schemas.iter() {
        let name = format!("db_{}", schema.get_str("collectionName").expect("a table"));
        let config = doc! { "name": &name, "schema": schema.get_document("properties").expect("the columns").clone() };
        let code = format!("module.exports = {};\n", am_value::json::to_string(&config.into()));
        let saved = doc! { "$set": { "name": name, "propertiesCode": code } };
        let id = schema.get_object_id("_id").expect("an id");
        stored.update_one(doc! { "_id": id }, saved).await.expect("written");
    }
    shop.app.meta.cache().invalidate(collection::SCHEMAS);
}

/// The schemas of the account, as a commit writes them.
async fn schemas_of(shop: &Shop) -> MemFs {
    let user = lean_document(account_of(shop).await);
    let mut writer = Writer {
        app: &shop.app,
        fs: MemFs::new(),
        status: HashMap::new(),
        user: user.clone(),
        admin: user,
        old_admin_user: None,
    };
    writer.fs.mkdir_all(REPO);
    writer.write_kind(SyncType::Schemas, None).await.expect("written");
    writer.fs
}

/// The file with the columns of the customers, and its text with their column of a city referring to another table.
fn customers_in(schemas: &MemFs, refer_to: &str) -> (String, String) {
    let folder = join(&[REPO, SRC, SyncType::Schemas.folder()]);
    let mut files =
        schemas.files_under(&folder).filter_map(|(path, text)| Some((path, std::str::from_utf8(text).ok()?)));
    let (path, text) = files.find(|(_, text)| text.contains("city_id")).expect("the schema of the customers");
    let changed = text.replace("cities", refer_to).replace("countries", refer_to);
    assert_ne!(changed, text, "{text}");
    (path.clone(), changed)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_answer_is_made_anew_once_a_file_changes_what_it_is_made_with() {
    let settings = [("am__port", "47957")];
    let Some(shop) = Shop::open_with("kept_pull", Keeping::OnlyThe("orders"), &settings).await else { return };
    write_as_code(&shop).await;
    let user = Arc::new(account_of(&shop).await);
    let id = shop.account.to_hex();
    let ask = async || shop.orders_to_cities().await;
    let mut wrong = Vec::new();
    let mut check = async |what: &str, changes: std::pin::Pin<Box<dyn Future<Output = ()> + '_>>| {
        // (The end of a pull takes keys of other tests : it waits for the ones which count on theirs.)
        let keys_stay = crate::testing::INTERNAL_KEYS.write().await;
        shop.forget().await;
        let first = ask().await;
        shop.rename_unseen("orders", 1, "unseen").await;
        let kept = ask().await;
        shop.fill("orders").await;
        drop(keys_stay);
        changes.await;
        let next = ask().await;
        shop.forget().await;
        let truth = ask().await;
        if kept != first || truth == first || next != truth {
            wrong.push(format!("{what} : first {first}, kept {kept}, next {next}, it is {truth}"));
        }
    };

    // A pull : in a transaction, every row of the part made anew.
    let mut schemas = schemas_of(&shop).await;
    let (path, text) = customers_in(&schemas, "countries");
    schemas.write(&path, text);
    let pulls = async {
        let _alone = crate::testing::PULLS.lock().await;
        let pulling = super::Pulling::of(&id);
        let transaction = shop.app.meta.database().start_transaction().await.expect("a transaction");
        let mut reader = read::for_pull(&shop.app, schemas, &user, true);
        crate::db::scoped(&transaction, Box::pin(reader.read_kind(SyncType::Schemas))).await.0.expect("read");
        assert!(reader.errors.is_empty(), "{:?}", reader.errors);
        transaction.commit().await.expect("committed");
        super::pull::end_of_pull(&shop.app, &id).await;
        drop(pulling);
    };
    check("a pull", Box::pin(pulls)).await;

    // A change of the Git page which is taken back : the YAML of the item, and the code beside it, as the branch has them.
    let mut schemas = schemas_of(&shop).await;
    let (path, text) = customers_in(&schemas, "cities");
    let yaml = path.replace(kinds::CONFIG, "").replace(kinds::SETTINGS_EXTENSION, kinds::YAML);
    let of_customers = doc! { "user": shop.account, "collectionName": "customers" };
    let row = shop.app.find_one(collection::SCHEMAS, of_customers).await.expect("read").expect("the schema");
    let status = doc! {
        "isRevertSupported": true, "filePathOriginal": &yaml, "gitStatus": super::status::MODIFIED,
        "monacoLanguage": "yaml", "gitSyncTypeMain": SyncType::Schemas.name(),
        "gitSyncSub1": kinds::sub::CONFIG_MAIN_YAML, "itemObjectIdMain": row.get_object_id("_id").expect("an id").to_hex(),
        "oldContent": schemas.read_text(&yaml).unwrap_or_else(|| panic!("{yaml}")),
    };
    schemas.write(&path, text);
    let reverts = async {
        let reverted = super::revert::revert(&shop.app, &user, &user, vec![status], Some(schemas)).await;
        reverted.unwrap_or_else(|thrown| panic!("{thrown:?}"));
    };
    check("a change taken back", Box::pin(reverts)).await;

    // The local client : the folder of the item, as it is on the disk of somebody.
    let schemas = schemas_of(&shop).await;
    let (path, text) = customers_in(&schemas, "countries");
    let folder = super::memfs::parent(&path).to_owned();
    let encoded = |text: &[u8]| doc! { "encoding": "base64", "content": am_value::base64::encode(text) };
    let mut sent: Document =
        schemas.files_under(&folder).map(|(path, text)| (path.clone(), encoded(text).into())).collect();
    sent.insert(path, encoded(text.as_bytes()));
    let sends = async {
        let asked = doc! {
            "category": SyncType::Schemas.folder(), "folderChangedOnLocalSystem": sent, "requestId": "r1",
        };
        let applied = super::local::save_folders(&shop.app, &user, &asked).await;
        let errors = applied.message.as_ref().and_then(|message| message.get_array("errors").ok()).cloned();
        assert!(errors.unwrap_or_default().is_empty(), "{:?}", applied.message);
    };
    check("the local client", Box::pin(sends)).await;

    // The folder of a project, which is watched.
    let project = tempfile::tempdir().expect("a folder");
    let on_disk = |path: &str| project.path().join(path.trim_start_matches(&format!("{REPO}/")));
    let schemas = schemas_of(&shop).await;
    for (path, text) in schemas.files_under(&join(&[REPO, SRC, SyncType::Schemas.folder()])) {
        let path = on_disk(path);
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("made");
        std::fs::write(path, text).expect("written");
    }
    let files = Arc::new(Files::new(project.path()));
    let report = files.load(&shop.app, &user, &user).await;
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    let (path, text) = customers_in(&schemas_of(&shop).await, "cities");
    let looks = async {
        std::fs::write(on_disk(&path), text).expect("written");
        // (A file which is being written is left for the next look.)
        tokio::time::sleep(Duration::from_millis(400)).await;
        let said = files.look(&shop.app, &user, &user).await;
        assert_eq!(said.len(), 1, "{said:?}");
    };
    check("the folder of a project", Box::pin(looks)).await;
    assert!(wrong.is_empty(), "{wrong:#?}");
    shop.close().await;
}
