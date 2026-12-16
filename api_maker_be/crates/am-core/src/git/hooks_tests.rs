//! The hooks of instances, databases, tables, APIs of tables and system APIs in a repository : a folder each
//! ([`super::hooks`]), read back into the rows of their places. The folders of rows of the repositories written before
//! are read the same, and a commit moves them without a change to see. What the local client and
//! the Git page do with them.
//!
//! The tests which save rows need a MongoDB and a Redis (`AM_TEST_MONGODB`, `AM_TEST_REDIS`, see
//! [`crate::testing::installation`]) : they do nothing without them.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use bson::oid::ObjectId;
use bson::{Bson, Document, doc};

use am_git::{Commit, Kind, Oid, Person};
use am_value::js::value::{is_truthy, to_text};

use super::hooks::{self, List};
use super::kinds::{REPO, SyncType, sub};
use super::memfs::{MemFs, join};
use super::read;
use super::write::{Writer, lean_document};
use crate::app::{App, collection};
use crate::sites::generic::{self, Call, Operation};
use crate::sites::models::Model;

/// The parts of hooks, with their models.
const PARTS: [(SyncType, Model); 5] = [
    (SyncType::InstanceHooks, Model::InstanceHooks),
    (SyncType::DatabaseHooks, Model::DatabaseHooks),
    (SyncType::CollectionHooks, Model::CollectionHooks),
    (SyncType::InstanceApiHooks, Model::InstanceApiHooks),
    (SyncType::SystemApiHooks, Model::SystemApiHooks),
];

/// A hook of TypeScript, with an id of its own : the ids are made in the order the hooks are, the oldest first.
fn hook(id: ObjectId, name: &str) -> Bson {
    let code = format!(
        "import * as T from 'types';\n\n// {name}\nasync function main(g: T.IAMGlobal) {{\n    g.shared.ran = true;\n}}\nmodule.exports = main;\n"
    );
    Bson::Document(doc! { "_id": id.to_hex(), "name": name, "hookCode": code, "isActive": true })
}

/// An installation with an account and the instance its hooks name. `None` without a database to test on.
async fn account(name: &str) -> Option<(Arc<App>, tempfile::TempDir, Document)> {
    let (app, root) = crate::testing::installation(name).await?;
    let person = crate::testing::person(&app, "ADMIN", &format!("{name}@example.com"), "the password").await;
    let id = ObjectId::parse_str(person.get_str("_id").expect("an id")).expect("an id");
    let users = app.meta.database().collection::<Document>(collection::USERS);
    let user = users.find_one(doc! { "_id": id }).await.expect("read").expect("there");
    let instance =
        doc! { "name": "mongodb", "type": "MONGO_DB", "user": id, "active": true, "guid": ObjectId::new().to_hex() };
    app.meta.database().collection::<Document>(collection::INSTANCES).insert_one(instance).await.expect("an instance");
    app.meta.cache().invalidate(collection::INSTANCES);
    Some((app, root, lean_document(user)))
}

/// A row saved the way the panel saves it.
async fn save(app: &Arc<App>, model: Model, user: &Document, mut body: Document) -> Document {
    body.insert("user", user.get("_id").cloned().unwrap_or(Bson::Null));
    let mut call = Call::new(model, Operation::Create);
    call.body = Bson::Document(body);
    let answer = generic::run(app, &mut call).await;
    assert!(answer.get("success").is_some_and(is_truthy), "the save of {model:?} : {answer}");
    answer.get_document("data").cloned().unwrap_or_default()
}

/// The rows of a model of the account, as `lean` reads them.
async fn rows_of(app: &Arc<App>, model: Model, user: &Document) -> Vec<Document> {
    let filter = doc! { "user": user.get("_id").cloned().unwrap_or(Bson::Null) };
    generic::find(app, model, &filter, None, None, None, None)
        .await
        .expect("read")
        .into_iter()
        .map(lean_document)
        .collect()
}

/// What a row of hooks is : its place, its guid, whether it is active, and its hooks without what a save makes of
/// their code (in a text of keys in order, a row by its place).
fn essence(model: Model, rows: &[Document]) -> BTreeMap<String, String> {
    rows.iter()
        .map(|row| {
            let mut kept = Document::new();
            for key in hooks::place_keys(model).iter().copied().chain(["guid", "active"]) {
                kept.insert(key, row.get(key).cloned().unwrap_or(Bson::Null));
            }
            for list in List::ALL {
                let of_list: Vec<Bson> = hooks::hooks_of(row, list)
                    .into_iter()
                    .map(|mut hook| {
                        hook.remove("hookCodeJS");
                        hook.remove("hookCodeMap");
                        Bson::Document(
                            crate::sorting::sorted(&Bson::Document(hook), None)
                                .as_document()
                                .cloned()
                                .unwrap_or_default(),
                        )
                    })
                    .collect();
                kept.insert(list.key(), of_list);
            }
            (hooks::place_of(model, row), crate::sorting::sorted(&Bson::Document(kept), None).to_string())
        })
        .collect()
}

/// A writer of the account into an empty tree.
fn writer<'a>(app: &'a Arc<App>, user: &Document) -> Writer<'a> {
    let mut writer = Writer {
        app,
        fs: MemFs::new(),
        status: HashMap::new(),
        user: user.clone(),
        admin: user.clone(),
        old_admin_user: None,
    };
    writer.fs.mkdir_all(REPO);
    writer
}

/// The files of the parts of hooks of a tree, by their paths in the repository.
fn files_of_hooks(fs: &MemFs) -> BTreeMap<String, String> {
    let prefix = format!("{REPO}/");
    fs.files()
        .iter()
        .filter_map(|(path, content)| {
            let inside = path.strip_prefix(&prefix)?;
            PARTS
                .iter()
                .any(|(kind, _)| inside.starts_with(&format!("src/{}/", kind.folder())))
                .then(|| (inside.to_owned(), String::from_utf8_lossy(content).into_owned()))
        })
        .collect()
}

