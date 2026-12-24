//! The folders the local clients of an account send : which item each is, what is saved at the same moment, what the
//! local client is told.
//!
//! The tests need a MongoDB and a Redis (`AM_TEST_MONGODB`, `AM_TEST_REDIS`, see [`crate::testing::installation`]) :
//! they do nothing without them.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use bson::{Bson, Document, doc};

use am_value::js::value::to_text;

use super::batch::{self, Change, Done, Left};
use super::kinds::{REPO, SyncType};
use super::memfs::{basename, parent};
use crate::app::{App, collection};
use crate::sites::generic::{self, Call, Operation};
use crate::sites::models::Model;

/// An account of a scratch installation, and the folder of its local client.
struct Account {
    app: Arc<App>,
    _root: tempfile::TempDir,
    user: Document,
    /// The files of the disk, by their paths (`src/groups/app/app.yaml`).
    disk: BTreeMap<String, String>,
    left: Left,
    /// Whether the local client is one of before : it does not say which folders its disk has.
    of_before: bool,
}

/// What a change was answered.
#[derive(Debug)]
struct Answer {
    errors: Vec<String>,
    failed: Vec<String>,
    data: Document,
}

impl Answer {
    fn of(message: Option<&Document>) -> Self {
        let message = message.expect("an answer");
        let data = message.get_document("response").and_then(|response| response.get_document("eventData"));
        let data = data.expect("what became of it").clone();
        let said =
            |error: &Bson| error.as_document().and_then(|error| error.get_str("message").ok()).map(str::to_owned);
        Self {
            errors: message.get_array("errors").into_iter().flatten().filter_map(said).collect(),
            failed: data.get_array("failedFolders").into_iter().flatten().map(to_text).collect(),
            data,
        }
    }

    fn worked(&self) -> bool {
        self.errors.is_empty() && self.failed.is_empty()
    }

    fn written(&self) -> Vec<String> {
        self.data.get_document("written").into_iter().flat_map(Document::keys).cloned().collect()
    }

    fn moved(&self) -> Vec<(String, String)> {
        let moved = self.data.get_document("moved").into_iter().flatten();
        moved.map(|(from, to)| (from.clone(), to_text(to))).collect()
    }
}

impl Account {
    async fn new(name: &str) -> Option<Self> {
        let (app, root) = crate::testing::installation(name).await?;
        let person = crate::testing::person(&app, "ADMIN", &format!("{name}@example.com"), "the password").await;
        let id = bson::oid::ObjectId::parse_str(person.get_str("_id").expect("an id")).expect("an id");
        let users = app.meta.database().collection::<Document>(collection::USERS);
        let user = users.find_one(doc! { "_id": id }).await.expect("read").expect("there");
        let instance = doc! { "user": id, "active": true, "name": "mongodb", "type": "MONGO_DB" };
        let instances = app.meta.database().collection::<Document>(collection::INSTANCES);
        instances.insert_one(instance).await.expect("an instance");
        app.meta.cache().invalidate(collection::INSTANCES);
        Some(Self { app, _root: root, user, disk: BTreeMap::new(), left: Left::default(), of_before: false })
    }

    async fn make(&self, model: Model, mut body: Document) -> Document {
        body.insert("user", self.user.get_object_id("_id").expect("an id").to_hex());
        let mut call = Call::new(model, Operation::Create);
        call.body = Bson::Document(body);
        call.origin = generic::Origin::GitPull;
        let answer = generic::run(&self.app, &mut call).await;
        answer.get_document("data").unwrap_or_else(|_| panic!("not made : {answer}")).clone()
    }

    async fn rows(&self, model: Model) -> Vec<Document> {
        let filter = doc! { "user": self.user.get_object_id("_id").expect("an id") };
        generic::find(&self.app, model, &filter, None, None, None, None).await.expect("read")
    }

    async fn row(&self, model: Model, name: &str) -> Option<Document> {
        let filter = doc! { "user": self.user.get_object_id("_id").expect("an id"), "name": name };
        generic::find_one(&self.app, model, &filter, None).await.expect("read")
    }

    /// The names of the items of a model, sorted.
    async fn names(&self, model: Model) -> Vec<String> {
        let mut names: Vec<String> =
            self.rows(model).await.iter().map(|row| row.get_str("name").unwrap_or("-").to_owned()).collect();
        names.sort();
        names
    }

    /// The disk gets the files of some parts, as the server writes them (a full sync).
    async fn sync(&mut self, kinds: &[SyncType]) {
        let mut writer = super::write::writer_of(&self.app, &self.user).await.expect("a writer");
        for kind in kinds {
            writer.write_kind(*kind, None).await.expect("written");
        }
        self.disk.clear();
        for (path, bytes) in writer.fs.files() {
            let path = path.strip_prefix(&format!("{REPO}/")).expect("in the repository").to_owned();
            self.disk.insert(path, String::from_utf8(bytes.clone()).expect("a text"));
        }
    }

    fn folders_of(&self, part: &str) -> Vec<String> {
        let start = format!("src/{part}/");
        let folders: BTreeSet<&str> =
            self.disk.keys().filter_map(|path| path.strip_prefix(&start)?.split('/').next()).collect();
        folders.into_iter().map(str::to_owned).collect()
    }

    /// What the local client sends when the folders `folders` (`src/groups/app`) changed.
    fn change(&self, folders: &[&str]) -> Change {
        let part = parent(folders[0]).strip_prefix("src/").expect("a part").to_owned();
        let files: Document = self
            .disk
            .iter()
            .filter(|(path, _)| folders.iter().any(|folder| path.starts_with(&format!("{folder}/"))))
            .map(|(path, text)| {
                let content = am_value::base64::encode(text.as_bytes());
                (format!("{REPO}/{path}"), Bson::Document(doc! { "encoding": "base64", "content": content }))
            })
            .collect();
        self.asked(&part, doc! { "folderChangedOnLocalSystem": files }, false)
    }

