//! The product tour of the admin panel over real sockets : who is asked at the first sign in, what a person keeps of the
//! tour and who can read it, that it never reaches git, what the facts say of an account, and the clean start. Its proof :
//! an account made with the sample data, once cleaned, holds what an account made without it holds, collection by
//! collection.
//!
//! The tests need what a server needs (`tests/common`) : they do nothing without it.

#![expect(clippy::expect_used, reason = "a test says what it expects")]

use std::collections::BTreeMap;
use std::time::Duration;

use bson::{Document, doc, oid::ObjectId};
use http::Method;
use serde_json::{Value, json};

mod common;

use common::{COMMUNICATION, Installation, Panel, TOKEN, for_the_way, seeded_repository, serve_git, short};

/// What the admin panel reads each time it loads, `installedBy` (how the server was installed) among it.
const BACKEND_SETTINGS: &str = "/api/sites/instances/settings/backend-settings";

/// A text the panel was sent encrypted for the way (`passCommunication`), as it is.
fn from_the_way(sent: &str) -> String {
    am_crypto::passphrase::decrypt(am_crypto::passphrase::Cipher::Aes, sent, COMMUNICATION)
        .unwrap_or_else(|_| sent.to_owned())
}

/// A route of the tour, with the token of the process.
async fn tour(panel: &Panel, api_path: &str, name: &str, body: &Value) -> Value {
    panel.data(Method::POST, &format!("/api/sites/product-tour/{api_path}/{name}"), Some(body)).await
}

/// The status and the answer of a route of the tour, with a token of a person.
async fn tour_as(panel: &Panel, token: &str, api_path: &str, name: &str, body: &Value) -> (u16, Value) {
    panel.ask_as(Some(token), Method::POST, &format!("/api/sites/product-tour/{api_path}/{name}"), Some(body)).await
}

/// The first administrator, once the start of the server is over : it ends by making the default secrets accounts lack, so
/// a person made at that moment could get two.
async fn first_admin(installation: &mut Installation) -> Value {
    let admin = installation.first_admin().await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    admin
}

/// The token of a person who signs in (the token of the process stands for the captcha).
async fn sign_in(panel: &Panel, email: &str, password: &str) -> String {
    let body = json!({ "email": email, "password": for_the_way(password), "captcha": TOKEN });
    let (status, answer) = panel.ask_as(None, Method::POST, "/api/sites/users/login", Some(&body)).await;
    assert_eq!(status, 200, "{}", short(&answer));
    answer["data"]["accessToken"].as_str().map(str::to_owned).unwrap_or_else(|| panic!("a token : {}", short(&answer)))
}

/// A new person of a kind, made as the panel makes it. Gives it as the database answers.
async fn person(panel: &Panel, kind: &str, name: &str, more: Value) -> Value {
    let email = format!("{name}@example.com");
    let mut body = json!({
        "name": name, "email": email, "apiPath": name, "userType": kind, "active": true,
        "password": for_the_way("Password_123456"),
    });
    if let (Some(body), Some(more)) = (body.as_object_mut(), more.as_object()) {
        body.extend(more.clone());
    }
    panel.data(Method::POST, "/api/sites/users", Some(&body)).await
}

/// What the database keeps of a person.
async fn stored_person(installation: &Installation, email: &str) -> Document {
    let users = installation.store.database().collection::<Document>("am_users");
    users.find_one(doc! { "email": email }).await.expect("a read").unwrap_or_else(|| panic!("{email} is not kept"))
}

/// The names of the collections of the installation which hold documents of an account, with what each holds of it. The
/// parts which differ between two accounts by nature are left out : ids, times, what names the account.
async fn holdings(installation: &Installation, account: ObjectId) -> BTreeMap<String, Vec<String>> {
    let database = installation.store.database();
    let names = database.list_collection_names().await.expect("the collections");
    let mut holdings = BTreeMap::new();
    for name in names {
        // The people and the marks of what the server is doing are compared on their own.
        if ["am_users", "am_logs", "am_system_logs"].contains(&name.as_str()) {
            continue;
        }
        let collection = database.collection::<Document>(&name);
        let text = account.to_hex();
        let filter = doc! { "$or": [{ "user": account }, { "user": text }] };
        let mut cursor = collection.find(filter).await.expect("a read");
        let mut held = Vec::new();
        while cursor.advance().await.expect("a document") {
            let document: Document = cursor.deserialize_current().expect("a document");
            held.push(label(&name, &document));
        }
        held.sort();
        if !held.is_empty() {
            holdings.insert(name, held);
        }
    }
    holdings
}