/// A tree of files, `path → text` (from the root of the repository).
fn tree(files: &[(&str, &str)]) -> MemFs {
    let mut fs = MemFs::new();
    fs.mkdir_all(REPO);
    for (path, text) in files {
        fs.write(&join(&[REPO, path]), text.as_bytes().to_vec());
    }
    fs
}

/// Every part of hooks pulled from a tree, as a pull reads it.
async fn pull(app: &Arc<App>, user: &Document, fs: MemFs) -> Document {
    let mut reader = read::for_pull(app, fs, user, true);
    for (kind, _) in PARTS {
        reader.read_kind(kind).await.expect("the part is read");
    }
    reader.errors
}

/// The hooks of every part of an account, the rows of each part by their places.
async fn hooks_of_account(app: &Arc<App>, user: &Document) -> Vec<BTreeMap<String, String>> {
    let mut out = Vec::new();
    for (_, model) in PARTS {
        out.push(essence(model, &rows_of(app, model, user).await));
    }
    out
}

#[tokio::test]
async fn every_kind_of_hook_is_a_folder_of_its_own_and_comes_back_into_its_row() {
    let Some((app, _root, user)) = account("git_hooks_every_kind").await else { return };
    let ids: Vec<ObjectId> = (0..10).map(|_| ObjectId::new()).collect();
    let javascript = Bson::Document(doc! {
        "_id": ids[9].to_hex(), "name": "Normalise", "hookCode": "module.exports = async g => null;\n",
        "isActive": false, "codeLanguage": "javascript", "groupNames": ["shop_app"],
    });
    let table =
        |name: &str| doc! { "instanceName": "mongodb", "databaseName": "shop", "collectionName": name, "active": true };
    let mut customers = table("customers");
    customers.insert("preHooks", vec![hook(ids[0], "Check access"), hook(ids[1], "Row scope - customers")]);
    customers.insert("postHooks", vec![hook(ids[2], "Mask phones")]);
    let mut orders = table("orders");
    orders.insert("preHooks", vec![hook(ids[3], "Check access")]);
    orders.insert("postHooks", vec![hook(ids[4], "Check access")]);
    let mut empty = table("nothing");
    empty.insert("preHooks", Vec::<Bson>::new());
    for (model, body) in [
        (
            Model::InstanceHooks,
            doc! { "instanceName": "mongodb", "active": true, "preHooks": [hook(ids[5], "Check access")], "postHooks": [hook(ids[6], "Audit")] },
        ),
        (
            Model::DatabaseHooks,
            doc! { "instanceName": "mongodb", "databaseName": "shop", "active": true, "preHooks": [hook(ids[7], "Check access")] },
        ),
        (Model::CollectionHooks, customers),
        (Model::CollectionHooks, orders),
        (Model::CollectionHooks, empty),
        (
            Model::InstanceApiHooks,
            doc! { "instanceName": "mongodb", "databaseName": "shop", "collectionName": "customers", "apiId": "GEN_GET_ALL", "active": true, "preHooks": [hook(ids[8], "Only mine")] },
        ),
        (Model::SystemApiHooks, doc! { "apiId": "GET_TOKEN", "active": true, "preHooks": [javascript] }),
    ] {
        save(&app, model, &user, body).await;
    }
    let before = hooks_of_account(&app, &user).await;

    // Written : a folder per hook, named by the hook, the code in the language of the hook next to its YAML.
    let mut written = writer(&app, &user);
    for (kind, _) in PARTS {
        written.write_kind(kind, None).await.expect("written");
    }
    let files = files_of_hooks(&written.fs);
    let paths: Vec<&str> = files.keys().map(String::as_str).collect();
    assert_eq!(
        paths,
        [
            "src/collection_hooks/Check_access--orders--2/Check_access--orders--2.ts",
            "src/collection_hooks/Check_access--orders--2/Check_access--orders--2.yaml",
            "src/collection_hooks/Check_access--orders/Check_access--orders.ts",
            "src/collection_hooks/Check_access--orders/Check_access--orders.yaml",
            "src/collection_hooks/Check_access/Check_access.ts",
            "src/collection_hooks/Check_access/Check_access.yaml",
            "src/collection_hooks/Mask_phones/Mask_phones.ts",
            "src/collection_hooks/Mask_phones/Mask_phones.yaml",
            "src/collection_hooks/Row_scope-customers/Row_scope-customers.ts",
            "src/collection_hooks/Row_scope-customers/Row_scope-customers.yaml",
            "src/database_hooks/Check_access/Check_access.ts",
            "src/database_hooks/Check_access/Check_access.yaml",
            "src/instance_api_hooks/Only_mine/Only_mine.ts",
            "src/instance_api_hooks/Only_mine/Only_mine.yaml",
            "src/instance_hooks/Audit/Audit.ts",
            "src/instance_hooks/Audit/Audit.yaml",
            "src/instance_hooks/Check_access/Check_access.ts",
            "src/instance_hooks/Check_access/Check_access.yaml",
            "src/system_api_hooks/Normalise/Normalise.ts",
            "src/system_api_hooks/Normalise/Normalise.yaml",
        ],
        "a folder per hook, the oldest hook of a name keeps it, then its table tells it apart, then a number; a row without hooks has none"
    );
    // The YAML of a hook says its row (the place, the guid), its list and where it is there; the code is a file.
    let yaml =
        |path: &str| am_value::yaml_parse::parse_or_empty(&files[path]).as_document().cloned().expect("an object");
    let post = yaml("src/collection_hooks/Check_access--orders--2/Check_access--orders--2.yaml");
    let orders_row = rows_of(&app, Model::CollectionHooks, &user)
        .await
        .into_iter()
        .find(|row| row.get_str("collectionName").ok() == Some("orders"))
        .expect("the hooks of orders");
    assert_eq!(
        post,
        doc! {
            "_id": ids[4].to_hex(), "active": true, "collectionName": "orders", "databaseName": "shop",
            "guid": orders_row.get_str("guid").expect("a guid"), "hookType": "post", "instanceName": "mongodb", "isActive": true,
            "name": "Check access", "order": 1, "runOnNativeProcess": false,
        }
    );
    let system = yaml("src/system_api_hooks/Normalise/Normalise.yaml");
    assert_eq!(
        (system.get_str("apiId").ok(), system.get_str("codeLanguage").ok(), system.get_bool("isActive").ok()),
        (Some("GET_TOKEN"), Some("javascript"), Some(false))
    );
    assert_eq!(system.get_array("groupNames").ok(), Some(&vec![Bson::from("shop_app")]));
    // (Code is kept trimmed.)
    assert_eq!(files["src/system_api_hooks/Normalise/Normalise.ts"], "module.exports = async g => null;");
    assert!(
        files["src/collection_hooks/Row_scope-customers/Row_scope-customers.ts"].contains("// Row scope - customers")
    );
    assert!(files.keys().all(|path| !path.contains("/pre-hooks/") && !path.contains("/post-hooks/")));
    // What the Git page is told of each file : the row, the hook and its list.
    let status = &written.status["/repo/src/collection_hooks/Mask_phones/Mask_phones.yaml"];
    assert_eq!(
        (
            status.get_str("gitSyncTypeMain").ok(),
            status.get_str("gitSyncSub1").ok(),
            status.get("itemObjectIdSub1").map(to_text),
            status.get_str("hookList").ok()
        ),
        (Some("Collection hooks"), Some(sub::CONFIG_MAIN_YAML), Some(ids[2].to_hex()), Some("postHooks"))
    );
    let status = &written.status["/repo/src/collection_hooks/Mask_phones/Mask_phones.ts"];
    assert_eq!(status.get_str("gitSyncSub1").ok(), Some(sub::POST_HOOKS));

    // One row written alone (the local client is sent the files of a row which was saved) : its hooks have the folders
    // they have among all of them.
    let mut alone = writer(&app, &user);
    let by_id = doc! { "_id": orders_row.get("_id").cloned().expect("an id") };
    alone.write_kind(SyncType::CollectionHooks, Some(by_id)).await.expect("written");
    let only: Vec<String> = files_of_hooks(&alone.fs).into_keys().collect();
    assert_eq!(
        only,
        [
            "src/collection_hooks/Check_access--orders--2/Check_access--orders--2.ts",
            "src/collection_hooks/Check_access--orders--2/Check_access--orders--2.yaml",
            "src/collection_hooks/Check_access--orders/Check_access--orders.ts",
            "src/collection_hooks/Check_access--orders/Check_access--orders.yaml",
        ]
    );

    // Pulled : every row is what it was, its hooks with their ids, in their order. The row without hooks is gone.
    let errors = pull(&app, &user, written.fs.clone()).await;
    assert!(errors.is_empty(), "{errors:?}");
    let after = hooks_of_account(&app, &user).await;
    let mut expected = before.clone();
    expected[2].retain(|place, _| !place.ends_with("\u{0}nothing"));
    assert_eq!(after, expected);
    // And written again : the same files.
    let mut again = writer(&app, &user);
    for (kind, _) in PARTS {
        again.write_kind(kind, None).await.expect("written");
    }
    assert_eq!(files_of_hooks(&again.fs), files);
    crate::testing::drop_database(&app).await;
}