    /// What it sends when these folders went.
    fn deletion(&self, folders: &[&str]) -> Change {
        let part = parent(folders[0]).strip_prefix("src/").expect("a part").to_owned();
        let folders: Vec<Bson> = folders.iter().map(|folder| Bson::String(format!("{REPO}/{folder}"))).collect();
        self.asked(&part, doc! { "deletedFolders": folders }, true)
    }

    fn asked(&self, part: &str, mut asked: Document, deletes: bool) -> Change {
        asked.insert("category", part);
        asked.insert("requestId", uuid::Uuid::new_v4().to_string());
        if !self.of_before {
            asked.insert("foldersOnDisk", self.folders_of(part));
        }
        Change { who: "the local client".to_owned(), user: Arc::new(self.user.clone()), asked, deletes }
    }

    async fn apply(&mut self, changes: Vec<Change>) -> Done {
        Box::pin(batch::apply(&self.app, changes, &mut self.left)).await
    }

    /// The changes applied as one batch, each with its answer. The disk takes the files of the answers, as the local
    /// client does.
    async fn send(&mut self, changes: Vec<Change>) -> Vec<Answer> {
        let done = self.apply(changes).await;
        let answers: Vec<Answer> = done.answers.iter().map(|message| Answer::of(message.as_ref())).collect();
        for answer in &answers {
            for (from, _) in answer.moved() {
                self.disk.retain(|path, _| !path.starts_with(&format!("{from}/")));
            }
            for (path, file) in answer.data.get_document("written").into_iter().flatten() {
                let content = file.as_document().expect("a file").get_str("content").expect("its content");
                let text = String::from_utf8(am_value::base64::decode_like_node(content)).expect("a text");
                self.disk.insert(path.strip_prefix(&format!("{REPO}/")).expect("a path").to_owned(), text);
            }
        }
        answers
    }

    async fn send_folder(&mut self, folder: &str) -> Answer {
        let change = self.change(&[folder]);
        self.send(vec![change]).await.remove(0)
    }

    /// A folder copied on the disk : each file whose name begins with the name of the folder gets the new one.
    fn copy(&mut self, from: &str, to: &str) {
        let (old, new) = (basename(from).to_owned(), basename(to).to_owned());
        let files: Vec<(String, String)> = self
            .disk
            .iter()
            .filter_map(|(path, text)| Some((path.strip_prefix(&format!("{from}/"))?, text)))
            .map(|(path, text)| (format!("{to}/{}", path.replacen(&old, &new, 1)), text.clone()))
            .collect();
        assert!(!files.is_empty(), "nothing in {from} : {:?}", self.disk.keys());
        self.disk.extend(files);
    }

    fn remove(&mut self, folder: &str) {
        self.disk.retain(|path, _| !path.starts_with(&format!("{folder}/")));
    }

    /// Something replaced in a file of the disk.
    fn edit(&mut self, path: &str, from: &str, to: &str) {
        let keys: Vec<String> = self.disk.keys().cloned().collect();
        let text = self.disk.get_mut(path).unwrap_or_else(|| panic!("{path} is not in {keys:?}"));
        assert!(text.contains(from), "{from} is not in {text}");
        *text = text.replace(from, to);
    }

    /// The line of a key taken out of a YAML.
    fn without(&mut self, path: &str, key: &str) {
        let text = self.disk.get_mut(path).expect("a file");
        let start = format!("{key}:");
        assert!(text.lines().any(|line| line.starts_with(&start)), "{text}");
        *text = text.lines().filter(|line| !line.starts_with(&start)).map(|line| format!("{line}\n")).collect();
    }

    async fn ends(self) {
        crate::testing::drop_database(&self.app).await;
    }
}

const CLASS: &str = "src/utility_classes/utils---Wallet";
const CLASS_TS: &str = "src/utility_classes/utils---Wallet/Wallet.ts";
const CLASS_YAML: &str = "src/utility_classes/utils---Wallet/Wallet.yaml";
const TEST: &str = "src/test_cases/Wallet_gives";
const TEST_YAML: &str = "src/test_cases/Wallet_gives/Wallet_gives.yaml";
const API: &str = "src/custom_apis/balance";
const API_YAML: &str = "src/custom_apis/balance/balance.yaml";
const API_TEST: &str = "src/test_cases/balance_answers";

/// The YAML of a new class, as the skill `am-editing-items` shows it.
const NEW_CLASS: &str = "active: true\nfolderPath: utils/\nname: Wallet\nversions:\n  - isActive: true\n    name: Original\n    version: '-1'\n";

fn hook(name: &str) -> Document {
    let code = "async function main(g: IGlobal) {\n    g.shared.ran = true;\n};\nmodule.exports = main;";
    doc! { "_id": bson::oid::ObjectId::new(), "name": name, "isActive": true, "hookCode": code }
}

/// The files of a utility class, of its test case, of a custom API and of its test case, typed in by a person.
fn typed_in() -> BTreeMap<String, String> {
    BTreeMap::from([
        (CLASS_YAML, NEW_CLASS),
        (CLASS_TS, "export default class Wallet {\n    static give() { return 0; }\n}\n"),
        (TEST_YAML, "active: true\nname: Wallet gives\ntestCaseType: UTILITY_CLASS\nutilityClassName: Wallet\n"),
        (
            "src/test_cases/Wallet_gives/Wallet_gives.ts",
            "describe('Wallet', () => { it('gives', () => { expect(Wallet.give()).toBeDefined(); }); });\n",
        ),
        (API_YAML, "active: true\nname: balance\npath: /balance\nrequestMethod: GET\nversions:\n  - isActive: true\n    name: Original\n    version: '-1'\n"),
        ("src/custom_apis/balance/balance.ts", "async function main(g: IGlobal) { return Wallet.give(); };\nmodule.exports = main;\n"),
        (
            "src/custom_apis/balance/balance.config.ts",
            "module.exports = { path: '/balance', name: 'balance', requestMethod: 'GET' };\n",
        ),
        (
            "src/test_cases/balance_answers/balance_answers.yaml",
            "active: true\ncustomApiName: balance\nname: balance answers\ntestCaseType: CUSTOM_APIS\n",
        ),
        (
            "src/test_cases/balance_answers/balance_answers.ts",
            "describe('balance', () => { it('answers', () => { expect(1).toBe(1); }); });\n",
        ),
    ])
    .into_iter()
    .map(|(path, text)| (path.to_owned(), text.to_owned()))
    .collect()
}

