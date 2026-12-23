//! The languages an admin installs for its native code (`settings.nativeLanguages`, [`crate::native_languages`]) in
//! the repository of its account : written with the settings of the admin user by a commit, saved again by a pull and
//! by the local client, and every server told of what changed, once it can read it.
//!
//! The tests which save need a MongoDB and a Redis (`AM_TEST_MONGODB`, `AM_TEST_REDIS`, see
//! [`crate::testing::installation`]) : they do nothing without them.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use bson::{Bson, Document, doc};
use futures_util::StreamExt as _;

use am_value::js::value::is_truthy;

use super::kinds::{DATA, REPO, SRC, SyncType, YAML};
use super::memfs::{MemFs, join};
use super::read;
use super::write::{Writer, lean_document, yaml_of};
use crate::app::{App, collection};
use crate::error::Thrown;
use crate::native_languages::{chosen_of, refusal};
use crate::sites::generic::{self, Call, Operation};
use crate::sites::models::Model;

/// What an admin chose : Node.js with the version its code runs on, and Bun of a version which ends with a zero (a
/// number, were it written as it is), installed without being used.
fn chosen() -> Document {
    doc! {
        "node": { "versions": ["24.11.1", "22.21.0"], "use": "24.11.1" },
        "bun": { "versions": ["1.30"], "use": "" },
    }
}

/// A document with its keys in order, at every depth : two documents which hold the same are equal.
fn sorted(document: &Document) -> Bson {
    crate::sorting::sorted(&Bson::Document(document.clone()), None)
}

/// The languages a YAML of the admin user holds.
fn languages_in(yaml: &str) -> Option<Document> {
    let Bson::Document(user) = am_value::yaml_parse::parse_or_empty(yaml) else { return None };
    user.get_document("settings").ok()?.get_document("nativeLanguages").ok().cloned()
}

/// The file of the admin user in a tree.
fn data_yaml() -> String {
    join(&[REPO, SRC, SyncType::AdminUser.folder(), &format!("{DATA}{YAML}")])
}

#[tokio::test]
async fn the_languages_of_the_admin_are_written_with_its_settings_and_read_back_as_they_were() {
    let (app, _root) = crate::testing::app().await;
    let mut writer = Writer {
        app: &app,
        fs: MemFs::new(),
        status: HashMap::new(),
        user: doc! { "_id": "u1", "settings": { "sandbox": { "sandboxCount": 2 }, "nativeLanguages": chosen() } },
        admin: Document::new(),
        old_admin_user: None,
    };
    let mut row = doc! { "_id": "u1" };
    let clone = row.clone();
    let dir = join(&[SRC, SyncType::AdminUser.folder()]);
    writer.process_item(SyncType::AdminUser, Model::Users, &dir, &mut row, "", &clone).await.expect("written");
    let yaml = yaml_of(crate::sorting::sorted(&Bson::Document(row), None));
    assert!(yaml.contains("nativeLanguages:"), "{yaml}");

    // Read back, every version is the text it was : `1.30` is not the number 1.3.
    let read = languages_in(&yaml).expect("the languages in the YAML");
    assert_eq!(sorted(&read), sorted(&chosen()), "{yaml}");
    let versions =
        |id: &str| read.get_document(id).and_then(|of| of.get_array("versions")).cloned().unwrap_or_default();
    assert_eq!(versions("bun"), [Bson::String("1.30".to_owned())]);
    assert_eq!(chosen_of(&doc! { "settings": { "nativeLanguages": read.clone() } }).len(), 2);
    // What a pull saves of it passes the checks of a save.
    assert_eq!(refusal(&Bson::Document(read)), None);
}

/// An installation with an admin, as the database has it. `None` without a database to test on.
async fn installation_with_admin(name: &str) -> Option<(Arc<App>, tempfile::TempDir, Document)> {
    let (app, root) = crate::testing::installation(name).await?;
    let person = crate::testing::person(&app, "ADMIN", &format!("{name}@example.com"), "the password").await;
    let user = stored(&app, person.get_str("_id").expect("an id")).await;
    Some((app, root, user))
}