/// Code of a hook as a repository written before kept it : TypeScript, `.ts`.
const OLD_CODE: &str = "import * as T from 'types';\n\nasync function main(g: T.IAMGlobal) {\n    g.req.body.checked = true;\n}\nmodule.exports = main;";

/// A branch written before : the parts in the folders of their names, a folder per row of hooks named by its guid (by its place before July 2026), the hooks of
/// a row in `pre-hooks/<name>.ts` and `post-hooks/<name>.ts` with their names as they are; a row without hooks.
fn branch_written_before() -> Vec<(&'static str, String)> {
    let code = |name: &str| OLD_CODE.replace("checked", &name.replace(' ', "_"));
    vec![
        (
            "src/Collection hooks/01KVQBTY206GM0B403ZD47KC59/01KVQBTY206GM0B403ZD47KC59.yaml",
            "active: true\ncollectionName: products\ndatabaseName: shop\nguid: 01KVQBTY206GM0B403ZD47KC59\ninstanceName: mongodb\npostHooks: []\npreHooks:\n  - _id: 6a39057e8e907bb90f6971e7\n    isActive: true\n    name: Gate Operators\n    runOnNativeProcess: null\n  - _id: de2eed3490978cc725c57edc\n    isActive: true\n    name: Preserve Slug On Update\n    runOnNativeProcess: null\n".to_owned(),
        ),
        ("src/Collection hooks/01KVQBTY206GM0B403ZD47KC59/pre-hooks/Gate Operators.ts", code("Gate Operators")),
        ("src/Collection hooks/01KVQBTY206GM0B403ZD47KC59/pre-hooks/Preserve Slug On Update.ts", code("Preserve Slug")),
        (
            "src/Database hooks/mongodb -- shop/mongodb -- shop.yaml",
            "active: true\ndatabaseName: shop\nguid: 01M23A1BCDEFGHJKMNPQRSTVWX\ninstanceName: mongodb\npostHooks:\n  - _id: 6a39057e8e907bb90f697201\n    isActive: true\n    name: writeTimeline\n  - _id: 6a39057e8e907bb90f697202\n    isActive: false\n    name: stripHiddenFields\npreHooks:\n  - _id: 6a39057e8e907bb90f697200\n    isActive: true\n    name: Set User Info In Query\n".to_owned(),
        ),
        ("src/Database hooks/mongodb -- shop/pre-hooks/Set User Info In Query.ts", code("Set User Info")),
        ("src/Database hooks/mongodb -- shop/post-hooks/writeTimeline.ts", code("writeTimeline")),
        ("src/Database hooks/mongodb -- shop/post-hooks/stripHiddenFields.ts", code("stripHiddenFields")),
        (
            "src/Instance API hooks/01K9PQ0DBQRWPPDD2F22WGR0WD/01K9PQ0DBQRWPPDD2F22WGR0WD.yaml",
            "active: true\napiId: SCHEMA_POST_QUERY\ncollectionName: gb_profiles\ndatabaseName: shop\nguid: 01K9PQ0DBQRWPPDD2F22WGR0WD\ninstanceName: mongodb\npostHooks: []\npreHooks: []\n".to_owned(),
        ),
        (
            "src/Instance API hooks/01KY75TK4E02R2Q35NNG19P18G/01KY75TK4E02R2Q35NNG19P18G.yaml",
            "active: true\napiId: GEN_POST_BULK_INSERT\ncollectionName: users\ndatabaseName: shop\nguid: 01KY75TK4E02R2Q35NNG19P18G\ninstanceName: mongodb\npostHooks:\n  - _id: 6a39057e8e907bb90f697300\n    isActive: true\n    name: welcomeMail\npreHooks: []\n".to_owned(),
        ),
        ("src/Instance API hooks/01KY75TK4E02R2Q35NNG19P18G/post-hooks/welcomeMail.ts", code("welcomeMail")),
        (
            "src/System API hooks/GET_TOKEN/GET_TOKEN.yaml",
            "active: true\napiId: GET_TOKEN\nguid: 01K9PQ0DC00000000000000000\npostHooks: []\npreHooks:\n  - _id: 6a39057e8e907bb90f697400\n    isActive: true\n    name: Check user\n".to_owned(),
        ),
        ("src/System API hooks/GET_TOKEN/pre-hooks/Check user.ts", code("Check user")),
    ]
}