/// What says which document it is : the fields which name it, not the ones which differ for every account.
fn label(collection: &str, document: &Document) -> String {
    let text = |name: &str| document.get_str(name).unwrap_or_default().to_owned();
    let names = ["name", "path", "instanceName", "databaseName", "collectionName", "username"];
    let named: Vec<String> = names.iter().map(|name| text(name)).filter(|text| !text.is_empty()).collect();
    format!("{collection}:{}", named.join("/"))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn who_is_asked_and_what_a_person_keeps() {
    let Some(mut installation) = Installation::start("product_tour_state", &[]).await else { return };
    let admin = first_admin(&mut installation).await;
    let panel = &installation.panel;
    let api_path = admin["apiPath"].as_str().expect("a path").to_owned();

    // The default admin is asked, the root user is not : it has no path, and goes by its token.
    let state = tour(panel, &api_path, "state", &json!({})).await;
    assert_eq!(state["productTour"], json!({ "ask": true }), "{}", short(&state));
    let root = installation.root().await;
    assert!(root.get("productTour").is_none(), "{}", short(&root));

    // A new admin and a new developer are asked once. Git does not make people asked : a person made by a pull does not
    // go through this path, as `skipDefaultCreation` says.
    let ada = person(panel, "ADMIN", "ada", json!({ "insertDefaultData": false })).await;
    let ada_id = ada["_id"].as_str().expect("an id").to_owned();
    let dev = person(panel, "DEVELOPER", "dev", json!({ "user": ada_id, "insertDefaultData": false })).await;
    let skipped = person(panel, "ADMIN", "skipped", json!({ "skipDefaultCreation": true })).await;
    assert_eq!(tour(panel, "ada", "state", &json!({})).await["productTour"], json!({ "ask": true }));
    assert_eq!(tour(panel, "dev", "state", &json!({})).await["productTour"], json!({ "ask": true }));
    assert_eq!(tour(panel, "skipped", "state", &json!({})).await["productTour"], json!({}), "{}", short(&skipped));
    assert!(dev["_id"].is_string());

    // A person made before the tour has nothing, so it is never asked.
    let users = installation.store.database().collection::<Document>("am_users");
    users
        .update_one(doc! { "email": "ada@example.com" }, doc! { "$unset": { "productTour": "" } })
        .await
        .expect("a write");
    let answer = tour(panel, "ada", "state", &json!({})).await;
    assert_eq!(answer["productTour"], json!({}), "{}", short(&answer));

    // A save writes the keys it names, one by one.
    tour(panel, "ada", "save", &json!({ "ask": false, "current": "first-call" })).await;
    let saved = tour(
        panel,
        "ada",
        "save",
        &json!({ "steps": { "clean-start": "SKIPPED" }, "pick": { "instance": "mongodb", "database": "shop", "table": "products" } }),
    )
    .await;
    let wanted = json!({
        "ask": false, "current": "first-call", "steps": { "clean-start": "SKIPPED" },
        "pick": { "instance": "mongodb", "database": "shop", "table": "products" },
    });
    assert_eq!(saved["productTour"], wanted, "{}", short(&saved));
    tour(panel, "ada", "save", &json!({ "steps": { "clean-start": "DONE" } })).await;
    let state = tour(panel, "ada", "state", &json!({})).await;
    assert_eq!(state["productTour"]["steps"], json!({ "clean-start": "DONE" }));
    assert_eq!(state["productTour"]["ask"], json!(false), "the keys a save does not name stay");

    // What a save refuses.
    let path = "/api/sites/product-tour/ada/save";
    for body in [
        json!({ "password": "x" }),
        json!({ "steps": { "a.b": "DONE" } }),
        json!({ "steps": { "first-call": "LATER" } }),
        json!({ "off": "yes" }),
        json!({ "pick": { "server": "x" } }),
    ] {
        let (status, answer) = panel.ask(Method::POST, path, Some(&body)).await;
        assert_eq!(answer["success"], json!(false), "{body} : {status} {}", short(&answer));
    }
    let many: serde_json::Map<String, Value> = (0..301).map(|at| (format!("s{at}"), json!("DONE"))).collect();
    let (_, answer) = panel.ask(Method::POST, path, Some(&json!({ "steps": many }))).await;
    assert_eq!(answer["success"], json!(false), "too many steps : {}", short(&answer));

    // A person reads and writes its own state only. A second person is refused, by its path and by what it can name.
    let ada_token = sign_in(panel, "ada@example.com", "Password_123456").await;
    let dev_token = sign_in(panel, "dev@example.com", "Password_123456").await;
    let (status, answer) = tour_as(panel, &ada_token, "ada", "state", &json!({})).await;
    assert_eq!((status, answer["data"]["productTour"]["current"].clone()), (200, json!("first-call")));
    let (status, answer) = tour_as(panel, &dev_token, "ada", "state", &json!({})).await;
    assert_eq!(status, 403, "{}", short(&answer));
    let (status, answer) = tour_as(panel, &dev_token, "ada", "save", &json!({ "off": true })).await;
    assert_eq!(status, 403, "{}", short(&answer));
    let (status, answer) = tour_as(panel, &ada_token, "dev", "clean-start", &json!({})).await;
    assert_eq!(status, 403, "{}", short(&answer));
    let (status, answer) = panel.ask_as(None, Method::POST, path, Some(&json!({ "off": true }))).await;
    assert_eq!(status, 401, "{}", short(&answer));

    // The root user has a state of its own, by its token, whatever the path says.
    let root_email = root["email"].as_str().expect("an email").to_owned();
    let defaults = include_str!("../../am-core/assets/standalone/default-users.json");
    let defaults: Value = serde_json::from_str(defaults).expect("the default users");
    let root_password = defaults
        .as_array()
        .and_then(|users| users.iter().find(|user| user["userType"] == json!("ROOT")))
        .and_then(|user| user["password"].as_str())
        .expect("the password of the root user");
    let root_token = sign_in(panel, &root_email, root_password).await;
    let (status, answer) =
        tour_as(panel, &root_token, "root", "save", &json!({ "steps": { "root-dashboard": "DONE" } })).await;
    assert_eq!(status, 200, "{}", short(&answer));
    let (_, answer) = tour_as(panel, &root_token, "root", "state", &json!({})).await;
    assert_eq!(answer["data"]["productTour"]["steps"], json!({ "root-dashboard": "DONE" }));
    assert!(stored_person(&installation, &root_email).await.get_document("productTour").is_ok());

    // A save of the person through its own routes takes nothing back, and can not write the tour.
    let before = tour(panel, "ada", "state", &json!({})).await;
    let mut whole = panel.data(Method::GET, &format!("/api/sites/users/{ada_id}"), None).await;
    whole["productTour"] = json!({ "off": true, "steps": { "hacked": "DONE" } });
    whole["name"] = json!("Ada again");
    if let Some(whole) = whole.as_object_mut() {
        whole.remove("password");
    }
    panel.data(Method::PUT, &format!("/api/sites/users/{ada_id}"), Some(&whole)).await;
    let (status, answer) = panel
        .ask(
            Method::PUT,
            &format!("/api/sites/users/{ada_id}"),
            Some(&json!({ "productTour.off": true, "name": "Ada" })),
        )
        .await;
    assert_eq!(status, 200, "{}", short(&answer));
    assert_eq!(tour(panel, "ada", "state", &json!({})).await["productTour"], before["productTour"]);
    let kept = stored_person(&installation, "ada@example.com").await;
    assert_eq!(kept.get_str("name").ok(), Some("Ada"), "the rest of the save is saved");

    installation.end().await;
}

/// The state of a person is no change of its account : git has nothing to commit after a finished step, and a commit
/// never holds it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_tour_never_reaches_git() {
    let Some(mut installation) = Installation::start("product_tour_git", &[]).await else { return };
    let served = seeded_repository(installation.folder.path());
    let repository = served.join("account.git");
    let git_port = serve_git(served).await;
    let admin = installation.first_admin().await;
    let panel = &installation.panel;
    let (user, api_path) = (admin["_id"].as_str().expect("an id"), admin["apiPath"].as_str().expect("a path"));
    let url = format!("http://tester:secret@127.0.0.1:{git_port}/account.git");
    let git_of_user = json!({ "gitUrlWithCredentials": for_the_way(&url), "gitBranch": "main", "gitCommitUserEmail": "committer@example.com" });
    panel.data(Method::PUT, &format!("/api/sites/users/{user}"), Some(&git_of_user)).await;
    tour(panel, api_path, "save", &json!({ "steps": { "first-call": "DONE" }, "ask": false })).await;

    let (status, answer) = panel
        .git(api_path, "commit-changes-to-branch", &json!({ "commitMessage": "everything", "commitItems": [] }))
        .await;
    assert_eq!(status, 200, "{}", short(&answer));
    let (_, clean) = panel.git(api_path, "get-git-status", &json!({})).await;
    assert_eq!(clean["data"].as_array().map(Vec::len), Some(0), "nothing left : {}", short(&clean));

    // A finished step leaves git status clean.
    tour(panel, api_path, "save", &json!({ "steps": { "make-table": "DONE" }, "off": true, "current": "make-table" }))
        .await;
    let (_, after) = panel.git(api_path, "get-git-status", &json!({})).await;
    assert_eq!(after["data"].as_array().map(Vec::len), Some(0), "a step is no change : {}", short(&after));

    // Nothing of what was committed names it.
    let found = std::process::Command::new("git")
        .args(["grep", "-l", "productTour", "main"])
        .current_dir(&repository)
        .output()
        .expect("git runs");
    assert_eq!(String::from_utf8_lossy(&found.stdout), "");

    installation.end().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_facts_say_what_an_account_has() {
    let Some(mut installation) = Installation::start("product_tour_facts", &[]).await else { return };
    let admin = first_admin(&mut installation).await;
    let panel = &installation.panel;
    let api_path = admin["apiPath"].as_str().expect("a path").to_owned();
    let facts = |api_path: String| async move {
        tour(panel, &api_path, "state", &json!({ "facts": true })).await["facts"].clone()
    };

    // A new account : only the sample data, as the sample. It has no instance : the sample data of a database comes
    // with a database (the Database Installer).
    let sample = facts(api_path.clone()).await;
    assert_eq!(sample["launchpad"], json!(false));
    assert_eq!(sample["gitConnected"], json!(false));
    assert_eq!(sample["sampleItems"], json!(11), "{}", short(&sample));
    assert_eq!(sample["instances"], json!([]), "{}", short(&sample));
    assert_eq!(sample["counts"]["tables"], json!({ "own": 0, "sample": 0, "tour": 0 }));
    assert_eq!(sample["tourData"], json!([]), "a new account has no tour data");
    assert_eq!(sample["counts"]["customApis"], json!({ "own": 0, "sample": 8 }));
    assert_eq!(sample["counts"]["hooks"], json!({ "own": 0, "sample": 0 }));
    assert_eq!(sample["counts"]["groups"], json!({ "own": 1, "sample": 0 }), "the default group is no sample");
    assert_eq!(sample["counts"]["authProviders"], json!({ "own": 0, "sample": 1 }));
    assert_eq!(sample["tables"], json!([]));

    // An empty account.
    person(panel, "ADMIN", "empty", json!({ "insertDefaultData": false })).await;
    let empty = facts("empty".to_owned()).await;
    assert_eq!(empty["sampleItems"], json!(0));
    assert_eq!(empty["instances"], json!([]));
    assert_eq!(empty["counts"]["customApis"], json!({ "own": 0, "sample": 0 }));
    assert_eq!(empty["counts"]["apiUsers"], json!({ "own": 1, "sample": 0 }));

    // The password of the default API user : empty in a new default secret, set once the person types one there.
    let no_password = json!({ "user": true, "path": "common.apiUserPasswords.default", "set": false });
    assert_eq!(sample["apiPassword"], no_password, "{}", short(&sample));
    assert_eq!(empty["apiPassword"], no_password, "{}", short(&empty));
    let user = admin["_id"].as_str().expect("an id");
    let secret = panel
        .rows("secrets", user)
        .await
        .into_iter()
        .find(|secret| secret["isDefault"] == json!(true))
        .expect("the default secret");
    let code = from_the_way(secret["keysCode"].as_str().expect("its code"));
    assert_eq!(code.matches("default: '',").count(), 1, "the secret has one empty password : {code}");
    let id = secret["_id"].as_str().expect("an id");
    let typed = for_the_way(&code.replace("default: '',", "default: 'tour-pass',"));
    panel.data(Method::PUT, &format!("/api/sites/secrets/{id}"), Some(&json!({ "keysCode": typed }))).await;
    let set = facts(api_path.clone()).await;
    assert_eq!(set["apiPassword"], json!({ "user": true, "path": "common.apiUserPasswords.default", "set": true }));
    assert!(!set.to_string().contains("tour-pass"), "the password never leaves the server");
    assert_eq!(facts("empty".to_owned()).await["apiPassword"], no_password, "another account keeps its own");

    // What the person makes is its own, and comes first in the tables.
    let instance = json!({ "user": user, "name": "mine", "type": "MONGO_DB", "connectionString": "mongodb://127.0.0.1:1/x", "maxPoolConnections": 10, "active": true });
    panel.data(Method::POST, "/api/sites/instances", Some(&instance)).await;
    let schema = "import { EType, ISchemaType, ISchemaProperty } from 'types';\nconst schema: ISchemaType = {\n    _id: <ISchemaProperty>{ __type: EType.objectId, isPrimaryKey: true },\n};\nexport default schema;\n";
    let table = json!({ "user": user, "instanceName": "mine", "databaseName": "app", "collectionName": "orders", "propertiesCode": schema, "active": true });
    panel.data(Method::POST, "/api/sites/schemas", Some(&table)).await;
    let own = facts(api_path.clone()).await;
    assert_eq!(own["counts"]["tables"], json!({ "own": 1, "sample": 0, "tour": 0 }));
    let wanted = json!({
        "instance": "mine", "database": "app", "table": "orders", "sample": false, "relations": false, "tour": false,
    });
    assert_eq!(own["tables"][0], wanted);
    let instances = own["instances"].as_array().expect("instances");
    assert!(
        instances.iter().any(|one| one["name"] == json!("mine") && one["sample"] == json!(false)),
        "{}",
        short(&own)
    );
    assert_eq!(own["tables"].as_array().map(Vec::len), Some(1), "{}", short(&own));

    // A developer has its own account.
    let dev = person(panel, "DEVELOPER", "devfacts", json!({ "user": user })).await;
    assert!(dev["_id"].is_string());
    let of_dev = facts("devfacts".to_owned()).await;
    assert_eq!(of_dev["sampleItems"], json!(11));
    let of_admin = facts(api_path).await;
    assert_eq!(of_admin["counts"]["developers"], json!({ "own": 1, "sample": 0 }));

    installation.end().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn launchpad_is_said_by_its_token() {
    let token = ("AM_LOCAL_RUN_TOKEN", "a-token-long-enough-for-the-local-run-api");
    let Some(mut installation) = Installation::start("product_tour_launchpad", &[token]).await else { return };
    let admin = installation.first_admin().await;
    let api_path = admin["apiPath"].as_str().expect("a path");
    let facts = tour(&installation.panel, api_path, "state", &json!({ "facts": true })).await;
    assert_eq!(facts["facts"]["launchpad"], json!(true), "{}", short(&facts));
    // The admin panel suggests API Maker Launchpad only to a server that Launchpad does not run.
    let settings = installation.panel.data(Method::GET, BACKEND_SETTINGS, None).await;
    assert_eq!(settings["installedBy"], json!("launchpad"), "{}", short(&settings));

    // API Maker Cloud starts its servers with a token too, and its record is in their folder : whoever takes the tour there
    // has no Launchpad to go back to.
    let record = installation.folder.path().join("app/.amc-install.json");
    std::fs::write(&record, "{}").expect("the record of API Maker Cloud");
    let facts = tour(&installation.panel, api_path, "state", &json!({ "facts": true })).await;
    assert_eq!(facts["facts"]["launchpad"], json!(false), "{}", short(&facts));
    let settings = installation.panel.data(Method::GET, BACKEND_SETTINGS, None).await;
    assert_eq!(settings["installedBy"], json!("cloud"), "{}", short(&settings));
    installation.end().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_sample_data_is_listed_and_a_clean_start_removes_exactly_it() {
    let Some(mut installation) = Installation::start("product_tour_clean", &[]).await else { return };
    first_admin(&mut installation).await;
    let panel = &installation.panel;
    // A build of cargo, no Launchpad : the admin panel suggests nothing to the people who build API Maker.
    let settings = panel.data(Method::GET, BACKEND_SETTINGS, None).await;
    assert_eq!(settings["installedBy"], json!("source"), "{}", short(&settings));
    let with = person(panel, "ADMIN", "with", json!({})).await;
    let without = person(panel, "ADMIN", "without", json!({ "insertDefaultData": false })).await;
    let id_of = |person: &Value| ObjectId::parse_str(person["_id"].as_str().expect("an id")).expect("an id");
    let (with_id, without_id) = (id_of(&with), id_of(&without));

    // All 11 items are found on a new account, as they were made.
    let listed = tour(panel, "with", "sample-data", &json!({})).await;
    assert_eq!(listed["same"], json!(11), "{}", short(&listed));
    assert_eq!((listed["changed"].clone(), listed["kept"].clone()), (json!(0), json!(0)));
    assert_eq!(listed["items"].as_array().map(Vec::len), Some(11));

    // Rows of a database of the person are not touched : there is no row in the way of the check, only API Maker's
    // documents leave, which the comparison below says.
    let done = tour(panel, "with", "clean-start", &json!({})).await;
    assert_eq!(done["failed"], json!([]), "{}", short(&done));
    assert_eq!(done["kept"], json!([]), "{}", short(&done));
    assert_eq!(done["removed"].as_array().map(Vec::len), Some(11), "{}", short(&done));

    // The proof : the same items as an account made with the checkbox off.
    let cleaned = holdings(&installation, with_id).await;
    let plain = holdings(&installation, without_id).await;
    assert_eq!(cleaned, plain, "collection by collection");
    for model in ["am_secrets", "am_groups", "am_api_users"] {
        assert_eq!(cleaned.get(model).map(Vec::len), Some(1), "{model} stays : {cleaned:?}");
    }

    // The key of the sample script goes with it, and the person keeps what it did of the tour.
    let kept = stored_person(&installation, "with@example.com").await;
    let executed = kept.get_document("executedMigrationScripts").cloned().unwrap_or_default();
    assert!(!executed.contains_key("default_sample_migration"), "{kept}");
    let plain_person = stored_person(&installation, "without@example.com").await;
    let plain_executed = plain_person.get_document("executedMigrationScripts").cloned().unwrap_or_default();
    assert_eq!(executed, plain_executed);

    // Twice is safe : there is nothing left to remove, and nothing to say about it.
    let again = tour(panel, "with", "clean-start", &json!({})).await;
    assert_eq!(again, json!({ "removed": [], "kept": [], "failed": [] }), "{}", short(&again));
    assert_eq!(tour(panel, "with", "sample-data", &json!({})).await["items"], json!([]));

    installation.end().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn edited_items_go_too_and_what_the_person_made_stays() {
    let Some(mut installation) = Installation::start("product_tour_edited", &[]).await else { return };
    first_admin(&mut installation).await;
    let panel = &installation.panel;
    let account = person(panel, "ADMIN", "edits", json!({})).await;
    let user = account["_id"].as_str().expect("an id").to_owned();
    let database = installation.store.database();

    // An edited item, through its route, as a person edits it.
    let id = ObjectId::parse_str(&user).expect("an id");
    let of_account = doc! { "$or": [{ "user": id }, { "user": user.as_str() }] };
    let class = panel.rows("utility-classes", &user).await.into_iter().next().expect("the sample class");
    let class_id = class["_id"].as_str().expect("an id");
    let code = "class DefaultUtils {\n}\nconst temp = new DefaultUtils();\nexport = temp;";
    let edited = json!({ "name": class["name"], "folderPath": class["folderPath"], "utilityClassCode": code });
    panel.data(Method::PUT, &format!("/api/sites/utility-classes/{class_id}"), Some(&edited)).await;
    // A renamed item is the person's own.
    let apis = database.collection::<Document>("am_custom_apis");
    let filter = doc! { "$and": [of_account.clone(), { "path": "/default/server-info" }] };
    apis.update_one(filter, doc! { "$set": { "path": "/mine/server-info", "name": "Mine" } }).await.expect("a rename");

    let listed = tour(panel, "edits", "sample-data", &json!({})).await;
    assert_eq!(listed["changed"], json!(1), "{}", short(&listed));
    assert_eq!(listed["same"], json!(9), "{}", short(&listed));
    assert_eq!(listed["items"][0]["name"], json!("DefaultUtils"), "what was edited comes first");
    assert_eq!(listed["items"][0]["state"], json!("changed"));

    let done = tour(panel, "edits", "clean-start", &json!({})).await;
    assert_eq!(done["failed"], json!([]), "{}", short(&done));
    assert_eq!(done["removed"].as_array().map(Vec::len), Some(10));
    let left = panel.rows("functions", &user).await;
    assert_eq!(left.len(), 1, "{}", short(&Value::Array(left.clone())));
    assert_eq!(left[0]["name"], json!("Mine"));
    assert!(panel.rows("utility-classes", &user).await.is_empty(), "the edited one went");

    installation.end().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_sample_instance_stays_when_it_is_not_the_sample_any_more() {
    let Some(mut installation) = Installation::start("product_tour_instance", &[]).await else { return };
    first_admin(&mut installation).await;
    let panel = &installation.panel;
    let database = installation.store.database();
    let of = |person: &Value| ObjectId::parse_str(person["_id"].as_str().expect("an id")).expect("an id");
    let of_account = |id: ObjectId| doc! { "$or": [{ "user": id }, { "user": id.to_hex() }] };

    // A new account has no instance any more : the sample instance accounts got before is made as they had it.
    let sample_instance = |user: &str, connection: &str| {
        json!({
            "user": user, "name": "mongodb", "type": "MONGO_DB", "connectionString": connection,
            "connectionStringSandbox": "common.connectionString.mongodb", "maxPoolConnections": 10, "active": true,
        })
    };

    // Launchpad gave the name to a real database : it points elsewhere, and is not sample.
    let moved = person(panel, "ADMIN", "moved", json!({})).await;
    let moved_id = moved["_id"].as_str().expect("an id");
    let instance = sample_instance(moved_id, "common.connectionString.mongodb");
    panel.data(Method::POST, "/api/sites/instances", Some(&instance)).await;
    let instances = database.collection::<Document>("am_instances");
    instances
        .update_one(of_account(of(&moved)), doc! { "$set": { "connectionString": "common.connectionString.real" } })
        .await
        .expect("a write");
    let listed = tour(panel, "moved", "sample-data", &json!({})).await;
    assert_eq!(listed["kept"], json!(1), "{}", short(&listed));
    let done = tour(panel, "moved", "clean-start", &json!({})).await;
    assert_eq!(done["failed"], json!([]), "{}", short(&done));
    assert_eq!(done["kept"][0]["why"], json!("It does not point at the sample database any more."));
    assert_eq!(panel.rows("instances", moved["_id"].as_str().expect("an id")).await.len(), 1);
    let facts = tour(panel, "moved", "state", &json!({ "facts": true })).await;
    assert_eq!(facts["facts"]["sampleItems"], json!(0), "nothing is left to remove");
    assert_eq!(facts["facts"]["instances"][0]["sample"], json!(false));

    // A schema the person made on it keeps it.
    let used = person(panel, "ADMIN", "used", json!({})).await;
    let user = used["_id"].as_str().expect("an id").to_owned();
    panel
        .data(Method::POST, "/api/sites/instances", Some(&sample_instance(&user, "common.connectionString.mongodb")))
        .await;
    let schema = "import { EType, ISchemaType, ISchemaProperty } from 'types';\nconst schema: ISchemaType = {\n    _id: <ISchemaProperty>{ __type: EType.objectId, isPrimaryKey: true },\n};\nexport default schema;\n";
    let table = json!({ "user": user, "instanceName": "mongodb", "databaseName": "shop", "collectionName": "mine", "propertiesCode": schema, "active": true });
    panel.data(Method::POST, "/api/sites/schemas", Some(&table)).await;
    let done = tour(panel, "used", "clean-start", &json!({})).await;
    assert_eq!(done["failed"], json!([]), "{}", short(&done));
    assert_eq!(done["kept"].as_array().map(Vec::len), Some(1), "{}", short(&done));
    let why = done["kept"][0]["why"].as_str().expect("why");
    assert!(why.contains("mine"), "{why}");
    assert_eq!(panel.rows("instances", &user).await.len(), 1);
    let left = panel.rows("schemas", &user).await;
    assert_eq!(left.iter().map(|schema| schema["collectionName"].clone()).collect::<Vec<_>>(), [json!("mine")]);
    // Nothing else stayed : the instance is all that stays of the sample.
    assert_eq!(done["removed"].as_array().map(Vec::len), Some(11), "{}", short(&done));

    installation.end().await;
}