/// The admin user as the database has it, as `lean` reads it.
async fn stored(app: &App, id: &str) -> Document {
    let id = bson::oid::ObjectId::parse_str(id).expect("an id");
    let users = app.meta.database().collection::<Document>(collection::USERS);
    lean_document(users.find_one(doc! { "_id": id }).await.expect("read").expect("there"))
}

/// The languages an admin chose, as the database has them.
async fn languages_of(app: &App, id: &str) -> Option<Document> {
    stored(app, id).await.get_document("settings").ok()?.get_document("nativeLanguages").ok().cloned()
}

/// What every server is told of an admin, as it arrives.
struct Told {
    messages: redis::aio::PubSubStream,
    admin: String,
}

impl Told {
    async fn of(app: &App, admin: &str) -> Self {
        let messages = app.events.subscribe(&[crate::native_languages::CHANNEL]).await.expect("the Redis of the test");
        Self { messages, admin: admin.to_owned() }
    }

    /// The next message about the admin, within `patience`.
    async fn next(&mut self, patience: Duration) -> Option<serde_json::Value> {
        let until = Instant::now() + patience;
        loop {
            let left = until.saturating_duration_since(Instant::now());
            let message = tokio::time::timeout(left, self.messages.next()).await.ok().flatten()?;
            let text: String = message.get_payload().unwrap_or_default();
            let said: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
            if said["adminId"] == self.admin.as_str() {
                return Some(said);
            }
        }
    }
}

/// The admin user of a tree saved as a pull of git saves it : in a transaction, while the process says a pull runs,
/// and the end of the pull after the transaction is over. Nothing is told while the transaction is open : the
/// servers would read what the database held before it.
async fn pull(app: &Arc<App>, user: &Document, fs: MemFs, told: &mut Told) -> Result<(), Thrown> {
    let id = told.admin.clone();
    let _alone = crate::testing::PULLS.lock().await;
    let pulling = super::Pulling::of(&id);
    let transaction = app.meta.database().start_transaction().await.expect("a transaction");
    let mut reader = read::for_pull(app, fs, user, true);
    let (read, _) = crate::db::scoped(&transaction, Box::pin(reader.read_kind(SyncType::AdminUser))).await;
    assert_eq!(told.next(Duration::from_millis(500)).await, None, "the servers were told before the commit");
    if read.is_ok() {
        transaction.commit().await.expect("committed");
    } else {
        transaction.abort().await.expect("rolled back");
    }
    super::pull::end_of_pull(app, &id).await;
    drop(pulling);
    read
}