/// A branch with these files, cloned : a commit of them, the tree of the commit checked out.
fn branch(files: &[(&str, String)]) -> super::clone::Clone {
    let mut repo = am_git::Repo::new();
    let blobs: BTreeMap<String, Oid> = files
        .iter()
        .map(|(path, text)| ((*path).to_owned(), repo.write(Kind::Blob, text.as_bytes().to_vec())))
        .collect();
    let tree = repo.write_tree_of_files(&blobs, &|_| None);
    let person = Person { name: "v3".to_owned(), email: "v3@example.com".to_owned(), timestamp: 0, offset_minutes: 0 };
    let commit =
        Commit { tree, parents: Vec::new(), author: person.clone(), committer: person, message: "v3\n".to_owned() };
    repo.head = Some(repo.write(Kind::Commit, commit.write()));
    let fs = tree_of(files);
    super::clone::Clone { remote: am_git::remote::Remote::of("https://example.com/x.git"), repo, fs }
}

/// A tree of files, `path → text`.
fn tree_of(files: &[(&str, String)]) -> MemFs {
    let borrowed: Vec<(&str, &str)> = files.iter().map(|(path, text)| (*path, text.as_str())).collect();
    tree(&borrowed)
}

/// The hooks of a row of the account, by the names of the hooks : `(list, name, isActive, code)`.
fn hooks_in(row: &Document) -> Vec<(List, String, bool, String)> {
    List::ALL
        .iter()
        .flat_map(|list| {
            hooks::hooks_of(row, *list).into_iter().map(move |hook| {
                (
                    *list,
                    hook.get_str("name").unwrap_or_default().to_owned(),
                    hook.get_bool("isActive").unwrap_or_default(),
                    hook.get_str("hookCode").unwrap_or_default().to_owned(),
                )
            })
        })
        .collect()
}

/// The changes `git status` would show of the parts of hooks : `(state, path)`.
fn changes(staged: &super::status::Staged) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = staged
        .changed
        .iter()
        .map(|change| {
            (
                change.get_str("gitStatus").unwrap_or_default().to_owned(),
                change.get_str("filePathOriginal").unwrap_or_default().to_owned(),
            )
        })
        .collect();
    out.sort();
    out
}

