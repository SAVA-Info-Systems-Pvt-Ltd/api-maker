//! The second factor of the person (`mfa` of the admin user : its TOTP secret, its recovery codes) stays on its server :
//! no commit writes it to the repository, a repository which already holds it loses it with the next commit, and a pull
//! never takes it from a branch.
//!
//! The test which saves needs a MongoDB and a Redis (`AM_TEST_MONGODB`, `AM_TEST_REDIS`, see
//! [`crate::testing::installation`]) : it does nothing without them.

use std::collections::HashMap;

use bson::{Bson, Document, doc};

use super::kinds::{DATA, REPO, SRC, SyncType, YAML};
use super::memfs::{MemFs, join};
use super::read;
use super::write::{Writer, lean_document, yaml_of};
use crate::app::collection;
use crate::sites::models::Model;

/// What the secrets of a second factor look like in a row : none of these texts may reach a file.
const SECRETS: [&str; 3] = ["the-totp-secret", "the-recovery-code", "the-other-recovery-code"];

fn second_factor() -> Document {
    doc! {
        "totpEnabled": true,
        "totpSecret": SECRETS[0],
        "totpConfirmedAt": "2026-10-01T00:00:00.000Z",
        "recoveryCodes": [SECRETS[1], SECRETS[2]],
        "recoveryCodesGeneratedAt": "2026-10-01T00:00:00.000Z",
        "lastVerifiedAt": "2026-10-02T00:00:00.000Z",
        "lastVerifiedMethod": "TOTP",
    }
}

fn data_yaml() -> String {
    join(&[REPO, SRC, SyncType::AdminUser.folder(), &format!("{DATA}{YAML}")])
}

/// The YAML a commit writes for the admin user.
async fn written(user: Document, admin: Document, old_admin_user: Option<Bson>) -> String {
    let (app, _root) = crate::testing::app().await;
    let mut writer = Writer { app: &app, fs: MemFs::new(), status: HashMap::new(), user, admin, old_admin_user };
    let mut row = doc! { "_id": "u1" };
    let clone = row.clone();
    let dir = join(&[SRC, SyncType::AdminUser.folder()]);
    writer.process_item(SyncType::AdminUser, Model::Users, &dir, &mut row, "", &clone).await.expect("written");
    yaml_of(crate::sorting::sorted(&Bson::Document(row), None))
}

fn assert_holds_no_second_factor(yaml: &str) {
    assert!(!yaml.contains("mfa"), "{yaml}");
    assert!(!yaml.contains("totp"), "{yaml}");
    for secret in SECRETS {
        assert!(!yaml.contains(secret), "{yaml}");
    }
}

#[tokio::test]
async fn a_commit_never_writes_the_second_factor_of_the_admin() {
    let user = doc! { "_id": "u1", "name": "Admin", "settings": { "sandbox": {} }, "mfa": second_factor() };
    let yaml = written(user.clone(), user, None).await;
    assert!(yaml.contains("settings:"), "{yaml}");
    assert_holds_no_second_factor(&yaml);
}

#[tokio::test]
async fn the_commit_of_a_developer_does_not_write_the_second_factor_of_its_admin() {
    let developer = doc! { "_id": "u2", "userType": "DEVELOPER", "settings": {}, "mfa": second_factor() };
    let admin = doc! { "_id": "u1", "userType": "ADMIN", "settings": {}, "mfa": second_factor() };
    assert_holds_no_second_factor(&written(developer, admin, None).await);
}

/// A repository written before this rule holds the second factor : the commit which writes the user again takes it out.
#[tokio::test]
async fn a_commit_takes_the_second_factor_out_of_a_repository_which_holds_it() {
    let user = doc! { "_id": "u1", "settings": {} };
    let old = Bson::Document(doc! { "_id": "u1", "settings": {}, "mfa": second_factor() });
    assert_holds_no_second_factor(&written(user.clone(), user, Some(old)).await);
}