fn guid_of(row: &Document) -> String {
    row.get_str("guid").expect("a guid").to_owned()
}

/// A new class and its new test case, the test case first : the class is saved before it. Their folders get the guids.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_others_name_is_saved_before_them_whatever_came_first() {
    let Some(mut account) = Account::new("sent_order").await else { return };
    account.disk = typed_in();
    let changes = [API_TEST, TEST, API, CLASS].map(|folder| account.change(&[folder]));
    let answers = account.send(changes.into()).await;
    for answer in &answers {
        assert!(answer.worked(), "{answer:?}");
    }
    assert_eq!(account.names(Model::AmTestCases).await, ["Wallet gives", "balance answers"]);
    assert_eq!(account.names(Model::UtilityClasses).await, ["Wallet"]);
    // Each is told of its own folder only.
    let yaml = |folder: &str, name: &str| vec![format!("{REPO}/{folder}/{name}.yaml")];
    assert_eq!(answers[0].written(), yaml(API_TEST, "balance_answers"));
    assert_eq!(answers[1].written(), yaml(TEST, "Wallet_gives"));
    assert_eq!(answers[2].written(), yaml(API, "balance"));
    assert_eq!(answers[3].written(), yaml(CLASS, "Wallet"));
    let class = account.row(Model::UtilityClasses, "Wallet").await.expect("the class");
    assert!(account.disk[CLASS_YAML].contains(&format!("guid: {}", guid_of(&class))), "{}", account.disk[CLASS_YAML]);

    // Sent as the files are now : the folders say it all, nothing comes back.
    for folder in [CLASS, API, TEST, API_TEST] {
        let answer = account.send_folder(folder).await;
        assert!(answer.worked() && answer.written().is_empty() && answer.moved().is_empty(), "{answer:?}");
    }
    let now = account.row(Model::UtilityClasses, "Wallet").await.expect("the class");
    assert_eq!((now.get("_id"), now.get("guid")), (class.get("_id"), class.get("guid")));
    account.ends().await;
}

/// The items of a pair which are saved at the same moment, over and over, in both orders and as changes of their own :
/// both are there after each round, and none of them is gone for a moment.
#[tokio::test(flavor = "multi_thread", worker_threads = 6)]
async fn items_saved_at_the_same_moment_are_never_gone() {
    let Some(mut account) = Account::new("sent_same_moment").await else { return };
    account.disk = typed_in();
    let changes = [CLASS, API, TEST, API_TEST].map(|folder| account.change(&[folder]));
    for answer in account.send(changes.into()).await {
        assert!(answer.worked(), "{answer:?}");
    }
    let schema = doc! {
        "instanceName": "mongodb", "databaseName": "shop", "collectionName": "orders", "name": "orders",
        "propertiesCode": "module.exports = { name: 'orders', schema: { amount: { __type: 'number' } } };",
    };
    account.make(Model::Schemas, schema).await;
    let hook = doc! {
        "instanceName": "mongodb", "databaseName": "shop", "collectionName": "orders", "active": true,
        "preHooks": [hook("Scope")], "postHooks": [],
    };
    account.make(Model::CollectionHooks, hook).await;
    let parts = [
        SyncType::UtilityClasses,
        SyncType::TestCases,
        SyncType::CustomApis,
        SyncType::Schemas,
        SyncType::CollectionHooks,
    ];
    account.sync(&parts).await;
    let of = |part: &str| format!("src/{part}/{}", account.folders_of(part)[0]);
    let (schema, hook) = (of("schemas"), of("collection_hooks"));

    // Somebody looks for the rows all the time : a request which uses one of them.
    let over = Arc::new(AtomicBool::new(false));
    let looks = Arc::new(AtomicUsize::new(0));
    let watched = [
        (Model::UtilityClasses, 1),
        (Model::AmTestCases, 2),
        (Model::CustomApis, 1),
        (Model::Schemas, 1),
        (Model::CollectionHooks, 1),
    ];
    let watchers: Vec<_> = watched
        .into_iter()
        .map(|(model, count)| {
            let (app, over, looks) = (Arc::clone(&account.app), Arc::clone(&over), Arc::clone(&looks));
            let user = account.user.get_object_id("_id").expect("an id");
            tokio::spawn(async move {
                while !over.load(Ordering::Relaxed) {
                    let rows = generic::find(&app, model, &doc! { "user": user }, None, None, None, None).await;
                    assert_eq!(rows.expect("read").len(), count, "{model:?}");
                    looks.fetch_add(1, Ordering::Relaxed);
                    tokio::task::yield_now().await;
                }
            })
        })
        .collect();

    let rounds = 25;
    for (one, other) in [(CLASS, TEST), (API, API_TEST), (schema.as_str(), hook.as_str())] {
        for round in 0..rounds {
            let first = account.change(&[if round % 2 == 0 { one } else { other }]);
            let second = account.change(&[if round % 2 == 0 { other } else { one }]);
            if round % 4 < 2 {
                for answer in account.send(vec![first, second]).await {
                    assert!(answer.worked(), "{round} of {one} : {answer:?}");
                }
            } else {
                // Two local clients on two servers : nothing puts their saves one after the other.
                let save = |change: Change| {
                    let (app, user) = (Arc::clone(&account.app), account.user.clone());
                    tokio::spawn(async move { super::local::save_folders(&app, &user, &change.asked).await.message })
                };
                let (first, second) = (save(first), save(second));
                for message in [first.await.expect("saved"), second.await.expect("saved")] {
                    let answer = Answer::of(message.as_ref());
                    assert!(answer.worked(), "{round} of {one} : {answer:?}");
                }
            }
        }
    }
    over.store(true, Ordering::Relaxed);
    for watcher in watchers {
        watcher.await.expect("a row was gone");
    }
    assert!(looks.load(Ordering::Relaxed) > 200, "{looks:?}");
    account.ends().await;
}