#[tokio::test]
async fn the_hooks_of_a_branch_written_before_are_pulled_and_move_to_folders_of_their_own() {
    let Some((app, _root, user)) = account("git_hooks_written_before").await else { return };
    let files = branch_written_before();
    let errors = pull(&app, &user, tree_of(&files)).await;
    assert!(errors.is_empty(), "{errors:?}");

    // Every row of the branch, its hooks in their lists and their order, with their code, ids and guids.
    let code = |name: &str| OLD_CODE.replace("checked", &name.replace(' ', "_"));
    let products = rows_of(&app, Model::CollectionHooks, &user).await;
    assert_eq!(products.len(), 1);
    assert_eq!(
        (products[0].get_str("guid").ok(), products[0].get_str("collectionName").ok()),
        (Some("01KVQBTY206GM0B403ZD47KC59"), Some("products"))
    );
    assert_eq!(
        hooks_in(&products[0]),
        [
            (List::Pre, "Gate Operators".to_owned(), true, code("Gate Operators")),
            (List::Pre, "Preserve Slug On Update".to_owned(), true, code("Preserve Slug")),
        ]
    );
    let ids: Vec<String> = hooks::hooks_of(&products[0], List::Pre).iter().map(hooks::id_of).collect();
    assert_eq!(ids, ["6a39057e8e907bb90f6971e7", "de2eed3490978cc725c57edc"], "the ids of the hooks stay");
    let database = rows_of(&app, Model::DatabaseHooks, &user).await;
    assert_eq!(
        hooks_in(&database[0]),
        [
            (List::Pre, "Set User Info In Query".to_owned(), true, code("Set User Info")),
            (List::Post, "writeTimeline".to_owned(), true, code("writeTimeline")),
            (List::Post, "stripHiddenFields".to_owned(), false, code("stripHiddenFields")),
        ],
        "a folder named by the place of the row (before July 2026)"
    );
    let api_hooks = rows_of(&app, Model::InstanceApiHooks, &user).await;
    assert_eq!(api_hooks.len(), 2, "the row without hooks too");
    let system = rows_of(&app, Model::SystemApiHooks, &user).await;
    assert_eq!(hooks_in(&system[0]), [(List::Pre, "Check user".to_owned(), true, code("Check user"))]);

    // A commit writes every hook into a folder of its own, its code as it was.
    let mut written = writer(&app, &user);
    for (kind, _) in PARTS {
        written.write_kind(kind, None).await.expect("written");
    }
    let now = files_of_hooks(&written.fs);
    for (path, name) in [
        ("src/collection_hooks/Gate_Operators/Gate_Operators.ts", "Gate Operators"),
        ("src/collection_hooks/Preserve_Slug_On_Update/Preserve_Slug_On_Update.ts", "Preserve Slug"),
        ("src/database_hooks/Set_User_Info_In_Query/Set_User_Info_In_Query.ts", "Set User Info"),
        ("src/database_hooks/writeTimeline/writeTimeline.ts", "writeTimeline"),
        ("src/database_hooks/stripHiddenFields/stripHiddenFields.ts", "stripHiddenFields"),
        ("src/instance_api_hooks/welcomeMail/welcomeMail.ts", "welcomeMail"),
        ("src/system_api_hooks/Check_user/Check_user.ts", "Check user"),
    ] {
        assert_eq!(now.get(path), Some(&code(name)), "{path}");
    }
    assert_eq!(now.len(), 14, "a code and a YAML for each of the 7 hooks : {:?}", now.keys().collect::<Vec<_>>());

    // The status of the account against the branch : no file of a hook is added or deleted, they moved. What a save
    // of today adds to a hook (a value a hook written before did not keep) is a change of its YAML, shown with
    // the YAML it was.
    let mut cloned = branch(&files);
    let staged = super::status::stage(&mut written, &mut cloned).expect("staged");
    let seen = changes(&staged);
    assert!(seen.iter().all(|(state, path)| state == super::status::MODIFIED && path.ends_with(".yaml")), "{seen:?}");
    for change in &staged.changed {
        let full = format!("{REPO}/{}", change.get_str("filePathOriginal").unwrap_or_default());
        let old = written.status.get(&full).and_then(|status| status.get_str("oldContent").ok()).unwrap_or_default();
        assert!(
            old.contains("hookType:") && !old.contains("preHooks"),
            "compared with the YAML of the hook as it was : {old}"
        );
    }
    let tree: Vec<&str> = staged.files.keys().map(String::as_str).collect();
    assert!(tree.iter().all(|path| !path.contains(" hooks/")), "nothing stays where it was : {tree:?}");
    assert_eq!(tree.len(), 14);
    crate::testing::drop_database(&app).await;
}

#[tokio::test]
async fn the_hooks_of_a_branch_written_before_only_move_nothing_changes() {
    let Some((app, _root, user)) = account("git_hooks_written_before").await else { return };
    // API Maker 4 before the hooks had folders of their own : a folder per row, by its guid, the files of the hooks
    // named as folders take names.
    let files: Vec<(&str, String)> = vec![
        (
            "src/collection_hooks/01M22YHMF82XT2WPDTABNTR9W2/01M22YHMF82XT2WPDTABNTR9W2.yaml",
            "active: true\ncollectionName: salaries\ndatabaseName: shop\nguid: 01M22YHMF82XT2WPDTABNTR9W2\ninstanceName: mongodb\npostHooks:\n  - _id: 6a39057e8e907bb90f697502\n    isActive: true\n    name: Mask amounts\n    runOnNativeProcess: false\npreHooks:\n  - _id: 6a39057e8e907bb90f697501\n    isActive: true\n    name: compute Final Salary\n    runOnNativeProcess: false\n".to_owned(),
        ),
        ("src/collection_hooks/01M22YHMF82XT2WPDTABNTR9W2/pre-hooks/compute_Final_Salary.ts", OLD_CODE.to_owned()),
        ("src/collection_hooks/01M22YHMF82XT2WPDTABNTR9W2/post-hooks/Mask_amounts.ts", OLD_CODE.replace("checked", "masked")),
    ];
    let errors = pull(&app, &user, tree_of(&files)).await;
    assert!(errors.is_empty(), "{errors:?}");
    let mut written = writer(&app, &user);
    for (kind, _) in PARTS {
        written.write_kind(kind, None).await.expect("written");
    }
    let mut cloned = branch(&files);
    let staged = super::status::stage(&mut written, &mut cloned).expect("staged");
    assert_eq!(changes(&staged), Vec::<(String, String)>::new(), "the hooks only moved");
    // The next commit has them where they are today.
    let tree: Vec<&str> = staged.files.keys().map(String::as_str).collect();
    assert_eq!(
        tree,
        [
            "src/collection_hooks/Mask_amounts/Mask_amounts.ts",
            "src/collection_hooks/Mask_amounts/Mask_amounts.yaml",
            "src/collection_hooks/compute_Final_Salary/compute_Final_Salary.ts",
            "src/collection_hooks/compute_Final_Salary/compute_Final_Salary.yaml",
        ]
    );
    // A hook changed since : its YAML is a change, compared with what the branch had of it.
    let rows = rows_of(&app, Model::CollectionHooks, &user).await;
    let mut row = rows[0].clone();
    if let Ok(post) = row.get_array_mut("postHooks")
        && let Some(Bson::Document(hook)) = post.get_mut(0)
    {
        hook.insert("isActive", false);
    }
    let mut call = Call::new(Model::CollectionHooks, Operation::Change);
    call.id = Some(hooks::id_of(&row));
    call.body = Bson::Document(row);
    let answer = generic::run(&app, &mut call).await;
    assert!(answer.get("success").is_some_and(is_truthy), "{answer}");
    let mut written = writer(&app, &user);
    written.write_kind(SyncType::CollectionHooks, None).await.expect("written");
    let mut staged = super::status::stage(&mut written, &mut branch(&files)).expect("staged");
    assert_eq!(
        changes(&staged),
        [(super::status::MODIFIED.to_owned(), "src/collection_hooks/Mask_amounts/Mask_amounts.yaml".to_owned())]
    );
    let status = &written.status["/repo/src/collection_hooks/Mask_amounts/Mask_amounts.yaml"];
    let old = status.get_str("oldContent").unwrap_or_default();
    assert!(old.contains("isActive: true"), "{status}");
    // A commit which leaves the change out (the Git page commits the changes picked) moves the hook with what it was.
    staged.keep_only(&std::collections::BTreeSet::new());
    assert!(staged.changed.is_empty());
    assert_eq!(
        staged.files.get("src/collection_hooks/Mask_amounts/Mask_amounts.yaml"),
        Some(&Oid::of("blob", old.as_bytes()))
    );
    assert!(
        staged.files.keys().all(|path| !path.contains("/01M22YHMF82XT2WPDTABNTR9W2/")),
        "{:?}",
        staged.files.keys()
    );
    crate::testing::drop_database(&app).await;
}