/// A branch which names a second factor (written before this rule, or by who wants to replace it) changes nothing : the
/// person keeps the one this server has.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_pull_never_takes_the_second_factor_from_a_branch() {
    let Some((app, _root)) = crate::testing::installation("git_second_factor_pull").await else { return };
    let person = crate::testing::person(&app, "ADMIN", "git_second_factor_pull@example.com", "the password").await;
    let id = bson::oid::ObjectId::parse_str(person.get_str("_id").expect("an id")).expect("an id");
    let users = app.meta.database().collection::<Document>(collection::USERS);
    let on_this_server = doc! { "totpEnabled": true, "totpSecret": "the secret of this server" };
    users.update_one(doc! { "_id": id }, doc! { "$set": { "mfa": on_this_server.clone() } }).await.expect("saved");
    let stored = async || lean_document(users.find_one(doc! { "_id": id }).await.expect("read").expect("there"));
    let user = stored().await;

    let mut fs = MemFs::new();
    let from_branch = doc! { "settings": { "sandbox": {} }, "mfa": { "totpEnabled": false, "totpSecret": "the secret of the branch" } };
    fs.write(&data_yaml(), yaml_of(Bson::Document(from_branch)));
    let mut reader = read::for_pull(&app, fs, &user, true);
    reader.read_kind(SyncType::AdminUser).await.expect("pulled");

    assert_eq!(stored().await.get_document("mfa").expect("kept"), &on_this_server);
}

/// What a sandbox may take of its server is part of the project : a commit writes it, the one of every runtime and its own of
/// each, and a pull saves what the branch says.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn what_a_sandbox_may_take_travels_with_the_project() {
    use crate::sandbox_resources::Said;

    let javascript = doc! {
        "runtime": "node", "resources": { "memoryMb": 2048 }, "runtimes": { "bun": { "resources": { "runners": 2 } } },
    };
    let sandbox = doc! {
        "resources": { "memoryMb": 1024, "processors": 1.5 }, "environments": { "javascript": javascript.clone() },
    };
    let user = doc! { "_id": "u1", "settings": { "sandbox": sandbox.clone() } };
    let yaml = written(user.clone(), user, None).await;

    let Some((app, _root)) = crate::testing::installation("git_resources_pull").await else { return };
    let person = crate::testing::person(&app, "ADMIN", "git_resources_pull@example.com", "the password").await;
    let id = bson::oid::ObjectId::parse_str(person.get_str("_id").expect("an id")).expect("an id");
    let users = app.meta.database().collection::<Document>(collection::USERS);
    let stored = async || lean_document(users.find_one(doc! { "_id": id }).await.expect("read").expect("there"));
    let user = stored().await;
    let mut fs = MemFs::new();
    fs.write(&data_yaml(), yaml);
    let mut reader = read::for_pull(&app, fs, &user, true);
    reader.read_kind(SyncType::AdminUser).await.expect("pulled");

    let pulled = stored().await;
    let pulled = pulled.get_document("settings").and_then(|settings| settings.get_document("sandbox")).expect("saved");
    assert_eq!(Said::read(pulled), Said::read(&sandbox), "{pulled}");
    let of = pulled.get_document("environments").and_then(|all| all.get_document("javascript")).expect("saved");
    assert_eq!(Said::read(of), Said::read(&javascript), "{of}");
    let bun = of.get_document("runtimes").and_then(|runtimes| runtimes.get_document("bun")).expect("saved");
    assert_eq!(Said::read(bun).written(), doc! { "runners": 2_i64 }, "{bun}");
}

/// What a local client receives of an account is written as a commit writes it : it holds no second factor either.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_files_a_local_client_receives_hold_no_second_factor() {
    let Some((app, _root)) = crate::testing::installation("git_second_factor_local").await else { return };
    let person = crate::testing::person(&app, "ADMIN", "git_second_factor_local@example.com", "the password").await;
    let id = bson::oid::ObjectId::parse_str(person.get_str("_id").expect("an id")).expect("an id");
    let users = app.meta.database().collection::<Document>(collection::USERS);
    users.update_one(doc! { "_id": id }, doc! { "$set": { "mfa": second_factor() } }).await.expect("saved");
    let user = lean_document(users.find_one(doc! { "_id": id }).await.expect("read").expect("there"));

    // What `local_client_data` sends a local client, but for the clone : every part of the account, from nothing.
    let mut writer = Writer {
        app: &app,
        fs: MemFs::new(),
        status: HashMap::new(),
        user: user.clone(),
        admin: user,
        old_admin_user: None,
    };
    let items = super::items_of(&[]);
    super::remove_previous(&mut writer, &items);
    super::write_parts(&mut writer, &items).await.expect("the files of the account");
    assert!(
        writer.fs.read_text(&data_yaml()).is_some(),
        "{:?}",
        writer.fs.walked().iter().map(|file| file.0).collect::<Vec<_>>()
    );
    for (path, content) in writer.fs.walked() {
        let text = String::from_utf8_lossy(content);
        for secret in SECRETS {
            assert!(!text.contains(secret), "{path} holds {secret}");
        }
    }
}