/// A folder without a `guid` is saved again and again into the item its first save made, and gets its guid.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_item_without_a_guid_is_saved_as_often_as_it_is_sent() {
    let Some(mut account) = Account::new("sent_no_guid").await else { return };
    account.disk = typed_in();
    let mut ids = BTreeSet::new();
    for content in ["1", "2", "3"] {
        // The files of the answer are not taken : the person typed on meanwhile.
        account.disk.insert(CLASS_YAML.to_owned(), NEW_CLASS.to_owned());
        account.disk.insert(
            CLASS_TS.to_owned(),
            format!("export default class Wallet {{ static give() {{ return {content}; }} }}\n"),
        );
        let answer = account.send_folder(CLASS).await;
        assert!(answer.worked(), "{content} : {answer:?}");
        assert_eq!(answer.written(), [format!("{REPO}/{CLASS_YAML}")], "the YAML with its guid comes back each time");
        let rows = account.rows(Model::UtilityClasses).await;
        assert_eq!(rows.len(), 1, "{content} : {rows:?}");
        ids.insert(rows[0].get_object_id("_id").expect("an id"));
        assert!(rows[0].to_string().contains(&format!("return {content};")), "the content of the last save");
    }
    assert_eq!(ids.len(), 1, "one row");
    let guid = guid_of(&account.rows(Model::UtilityClasses).await[0]);
    assert!(account.disk[CLASS_YAML].contains(&format!("guid: {guid}")), "{}", account.disk[CLASS_YAML]);

    // The same for a schema, which its table names.
    let folder = "src/schemas/orders";
    account.disk.insert(
        format!("{folder}/orders.yaml"),
        "collectionName: orders\ndatabaseName: shop\ninstanceName: mongodb\nname: orders\n".to_owned(),
    );
    for column in ["amount", "total"] {
        account.disk.insert(
            format!("{folder}/orders.config.ts"),
            format!("module.exports = {{ name: 'orders', schema: {{ {column}: {{ __type: 'number' }} }} }};\n"),
        );
        account.without_if(&format!("{folder}/orders.yaml"), "guid");
        let answer = account.send_folder(folder).await;
        assert!(answer.worked(), "{answer:?}");
        let rows = account.rows(Model::Schemas).await;
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert!(rows[0].get_document("properties").expect("columns").contains_key(column), "{rows:?}");
    }
    account.ends().await;
}

impl Account {
    /// [`Account::without`], when the key is there.
    fn without_if(&mut self, path: &str, key: &str) {
        if self.disk[path].lines().any(|line| line.starts_with(&format!("{key}:"))) {
            self.without(path, key);
        }
    }
}

/// A folder copied to begin a new item is an item of its own, with a guid of its own ; the original stays.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_copied_folder_is_an_item_of_its_own() {
    let Some(mut account) = Account::new("sent_copy").await else { return };
    let app = account.make(Model::Groups, doc! { "name": "app", "active": true }).await;
    account.sync(&[SyncType::Groups]).await;
    account.copy("src/groups/app", "src/groups/shop");

    // The copy as it is : the item of its name has its folder. Nothing is saved, and the person is told what to do.
    let answer = account.send_folder("src/groups/shop").await;
    assert_eq!(answer.failed, ["src/groups/shop"]);
    assert!(answer.errors[0].contains("The folder `app` has this item already (name: app)"), "{answer:?}");
    assert_eq!(account.names(Model::Groups).await, ["app"]);

    account.edit("src/groups/shop/shop.yaml", "name: app", "name: shop");
    let answer = account.send_folder("src/groups/shop").await;
    assert!(answer.worked(), "{answer:?}");
    assert_eq!(account.names(Model::Groups).await, ["app", "shop"]);
    let original = account.row(Model::Groups, "app").await.expect("the original");
    let copy = account.row(Model::Groups, "shop").await.expect("the copy");
    assert_eq!(original.get("guid"), app.get("guid"));
    assert_ne!(copy.get("guid"), original.get("guid"));
    // The copy says its own guid from then on.
    assert_eq!(answer.written(), [format!("{REPO}/src/groups/shop/shop.yaml")]);
    assert!(account.disk["src/groups/shop/shop.yaml"].contains(&guid_of(&copy)));
    let answer = account.send_folder("src/groups/shop").await;
    assert!(answer.worked() && answer.written().is_empty(), "{answer:?}");

    // The files of an item put over the ones of another one : each folder stays its item.
    let of_app = account.disk["src/groups/app/app.yaml"].replace("name: app", "name: shop");
    account.disk.insert("src/groups/shop/shop.yaml".to_owned(), of_app);
    let answer = account.send_folder("src/groups/shop").await;
    assert!(answer.worked(), "{answer:?}");
    assert_eq!(account.names(Model::Groups).await, ["app", "shop"]);
    let now = account.row(Model::Groups, "shop").await.expect("the copy");
    assert_eq!((now.get("_id"), now.get("guid")), (copy.get("_id"), copy.get("guid")));
    account.ends().await;
}