/// The hooks of the table `customers` : two before its APIs, one after them.
async fn hooks_of_customers(app: &Arc<App>, user: &Document) -> Vec<ObjectId> {
    let ids: Vec<ObjectId> = (0..3).map(|_| ObjectId::new()).collect();
    let body = doc! {
        "instanceName": "mongodb", "databaseName": "shop", "collectionName": "customers", "active": true,
        "preHooks": [hook(ids[0], "Row scope - customers"), hook(ids[1], "Check access")],
        "postHooks": [hook(ids[2], "Mask phones")],
    };
    save(app, Model::CollectionHooks, user, body).await;
    ids
}

/// The one row of hooks of `customers`.
async fn customers(app: &Arc<App>, user: &Document) -> Option<Document> {
    rows_of(app, Model::CollectionHooks, user)
        .await
        .into_iter()
        .find(|row| row.get_str("collectionName").ok() == Some("customers"))
}

/// The files of a folder of hooks as the local client sends them.
fn sent_of(files: &[(String, String)]) -> Document {
    files
        .iter()
        .map(|(path, text)| {
            (
                format!("{REPO}/{path}"),
                Bson::Document(doc! { "encoding": "base64", "content": am_value::base64::encode(text.as_bytes()) }),
            )
        })
        .collect()
}

/// The errors the local client is told of a change it sent.
fn errors_of(applied: &super::local::Applied) -> Vec<Bson> {
    applied.message.as_ref().and_then(|message| message.get_array("errors").ok()).cloned().unwrap_or_default()
}