/// The tree with the YAML of the admin user changed as somebody else changed it in the branch : its languages, or none
/// at all (a branch committed before they were saved with the user).
fn with_languages(fs: &mut MemFs, languages: Option<Document>) {
    let text = fs.read_text(&data_yaml()).expect("the file of the admin user");
    let Bson::Document(mut user) = am_value::yaml_parse::parse_or_empty(&text) else { panic!("a user : {text}") };
    let mut settings = user.get_document("settings").cloned().unwrap_or_default();
    match languages {
        Some(languages) => settings.insert("nativeLanguages", languages),
        None => settings.remove("nativeLanguages"),
    };
    user.insert("settings", settings);
    fs.write(&data_yaml(), yaml_of(Bson::Document(user)));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_pull_saves_the_languages_of_the_branch_and_tells_every_server_once_they_can_be_read() {
    let Some((app, _root, user)) = installation_with_admin("git_native_languages_pull").await else { return };
    let id = user.get_str("_id").expect("an id").to_owned();
    let mut told = Told::of(&app, &id).await;

    // The admin chooses its languages in the Sandbox Settings : every server is told at once.
    let mut call = Call::new(Model::Users, Operation::Change);
    call.id = Some(id.clone());
    call.body = Bson::Document(doc! { "settings.nativeLanguages": chosen() });
    let answer = generic::run(&app, &mut call).await;
    assert!(answer.get("success").is_some_and(is_truthy), "{answer}");
    assert!(told.next(Duration::from_secs(10)).await.is_some(), "a save of the Sandbox Settings is told");

    // A commit writes them with the admin user.
    let mut writer = Writer {
        app: &app,
        fs: MemFs::new(),
        status: HashMap::new(),
        user: stored(&app, &id).await,
        admin: stored(&app, &id).await,
        old_admin_user: None,
    };
    writer.fs.mkdir_all(REPO);
    writer.write_kind(SyncType::AdminUser, None).await.expect("written");
    let committed = writer.fs.read_text(&data_yaml()).expect("the file of the admin user");
    assert_eq!(languages_in(&committed).as_ref().map(sorted), Some(sorted(&chosen())), "{committed}");

    // Somebody else changes them in the branch : a version added, the one the code runs on, a language less.
    let changed = doc! { "node": { "versions": ["24.11.1", "22.21.0", "20.19.5"], "use": "22.21.0" } };
    let mut fs = writer.fs.clone();
    with_languages(&mut fs, Some(changed.clone()));
    Box::pin(pull(&app, &user, fs.clone(), &mut told)).await.expect("pulled");
    assert_eq!(languages_of(&app, &id).await.as_ref().map(sorted), Some(sorted(&changed)));
    let said = told.next(Duration::from_secs(10)).await.expect("every server is told once the pull is over");
    assert_eq!(said["kind"], "changed");

    // The same branch again : nothing changed, nothing is told.
    Box::pin(pull(&app, &user, fs.clone(), &mut told)).await.expect("pulled again");
    assert_eq!(told.next(Duration::from_secs(1)).await, None, "a pull which changed nothing is told");

    // A branch whose languages can not be installed is refused in words, and nothing of it is saved.
    with_languages(&mut fs, Some(doc! { "node": { "versions": ["18.20.0"], "use": "18.20.0" } }));
    let refused = Box::pin(pull(&app, &user, fs.clone(), &mut told)).await.expect_err("refused");
    let Thrown::Errors(errors) = &refused else { panic!("errors for the person : {refused:?}") };
    let said = errors.first().and_then(|error| error.get_str("message").ok()).unwrap_or_default();
    assert!(said.contains("Node.js 18.20.0 is too old"), "{errors:?}");
    assert_eq!(languages_of(&app, &id).await.as_ref().map(sorted), Some(sorted(&changed)));
    assert_eq!(told.next(Duration::from_secs(1)).await, None);

    // A branch committed before the languages were saved with the admin user : the branch is the whole user, the
    // admin has none after the pull, and every server lets go of them.
    with_languages(&mut fs, None);
    Box::pin(pull(&app, &user, fs, &mut told)).await.expect("pulled");
    assert_eq!(languages_of(&app, &id).await, None);
    assert!(told.next(Duration::from_secs(10)).await.is_some(), "every server is told");
    crate::testing::drop_database(&app).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_local_client_saves_the_languages_of_the_admin_user_and_every_server_is_told() {
    let Some((app, _root, user)) = installation_with_admin("git_native_languages_local").await else { return };
    let id = user.get_str("_id").expect("an id").to_owned();
    let mut told = Told::of(&app, &id).await;
    let mut writer = Writer {
        app: &app,
        fs: MemFs::new(),
        status: HashMap::new(),
        user: user.clone(),
        admin: user.clone(),
        old_admin_user: None,
    };
    writer.fs.mkdir_all(REPO);
    writer.write_kind(SyncType::AdminUser, None).await.expect("written");
    with_languages(&mut writer.fs, Some(chosen()));
    let yaml = writer.fs.read_text(&data_yaml()).expect("the file of the admin user");

    // The file changed on the disk of the person : the local client sends its folder.
    let mut sent = Document::new();
    sent.insert(data_yaml(), doc! { "encoding": "base64", "content": am_value::base64::encode(yaml.as_bytes()) });
    let asked =
        doc! { "category": SyncType::AdminUser.folder(), "folderChangedOnLocalSystem": sent, "requestId": "r1" };
    let applied = super::local::save_folders(&app, &user, &asked).await;
    let errors = applied.message.as_ref().and_then(|message| message.get_array("errors").ok()).cloned();
    assert!(errors.unwrap_or_default().is_empty(), "{:?}", applied.message);
    assert_eq!(languages_of(&app, &id).await.as_ref().map(sorted), Some(sorted(&chosen())));
    assert!(told.next(Duration::from_secs(10)).await.is_some(), "every server is told at once");
    crate::testing::drop_database(&app).await;
}