/// A folder which was renamed, with the name in its YAML, is its item with a new name : the same row, the same guid.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_renamed_folder_is_its_item() {
    let Some(mut account) = Account::new("sent_rename").await else { return };
    let app = account.make(Model::Groups, doc! { "name": "app", "active": true }).await;
    for name in ["b", "c"] {
        account.make(Model::Groups, doc! { "name": name, "active": true }).await;
    }
    account.sync(&[SyncType::Groups]).await;
    account.copy("src/groups/app", "src/groups/mobile");
    account.remove("src/groups/app");
    account.edit("src/groups/mobile/mobile.yaml", "name: app", "name: mobile");
    let (change, deletion) = (account.change(&["src/groups/mobile"]), account.deletion(&["src/groups/app"]));
    let done = account.apply(vec![deletion, change]).await;
    for message in &done.answers {
        assert!(Answer::of(message.as_ref()).worked(), "{message:?}");
    }
    assert!(done.clients[0].everything, "the other local clients get the new folder, and lose the old one");
    assert_eq!(account.names(Model::Groups).await, ["b", "c", "mobile"]);
    let mobile = account.row(Model::Groups, "mobile").await.expect("renamed");
    assert_eq!((mobile.get("_id"), mobile.get("guid")), (app.get("_id"), app.get("guid")));

    // Each takes the name of the next one, all at the same moment : no item is made, none goes.
    let before: Vec<_> = account.rows(Model::Groups).await.iter().map(guid_of).collect();
    account.sync(&[SyncType::Groups]).await;
    account.copy("src/groups/c", "src/groups/d");
    account.remove("src/groups/c");
    account.copy("src/groups/b", "src/groups/c");
    account.remove("src/groups/b");
    account.copy("src/groups/mobile", "src/groups/b");
    account.remove("src/groups/mobile");
    account.edit("src/groups/d/d.yaml", "name: c", "name: d");
    account.edit("src/groups/c/c.yaml", "name: b", "name: c");
    account.edit("src/groups/b/b.yaml", "name: mobile", "name: b");
    let changes = ["b", "c", "d"].map(|name| account.change(&[format!("src/groups/{name}").as_str()]));
    let mut changes = Vec::from(changes);
    changes.push(account.deletion(&["src/groups/mobile"]));
    for answer in account.send(changes).await {
        assert!(answer.worked(), "{answer:?}");
    }
    let guid = async |name: &str| guid_of(&account.row(Model::Groups, name).await.expect("there"));
    assert_eq!(guid("b").await, guid_of(&app), "mobile is b now");
    let mut after: Vec<_> = account.rows(Model::Groups).await.iter().map(guid_of).collect();
    let mut before = before;
    before.sort();
    after.sort();
    assert_eq!(before, after);
    account.ends().await;
}

/// Only the folder was renamed, nothing in it : its item has its old name, so it has its old folder. The folder of the
/// disk gets its name back, and the deletion of the old folder does not take the item away.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_folder_renamed_without_its_yaml_keeps_its_item() {
    let Some(mut account) = Account::new("sent_folder_only").await else { return };
    let app = account.make(Model::Groups, doc! { "name": "app", "active": true }).await;
    account.make(Model::Groups, doc! { "name": "other", "active": true }).await;
    for of_before in [false, true] {
        account.of_before = of_before;
        account.sync(&[SyncType::Groups]).await;
        account.copy("src/groups/app", "src/groups/app_2");
        account.remove("src/groups/app");
        let deletion = account.deletion(&["src/groups/app"]);
        let answer = account.send_folder("src/groups/app_2").await;
        assert!(answer.worked(), "{answer:?}");
        if of_before {
            assert!(answer.moved().is_empty() && answer.written().is_empty(), "{answer:?}");
        } else {
            assert_eq!(answer.moved(), [("src/groups/app_2".to_owned(), "src/groups/app".to_owned())]);
            assert_eq!(answer.written(), [format!("{REPO}/src/groups/app/app.yaml")]);
            assert_eq!(account.folders_of("groups"), ["app", "other"], "the folder has its name again");
        }
        // The local client sent it before it had the answer.
        let answer = account.send(vec![deletion]).await.remove(0);
        assert!(answer.worked(), "{answer:?}");
        let row = account.row(Model::Groups, "app").await.expect("the item is there");
        assert_eq!((row.get("_id"), row.get("guid")), (app.get("_id"), app.get("guid")));
    }
    // A deletion of the folder itself is one.
    account.of_before = false;
    account.sync(&[SyncType::Groups]).await;
    account.remove("src/groups/app");
    let deletion = account.deletion(&["src/groups/app"]);
    assert!(account.send(vec![deletion]).await.remove(0).worked());
    assert_eq!(account.names(Model::Groups).await, ["other"]);

    // A new item in a folder of another name : the folder takes the name of its item.
    account.disk.insert("src/groups/My group/x.yaml".to_owned(), "active: true\nname: mine\n".to_owned());
    let answer = account.send_folder("src/groups/My group").await;
    assert!(answer.worked(), "{answer:?}");
    assert_eq!(answer.moved(), [("src/groups/My group".to_owned(), "src/groups/mine".to_owned())]);
    assert_eq!(account.folders_of("groups"), ["mine", "other"]);
    let answer = account.send_folder("src/groups/mine").await;
    assert!(answer.worked() && answer.moved().is_empty() && answer.written().is_empty(), "{answer:?}");
    assert_eq!(account.names(Model::Groups).await, ["mine", "other"]);
    account.ends().await;
}