#[tokio::test]
async fn the_local_client_changes_adds_and_deletes_one_hook_of_a_row() {
    let Some((app, _root, user)) = account("git_hooks_local_client").await else { return };
    let ids = hooks_of_customers(&app, &user).await;
    let id_of_row = hooks::id_of(&customers(&app, &user).await.expect("the row"));
    let mut written = writer(&app, &user);
    written.write_kind(SyncType::CollectionHooks, None).await.expect("written");
    let files = files_of_hooks(&written.fs);
    let folder = |name: &str| -> Vec<(String, String)> {
        files
            .iter()
            .filter(|(path, _)| path.starts_with(&format!("src/collection_hooks/{name}/")))
            .map(|(path, text)| (path.clone(), text.clone()))
            .collect()
    };

    // The code of one hook changed on the disk : the local client sends its folder only. The other hooks of the row
    // stay as they are.
    let mut changed = folder("Mask_phones");
    for (path, text) in &mut changed {
        if path.ends_with(".ts") {
            *text = text.replace("g.shared.ran = true;", "g.shared.masked = true;");
        }
    }
    let asked =
        doc! { "category": "collection_hooks", "folderChangedOnLocalSystem": sent_of(&changed), "requestId": "r1" };
    let applied = super::local::save_folders(&app, &user, &asked).await;
    assert!(errors_of(&applied).is_empty(), "{:?}", applied.message);
    assert!(!applied.everything, "nothing moved");
    let row = customers(&app, &user).await.expect("the row");
    assert_eq!(hooks::id_of(&row), id_of_row, "the same row");
    let names: Vec<(List, String)> = hooks_in(&row).into_iter().map(|(list, name, _, _)| (list, name)).collect();
    assert_eq!(
        names,
        [
            (List::Pre, "Row scope - customers".to_owned()),
            (List::Pre, "Check access".to_owned()),
            (List::Post, "Mask phones".to_owned())
        ]
    );
    assert!(hooks_in(&row)[2].3.contains("g.shared.masked = true;"));
    let kept_ids: Vec<String> =
        List::ALL.iter().flat_map(|list| hooks::hooks_of(&row, *list)).map(|hook| hooks::id_of(&hook)).collect();
    assert_eq!(kept_ids, ids.iter().map(|id| id.to_hex()).collect::<Vec<_>>());

    // A hook renamed on the disk : the local client gets every file again, its folder moves.
    let mut renamed = folder("Check_access");
    for (path, text) in &mut renamed {
        if path.ends_with(".yaml") {
            *text = text.replace("name: Check access", "name: Check access of a person");
        }
    }
    let asked =
        doc! { "category": "collection_hooks", "folderChangedOnLocalSystem": sent_of(&renamed), "requestId": "r2" };
    let applied = super::local::save_folders(&app, &user, &asked).await;
    assert!(errors_of(&applied).is_empty(), "{:?}", applied.message);
    assert!(applied.everything, "a hook renamed : its folder moved");
    let row = customers(&app, &user).await.expect("the row");
    assert_eq!(hooks_in(&row)[1].1, "Check access of a person");

    // A hook made on the disk, without an id and a guid : it goes into the row of its place, where its order says.
    let made = vec![
        (
            "src/collection_hooks/Audit_it/Audit_it.yaml".to_owned(),
            "collectionName: customers\ndatabaseName: shop\nhookType: pre\ninstanceName: mongodb\nisActive: true\nname: Audit it\norder: 1\n".to_owned(),
        ),
        ("src/collection_hooks/Audit_it/Audit_it.ts".to_owned(), OLD_CODE.to_owned()),
    ];
    let asked =
        doc! { "category": "collection_hooks", "folderChangedOnLocalSystem": sent_of(&made), "requestId": "r3" };
    let applied = super::local::save_folders(&app, &user, &asked).await;
    assert!(errors_of(&applied).is_empty(), "{:?}", applied.message);
    let row = customers(&app, &user).await.expect("the row");
    let names: Vec<String> = hooks_in(&row).into_iter().map(|(_, name, _, _)| name).collect();
    assert_eq!(names, ["Audit it", "Row scope - customers", "Check access of a person", "Mask phones"]);

    // A folder deleted on the disk : its hook goes, the others stay.
    let deleted = |folders: &[&str], request: &str| {
        let folders: Vec<Bson> =
            folders.iter().map(|name| Bson::String(format!("{REPO}/src/collection_hooks/{name}"))).collect();
        doc! { "category": "collection_hooks", "deletedFolders": folders, "requestId": request }
    };
    let applied = super::local::delete_folders(&app, &user, &deleted(&["Mask_phones"], "r4")).await;
    assert!(errors_of(&applied).is_empty(), "{:?}", applied.message);
    assert!(applied.everything);
    let row = customers(&app, &user).await.expect("the row");
    let names: Vec<String> = hooks_in(&row).into_iter().map(|(_, name, _, _)| name).collect();
    assert_eq!(names, ["Audit it", "Row scope - customers", "Check access of a person"]);
    // The last hooks go, and their row with them. A folder nothing names is deleted already.
    let applied = super::local::delete_folders(
        &app,
        &user,
        &deleted(&["Audit_it", "Row_scope-customers", "check_ACCESS_of_a_person", "Gone_since"], "r5"),
    )
    .await;
    assert!(errors_of(&applied).is_empty(), "{:?}", applied.message);
    assert!(customers(&app, &user).await.is_none(), "the row went with its last hook");

    // The folder of a row of a repository written before (its guid) takes the whole row away, as before.
    hooks_of_customers(&app, &user).await;
    let guid = customers(&app, &user).await.expect("the row").get_str("guid").expect("a guid").to_owned();
    let applied = super::local::delete_folders(&app, &user, &deleted(&[&guid], "r6")).await;
    assert!(errors_of(&applied).is_empty(), "{:?}", applied.message);
    assert!(customers(&app, &user).await.is_none());
    crate::testing::drop_database(&app).await;
}

/// What the Git page shows of the parts of hooks against a branch : the changes with what they were written from,
/// as `getGitStatusApi` fills them.
async fn page_status(app: &Arc<App>, user: &Document, of_branch: &[(&str, String)]) -> Vec<Document> {
    let mut written = writer(app, user);
    for (kind, _) in PARTS {
        written.write_kind(kind, None).await.expect("written");
    }
    let mut cloned = branch(of_branch);
    let staged = super::status::stage(&mut written, &mut cloned).expect("staged");
    staged
        .changed
        .into_iter()
        .map(|mut status| {
            let original = status.get_str("filePathOriginal").unwrap_or_default().to_owned();
            let full = format!("{REPO}/{original}");
            let mut more = written.status.get(&full).cloned().unwrap_or_default();
            if !more.contains_key("oldContent")
                && let Some((_, text)) = of_branch.iter().find(|(path, _)| *path == original)
            {
                more.insert("oldContent", text.clone());
            }
            if !more.contains_key("newContent")
                && let Some(text) = written.fs.read_text(&full)
            {
                more.insert("newContent", text);
            }
            for (key, value) in more {
                status.insert(key, value);
            }
            status.insert("monacoLanguage", super::kinds::editor_language(&original));
            let supported = super::status::revert_supported(&status);
            status.insert("isRevertSupported", supported);
            status
        })
        .collect()
}