/// Files which can not be saved change nothing : a YAML which is being typed, an item which names what is not there, a
/// folder which was renamed to a name another item has.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_is_refused_leaves_the_item_as_it_was() {
    let Some(mut account) = Account::new("sent_refused").await else { return };
    let app = doc! { "name": "app", "active": true, "queryParams": { "systemApiNames": ["HASH_DATA"] } };
    account.make(Model::Groups, app).await;
    account.make(Model::Groups, doc! { "name": "other", "active": true }).await;
    let row = account.row(Model::Groups, "app").await.expect("there");
    account.sync(&[SyncType::Groups]).await;
    let yaml = "src/groups/app/app.yaml";
    let text = account.disk[yaml].clone();
    let not_there = text.replace("HASH_DATA", "NOT_THERE");
    for (broken, says) in [
        ("", "says nothing"),
        ("# only a comment\n", "says nothing"),
        ("name: [app\n", "is no YAML"),
        (not_there.as_str(), "NOT_THERE"),
    ] {
        account.disk.insert(yaml.to_owned(), broken.to_owned());
        let answer = account.send_folder("src/groups/app").await;
        assert_eq!(answer.failed, ["src/groups/app"], "« {broken} » : {answer:?}");
        assert!(answer.errors.iter().any(|error| error.contains(says)), "{broken} : {answer:?}");
        assert_eq!(account.row(Model::Groups, "app").await.as_ref(), Some(&row), "{broken}");
    }
    // No YAML at all.
    account.disk.remove(yaml);
    account.disk.insert("src/groups/app/notes.txt".to_owned(), "x".to_owned());
    let answer = account.send_folder("src/groups/app").await;
    assert!(answer.errors[0].contains("The item has no YAML"), "{answer:?}");
    assert_eq!(account.row(Model::Groups, "app").await.as_ref(), Some(&row));

    // Renamed to a name another item has, in a folder of its own : refused, and the item of the old folder stays.
    account.remove("src/groups/app");
    account.disk.insert("src/groups/app_3/app_3.yaml".to_owned(), text.replace("name: app", "name: other"));
    let (change, deletion) = (account.change(&["src/groups/app_3"]), account.deletion(&["src/groups/app"]));
    let answers = account.send(vec![change, deletion]).await;
    assert_eq!(answers[0].failed, ["src/groups/app_3"], "{answers:?}");
    assert!(answers[0].errors[0].contains("The folder `other` has this item already (name: other)"), "{answers:?}");
    assert_eq!(answers[1].failed, ["src/groups/app"], "{answers:?}");
    assert!(answers[1].errors[0].contains("its item was renamed"), "{answers:?}");
    assert_eq!(account.names(Model::Groups).await, ["app", "other"]);
    // With a name of its own both go through.
    account.edit("src/groups/app_3/app_3.yaml", "name: other", "name: app_3");
    let (change, deletion) = (account.change(&["src/groups/app_3"]), account.deletion(&["src/groups/app"]));
    for answer in account.send(vec![change, deletion]).await {
        assert!(answer.worked(), "{answer:?}");
    }
    assert_eq!(account.names(Model::Groups).await, ["app_3", "other"]);
    assert_eq!(account.row(Model::Groups, "app_3").await.expect("there").get("guid"), row.get("guid"));
    account.ends().await;
}

/// What one item of a batch wants is free once another one is deleted : both are done, whichever came first.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_a_deletion_frees_can_be_taken_in_the_same_batch() {
    let Some(mut account) = Account::new("sent_freed").await else { return };
    account.disk = typed_in();
    for folder in [CLASS, API] {
        let answer = account.send_folder(folder).await;
        assert!(answer.worked(), "{answer:?}");
    }
    // Another custom API on the path of the first one, which goes.
    let old = account.deletion(&[API]);
    account.copy(API, "src/custom_apis/balance_now");
    account.remove(API);
    let yaml = "src/custom_apis/balance_now/balance_now.yaml";
    account.edit(yaml, "name: balance", "name: balance_now");
    account.edit("src/custom_apis/balance_now/balance_now.config.ts", "name: 'balance'", "name: 'balance_now'");
    account.without(yaml, "guid");
    let new = account.change(&["src/custom_apis/balance_now"]);
    for answer in account.send(vec![new, old]).await {
        assert!(answer.worked(), "{answer:?}");
    }
    assert_eq!(account.names(Model::CustomApis).await, ["balance_now"]);
    account.ends().await;
}

/// A hook is a folder of a row it shares with others : copied it is a hook of its own, renamed it is the same hook.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_folder_of_a_hook_is_copied_and_renamed_as_the_one_of_an_item() {
    let Some(mut account) = Account::new("sent_hooks").await else { return };
    for table in ["orders", "customers"] {
        let schema = doc! {
            "instanceName": "mongodb", "databaseName": "shop", "collectionName": table, "name": table,
            "propertiesCode": format!("module.exports = {{ name: '{table}', schema: {{ amount: {{ __type: 'number' }} }} }};"),
        };
        account.make(Model::Schemas, schema).await;
    }
    let row = doc! {
        "instanceName": "mongodb", "databaseName": "shop", "collectionName": "orders", "active": true,
        "preHooks": [hook("Scope"), hook("Audit")], "postHooks": [],
    };
    account.make(Model::CollectionHooks, row).await;
    account.sync(&[SyncType::CollectionHooks]).await;
    let part = "src/collection_hooks";
    assert_eq!(account.folders_of("collection_hooks"), ["Audit", "Scope"]);
    let hooks = async |account: &Account| -> Vec<(String, String, String)> {
        let mut found = Vec::new();
        for row in account.rows(Model::CollectionHooks).await {
            for hook in super::hooks::hooks_of(&row, super::hooks::List::Pre) {
                let table = row.get_str("collectionName").expect("a table").to_owned();
                found.push((table, hook.get_str("name").expect("a name").to_owned(), super::hooks::id_of(&hook)));
            }
        }
        found.sort();
        found
    };
    let before = hooks(&account).await;

    // Copied, and not changed yet : refused.
    account.copy(&format!("{part}/Scope"), &format!("{part}/Scope_2"));
    let answer = account.send_folder(&format!("{part}/Scope_2")).await;
    assert!(answer.errors[0].contains("The folder `Scope` has this item already (name: Scope)"), "{answer:?}");
    assert_eq!(hooks(&account).await, before);
    // For another table : a hook of its own, with an id and the guid of its own row.
    account.edit(&format!("{part}/Scope_2/Scope_2.yaml"), "collectionName: orders", "collectionName: customers");
    let answer = account.send_folder(&format!("{part}/Scope_2")).await;
    assert!(answer.worked(), "{answer:?}");
    let now = hooks(&account).await;
    assert_eq!(now.len(), 3, "{now:?}");
    let of_customers = now.iter().find(|(table, ..)| table == "customers").expect("the copy");
    assert!(before.iter().all(|(_, _, id)| *id != of_customers.2), "an id of its own");
    // Its folder is named apart from the one of the hook of the same name.
    assert_eq!(answer.moved(), [(format!("{part}/Scope_2"), format!("{part}/Scope--customers"))]);
    assert_eq!(account.folders_of("collection_hooks"), ["Audit", "Scope", "Scope--customers"]);
    let answer = account.send_folder(&format!("{part}/Scope--customers")).await;
    assert!(answer.worked() && answer.moved().is_empty() && answer.written().is_empty(), "{answer:?}");

    // Only its folder renamed : the hook has its folder again, and its deletion takes nothing away.
    account.copy(&format!("{part}/Audit"), &format!("{part}/Audit_it"));
    account.remove(&format!("{part}/Audit"));
    let deletion = account.deletion(&[&format!("{part}/Audit")]);
    let answer = account.send_folder(&format!("{part}/Audit_it")).await;
    assert!(answer.worked(), "{answer:?}");
    assert_eq!(answer.moved(), [(format!("{part}/Audit_it"), format!("{part}/Audit"))]);
    assert!(account.send(vec![deletion]).await.remove(0).worked());
    assert_eq!(hooks(&account).await, now);

    // Renamed with its YAML : the same hook, under a new name.
    account.copy(&format!("{part}/Audit"), &format!("{part}/Audit_all"));
    account.remove(&format!("{part}/Audit"));
    account.edit(&format!("{part}/Audit_all/Audit_all.yaml"), "name: Audit", "name: Audit all");
    let changes = vec![account.change(&[&format!("{part}/Audit_all")]), account.deletion(&[&format!("{part}/Audit")])];
    for answer in account.send(changes).await {
        assert!(answer.worked(), "{answer:?}");
    }
    let id = |hooks: &[(String, String, String)], name: &str| {
        hooks.iter().find(|(_, of, _)| of == name).map(|(_, _, id)| id.clone())
    };
    let after = hooks(&account).await;
    assert_eq!(id(&after, "Audit all"), id(&before, "Audit"));
    assert_eq!(after.len(), 3, "{after:?}");
    account.ends().await;
}

/// The change of the Git page which is taken back and refused leaves the row as it was : its row went before the save.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_change_taken_back_which_is_refused_leaves_its_row() {
    let Some(mut account) = Account::new("sent_revert").await else { return };
    account.disk = typed_in();
    let changes = [CLASS, TEST].map(|folder| account.change(&[folder]));
    for answer in account.send(changes.into()).await {
        assert!(answer.worked(), "{answer:?}");
    }
    let row = account.row(Model::AmTestCases, "Wallet gives").await.expect("the test case");
    // The branch has the test case of a class which is not there any more.
    let mut fs = super::memfs::MemFs::new();
    for (path, text) in account.disk.iter().filter(|(path, _)| path.starts_with(TEST)) {
        fs.mkdir_all(parent(&format!("{REPO}/{path}")));
        fs.write(&format!("{REPO}/{path}"), text.replace("utilityClassName: Wallet", "utilityClassName: Purse"));
    }
    let id = row.get_object_id("_id").expect("an id").to_hex();
    let status = doc! {
        "isRevertSupported": true, "filePathOriginal": TEST_YAML, "gitStatus": super::status::MODIFIED,
        "monacoLanguage": "yaml", "gitSyncTypeMain": SyncType::TestCases.name(),
        "gitSyncSub1": super::kinds::sub::CONFIG_MAIN_YAML, "itemObjectIdMain": id,
        "oldContent": account.disk[TEST_YAML].replace("utilityClassName: Wallet", "utilityClassName: Purse"),
    };
    let reverted = super::revert::revert(&account.app, &account.user, &account.user, vec![status], Some(fs)).await;
    assert!(reverted.is_err(), "the class is not there");
    assert_eq!(account.row(Model::AmTestCases, "Wallet gives").await, Some(row), "the row is as it was");
    account.ends().await;
}

/// A setting which the code of an item gives, typed into its YAML : it is not used, and the local client is told which file
/// counts. Not when the code changed and the YAML is the one the server wrote.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_setting_which_is_not_used_is_told_with_the_file_which_counts() {
    let Some(mut account) = Account::new("sent_unused").await else { return };
    account.disk = typed_in();
    for folder in [CLASS, API] {
        assert!(account.send_folder(folder).await.worked());
    }
    account.sync(&[SyncType::CustomApis]).await;
    let warnings = |answer: &Answer| -> Vec<(String, String)> {
        let told = answer.data.get_array("warnings").into_iter().flatten().filter_map(Bson::as_document);
        told.map(|told| (to_text(&told["folder"]), to_text(&told["message"]))).collect()
    };
    let yaml = account.disk[API_YAML].clone();
    account.disk.insert(
        API_YAML.to_owned(),
        format!("{}customApiTimeoutInSeconds: 120\n", yaml.replace("customApiTimeoutInSeconds: null\n", "")),
    );
    let answer = account.send_folder(API).await;
    assert!(answer.worked(), "{answer:?}");
    assert_eq!(
        warnings(&answer),
        [(
            API.to_owned(),
            "`customApiTimeoutInSeconds` in balance.yaml is not used : balance.config.ts gives it. Write it there."
                .to_owned()
        )]
    );
    // Written where it counts.
    account.sync(&[SyncType::CustomApis]).await;
    account.edit(
        "src/custom_apis/balance/balance.config.ts",
        "requestMethod: 'GET'",
        "requestMethod: 'GET', customApiTimeoutInSeconds: 120",
    );
    let answer = account.send_folder(API).await;
    assert!(answer.worked() && warnings(&answer).is_empty(), "{answer:?}");
    let api = account.row(Model::CustomApis, "balance").await.expect("the API");
    assert_eq!(api.get("customApiTimeoutInSeconds").and_then(am_value::js::value::as_number), Some(120.0));
    account.ends().await;
}