#[tokio::test]
async fn the_git_page_takes_the_change_of_one_hook_back() {
    let Some((app, _root, user)) = account("git_hooks_revert").await else { return };
    let ids = hooks_of_customers(&app, &user).await;
    let mut written = writer(&app, &user);
    written.write_kind(SyncType::CollectionHooks, None).await.expect("written");
    let of_branch: Vec<(String, String)> = files_of_hooks(&written.fs).into_iter().collect();
    let of_branch: Vec<(&str, String)> = of_branch.iter().map(|(path, text)| (path.as_str(), text.clone())).collect();
    let pushed = essence(Model::CollectionHooks, &rows_of(&app, Model::CollectionHooks, &user).await);

    // Behind the back of the branch : a hook switched off, one taken away, one added.
    let mut row = customers(&app, &user).await.expect("the row");
    let added = ObjectId::new();
    let mut first = hooks::hooks_of(&row, List::Pre)[0].clone();
    first.insert("isActive", false);
    row.insert("preHooks", vec![Bson::Document(first), hook(added, "Added by mistake")]);
    let mut call = Call::new(Model::CollectionHooks, Operation::Change);
    call.id = Some(hooks::id_of(&row));
    call.body = Bson::Document(row);
    assert!(generic::run(&app, &mut call).await.get("success").is_some_and(is_truthy));

    let statuses = page_status(&app, &user, &of_branch).await;
    let mut seen: Vec<(String, String, bool)> = statuses
        .iter()
        .map(|status| {
            (
                status.get_str("gitStatus").unwrap_or_default().to_owned(),
                status.get_str("filePathOriginal").unwrap_or_default().to_owned(),
                status.get_bool("isRevertSupported").unwrap_or_default(),
            )
        })
        .collect();
    seen.sort();
    let path = |folder: &str, end: &str| format!("src/collection_hooks/{folder}/{folder}{end}");
    assert_eq!(
        seen,
        [
            (super::status::ADDED.to_owned(), path("Added_by_mistake", ".ts"), false),
            (super::status::ADDED.to_owned(), path("Added_by_mistake", ".yaml"), true),
            (super::status::DELETED.to_owned(), path("Check_access", ".ts"), false),
            (super::status::DELETED.to_owned(), path("Check_access", ".yaml"), true),
            (super::status::MODIFIED.to_owned(), path("Row_scope-customers", ".yaml"), true),
        ]
    );
    let taken_back: Vec<Document> =
        statuses.into_iter().filter(|status| status.get_bool("isRevertSupported").unwrap_or_default()).collect();
    super::revert::revert(&app, &user, &user, taken_back, Some(tree_of(&of_branch))).await.expect("taken back");
    // The row is what the branch has again : the hook switched on, the one taken away back at its place, the added one
    // gone. The ids of the hooks are the ones of the branch.
    assert_eq!(essence(Model::CollectionHooks, &rows_of(&app, Model::CollectionHooks, &user).await), pushed);
    let row = customers(&app, &user).await.expect("the row");
    let kept_ids: Vec<String> =
        List::ALL.iter().flat_map(|list| hooks::hooks_of(&row, *list)).map(|hook| hooks::id_of(&hook)).collect();
    assert_eq!(kept_ids, ids.iter().map(|id| id.to_hex()).collect::<Vec<_>>());

    // A branch written before has the hooks in the folder of their row : a hook which the page would see added (the
    // YAML of its folder is not in the branch) is the one the branch has, and stays.
    let guid = row.get_str("guid").expect("a guid").to_owned();
    let mut yaml = format!(
        "active: true\ncollectionName: customers\ndatabaseName: shop\nguid: {guid}\ninstanceName: mongodb\npostHooks:\n  - _id: {}\n    isActive: true\n    name: Mask phones\npreHooks:\n",
        ids[2].to_hex()
    );
    for (id, name) in [(ids[0], "Row scope - customers"), (ids[1], "Check access")] {
        yaml.push_str(&format!("  - _id: {}\n    isActive: true\n    name: {name}\n", id.to_hex()));
    }
    let code = hooks::hooks_of(&row, List::Pre)[0].get_str("hookCode").unwrap_or_default().to_owned();
    let before = [
        (format!("src/collection_hooks/{guid}/{guid}.yaml"), yaml),
        (format!("src/collection_hooks/{guid}/pre-hooks/Row_scope-customers.ts"), code),
    ];
    let before: Vec<(&str, String)> = before.iter().map(|(path, text)| (path.as_str(), text.clone())).collect();
    let added_by_the_page = doc! {
        "filePath": "collection_hooks/Row_scope-customers/Row_scope-customers.yaml",
        "filePathOriginal": "src/collection_hooks/Row_scope-customers/Row_scope-customers.yaml",
        "gitStatus": super::status::ADDED, "gitSyncTypeMain": "Collection hooks", "gitSyncSub1": sub::CONFIG_MAIN_YAML,
        "itemObjectIdMain": hooks::id_of(&row), "itemObjectIdSub1": ids[0].to_hex(), "hookList": "preHooks",
        "monacoLanguage": "yaml", "isRevertSupported": true,
    };
    super::revert::revert(&app, &user, &user, vec![added_by_the_page], Some(tree_of(&before)))
        .await
        .expect("taken back");
    assert_eq!(
        essence(Model::CollectionHooks, &rows_of(&app, Model::CollectionHooks, &user).await),
        pushed,
        "nothing was taken away"
    );
    crate::testing::drop_database(&app).await;
}

/// A row of hooks removed : every hook of it is a deleted item of the page, and the page takes them back at once.
#[tokio::test]
async fn the_git_page_brings_a_removed_row_of_hooks_back_with_all_its_hooks() {
    let Some((app, _root, user)) = account("git_hooks_revert_row").await else { return };
    let ids = hooks_of_customers(&app, &user).await;
    let mut written = writer(&app, &user);
    written.write_kind(SyncType::CollectionHooks, None).await.expect("written");
    let of_branch: Vec<(String, String)> = files_of_hooks(&written.fs).into_iter().collect();
    let of_branch: Vec<(&str, String)> = of_branch.iter().map(|(path, text)| (path.as_str(), text.clone())).collect();
    let pushed = essence(Model::CollectionHooks, &rows_of(&app, Model::CollectionHooks, &user).await);

    let row = customers(&app, &user).await.expect("the row");
    let mut call = Call::new(Model::CollectionHooks, Operation::Remove);
    call.id = Some(hooks::id_of(&row));
    assert!(generic::run(&app, &mut call).await.get("success").is_some_and(is_truthy));

    let statuses = page_status(&app, &user, &of_branch).await;
    let taken_back: Vec<Document> =
        statuses.into_iter().filter(|status| status.get_bool("isRevertSupported").unwrap_or_default()).collect();
    assert_eq!(taken_back.len(), ids.len(), "the YAML of each hook");
    super::revert::revert(&app, &user, &user, taken_back, Some(tree_of(&of_branch))).await.expect("taken back");
    assert_eq!(essence(Model::CollectionHooks, &rows_of(&app, Model::CollectionHooks, &user).await), pushed);
    assert!(page_status(&app, &user, &of_branch).await.is_empty(), "the page has nothing left to show");
    crate::testing::drop_database(&app).await;
}