/// Two utility classes of one name in two folders : a test case says which one it is for as code imports it, and only the
/// test cases of a class follow its new name, its new folder and its end.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_test_case_names_its_class_with_its_folder() {
    let Some(mut account) = Account::new("sent_class_folder").await else { return };
    account.disk = typed_in();
    let cloud = "src/utility_classes/cloud---Wallet";
    account.copy(CLASS, cloud);
    let cloud_yaml = format!("{cloud}/Wallet.yaml");
    account.disk.retain(|path, _| !path.starts_with(&format!("{cloud}/")));
    account.disk.insert(cloud_yaml.clone(), NEW_CLASS.replace("folderPath: utils/", "folderPath: cloud/"));
    account.disk.insert(format!("{cloud}/Wallet.ts"), typed_in()[CLASS_TS].clone());
    for folder in [CLASS, cloud] {
        let answer = account.send_folder(folder).await;
        assert!(answer.worked(), "{answer:?}");
    }

    // The name alone is not one class.
    let answer = account.send_folder(TEST).await;
    assert_eq!(answer.failed, [TEST], "{answer:?}");
    assert!(
        answer.errors[0].contains("2 utility classes are named Wallet") && answer.errors[0].contains("cloud/Wallet"),
        "{answer:?}"
    );
    account.edit(TEST_YAML, "utilityClassName: Wallet", "utilityClassName: shop/Wallet");
    let answer = account.send_folder(TEST).await;
    assert!(
        answer.errors[0].contains("Unable to find utility class with name [shop/Wallet]. There is : "),
        "{answer:?}"
    );
    account.edit(TEST_YAML, "utilityClassName: shop/Wallet", "utilityClassName: cloud/Wallet");
    let answer = account.send_folder(TEST).await;
    assert!(answer.worked(), "{answer:?}");
    let of = |test: &Document| {
        (
            test.get_str("utilityClassName").unwrap_or("-").to_owned(),
            test.get_str("utilityClassFolderPath").unwrap_or("-").to_owned(),
        )
    };
    let test = account.row(Model::AmTestCases, "Wallet gives").await.expect("the test case");
    assert_eq!(of(&test), ("Wallet".to_owned(), "cloud/".to_owned()));

    // As the server writes it : the name and the folder, which stay when the code changes.
    account.sync(&[SyncType::UtilityClasses, SyncType::TestCases]).await;
    assert!(account.disk[TEST_YAML].contains("utilityClassFolderPath: cloud/"), "{}", account.disk[TEST_YAML]);
    account.edit("src/test_cases/Wallet_gives/Wallet_gives.ts", "gives'", "gives more'");
    assert!(account.send_folder(TEST).await.worked());

    // The other class gets another name : the test case is not its own.
    let path = |folder: &str, name: &str| format!("{folder}/{name}.yaml");
    let other = account.rows(Model::UtilityClasses).await;
    let other = other.iter().find(|class| class.get_str("folderPath").ok() == Some("utils/")).expect("the other class");
    let mut call = Call::new(Model::UtilityClasses, Operation::Change);
    call.id = other.get("_id").map(to_text);
    call.body = Bson::Document(doc! { "name": "Purse", "user": other.get("user").map(to_text).expect("an account") });
    let answer = generic::run(&account.app, &mut call).await;
    assert_eq!(answer.get_bool("success").ok(), Some(true), "{answer}");
    let test = account.row(Model::AmTestCases, "Wallet gives").await.expect("the test case");
    assert_eq!(of(&test), ("Wallet".to_owned(), "cloud/".to_owned()));
    // Its own class moves to another folder : it follows.
    account.sync(&[SyncType::UtilityClasses]).await;
    account.edit(&path(cloud, "Wallet"), "folderPath: cloud/", "folderPath: shop/money/");
    assert!(account.send_folder(cloud).await.worked());
    let test = account.row(Model::AmTestCases, "Wallet gives").await.expect("the test case");
    assert_eq!(of(&test), ("Wallet".to_owned(), "shop/money/".to_owned()));

    // The end of the other class takes nothing of it, its own class takes it along.
    let remove = |class: Document| {
        let mut call = Call::new(Model::UtilityClasses, Operation::Remove);
        call.id = class.get("_id").map(to_text);
        call
    };
    let class = async |name: &str| account.row(Model::UtilityClasses, name).await.expect("the class");
    let mut call = remove(class("Purse").await);
    assert_eq!(generic::run(&account.app, &mut call).await.get_bool("success").ok(), Some(true));
    assert_eq!(account.names(Model::AmTestCases).await, ["Wallet gives"]);
    let mut call = remove(class("Wallet").await);
    assert_eq!(generic::run(&account.app, &mut call).await.get_bool("success").ok(), Some(true));
    assert!(account.names(Model::AmTestCases).await.is_empty());
    account.ends().await;
}

/// A folder with two YAML files : the one with its name counts, and when none has it nothing is saved. The item keeps what
/// it has.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_folder_with_two_yaml_files_is_no_empty_item() {
    let Some(mut account) = Account::new("sent_two_yaml").await else { return };
    account.disk = typed_in();
    for folder in [CLASS, API] {
        assert!(account.send_folder(folder).await.worked());
    }
    let yaml = account.disk[API_YAML].clone();
    let other = format!("{API}/balance copy.yaml");
    account.disk.insert(other.clone(), yaml.replace("name: balance", "name: other"));
    assert!(account.send_folder(API).await.worked());
    assert_eq!(account.names(Model::CustomApis).await, ["balance"]);

    let kept = account.disk.remove(API_YAML).expect("the YAML");
    account.disk.insert(format!("{API}/balance (1).yaml"), kept);
    let answer = account.send_folder(API).await;
    assert_eq!(answer.failed, [API], "{answer:?}");
    assert!(answer.errors[0].contains("more than one YAML, and none of them is `balance.yaml`"), "{answer:?}");
    let api = account.row(Model::CustomApis, "balance").await.expect("it keeps what it has");
    assert_eq!(api.get_str("path").ok(), Some("/balance"));
    account.ends().await;
}
