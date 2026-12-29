//! Git from end to end, for every kind of item an account has.
//!
//! A server starts on a database of its own, as a new installation does : its first administrator gets the items
//! every new account gets, and the test adds an item of each kind those do not cover. The account is then pointed at
//! a repository `git http-backend` serves. Its items are committed and pushed, the database is changed behind the
//! back of the repository (items deleted, changed, added), and the branch is pulled : every row of every kind has
//! to be what it was when it was pushed, and the repository has to say that nothing differs.
//!
//! The test needs what such a server needs (`tests/common`), and git on the machine : it does nothing without them.
//!
//! ```sh
//! AM_TEST_MONGODB='mongodb://…/am_test?authSource=admin' AM_TEST_REDIS=127.0.0.1:6479 AM_TEST_SANDBOX_DOCKER=1 \
//!     cargo test -p am-server --test git_round_trip -- --nocapture
//! ```
//!
//! `AM_TEST_GIT_ITEMS=<n>` adds `n` more custom APIs, schedulers and groups : the run then says how long a commit and
//! a pull of an account of that size take.

#![expect(clippy::expect_used, reason = "a test says what it expects")]

use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Duration, Instant};

use http::Method;
use serde_json::{Value, json};

mod common;

use common::{Installation, Panel, for_the_way, git, seeded_repository, serve_git, short};

/// The models whose items are in the repository, with the folder of their part.
const KINDS: [(&str, &str); 22] = [
    ("instances", "instances"),
    ("schemas", "schemas"),
    ("groups", "groups"),
    ("api-users", "api_users"),
    ("functions", "custom_apis"),
    ("token-generators", "auth_providers"),
    ("am-events", "events"),
    ("web-socket-events", "web_socket_events"),
    ("instance-api-settings", "instance_api_settings"),
    ("instance-api-hooks", "instance_api_hooks"),
    ("instance-hooks", "instance_hooks"),
    ("database-hooks", "database_hooks"),
    ("collection-hooks", "collection_hooks"),
    ("system-api-settings", "system_api_settings"),
    ("system-api-hooks", "system_api_hooks"),
    ("schedulers", "schedulers"),
    ("utility-classes", "utility_classes"),
    ("log-profile", "log_profiles"),
    ("databases-migration", "database_migrations"),
    ("process-initializers", "process_initializers"),
    ("am-test-cases", "test_cases"),
    ("am-api-testing-states", "api_testing_states"),
];

/// The images of the sandboxes of the servers of these tests are their own : a server removes the images of its
/// repository no account of its database asks for, ten minutes after it starts (those of the other servers of the
/// machine, under the default name). Docker builds them from the layers it has.
const OWN_IMAGES: (&str, &str) = ("am__sandbox__imageName__sandboxNode", "am/sandbox-git-test-node");

/// A row without what every save makes anew (ids, dates, versions of the document), so two rows which hold the same
/// are the same.
fn essence(value: &Value) -> Value {
    match value {
        Value::Object(object) => Value::Object(
            object
                .iter()
                // A password is answered encrypted for the way, with a salt of its own each time.
                .filter(|(key, _)| {
                    !matches!(key.as_str(), "_id" | "createdAt" | "updatedAt" | "__v" | "id" | "password")
                })
                .map(|(key, value)| (key.clone(), essence(value)))
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.iter().map(essence).collect()),
        other => other.clone(),
    }
}

/// The changed files a status lists, each with the lines which differ : to say what a pull did not put back.
fn changes_of(status: &Value) -> String {
    let mut out = String::new();
    for change in status.as_array().into_iter().flatten() {
        out.push_str(&format!(
            "{} {}\n",
            change["gitStatus"].as_str().unwrap_or_default(),
            change["filePathOriginal"].as_str().unwrap_or_default()
        ));
        let (old, new) =
            (change["oldContent"].as_str().unwrap_or_default(), change["newContent"].as_str().unwrap_or_default());
        let (old, new): (Vec<&str>, Vec<&str>) = (old.lines().collect(), new.lines().collect());
        for line in old.iter().filter(|line| !new.contains(line)).take(12) {
            out.push_str(&format!("    - {line}\n"));
        }
        for line in new.iter().filter(|line| !old.contains(line)).take(12) {
            out.push_str(&format!("    + {line}\n"));
        }
    }
    out
}

/// Where two values differ, each place with what was there and what is there.
fn differences(was: &Value, is: &Value, at: &str, out: &mut Vec<String>) {
    let brief = |value: &Value| value.to_string().chars().take(160).collect::<String>();
    match (was, is) {
        (Value::Object(left), Value::Object(right)) => {
            for (key, value) in left {
                match right.get(key) {
                    Some(other) => differences(value, other, &format!("{at}.{key}"), out),
                    None => out.push(format!("{at}.{key} : gone, was {}", brief(value))),
                }
            }
            for (key, value) in right {
                if !left.contains_key(key) {
                    out.push(format!("{at}.{key} : new, is {}", brief(value)));
                }
            }
        }
        (Value::Array(left), Value::Array(right)) if left.len() == right.len() => {
            for (index, (value, other)) in left.iter().zip(right).enumerate() {
                differences(value, other, &format!("{at}[{index}]"), out);
            }
        }
        _ if was != is => out.push(format!("{at} : was {} is {}", brief(was), brief(is))),
        _ => {}
    }
}

/// What tells a row of a model from the other rows of its account : its guid, which a pull keeps.
fn key_of(row: &Value) -> String {
    row["guid"].as_str().map(str::to_owned).unwrap_or_else(|| row["name"].to_string())
}

/// Every row of every kind of an account, by its model and its key, without what a save makes anew.
async fn snapshot(panel: &Panel, user: &str) -> BTreeMap<String, BTreeMap<String, Value>> {
    let mut all = BTreeMap::new();
    for (model, _) in KINDS {
        let rows = panel.rows(model, user).await;
        let rows: BTreeMap<String, Value> = rows.iter().map(|row| (key_of(row), essence(row))).collect();
        all.insert(model.to_owned(), rows);
    }
    all
}

/// How many states of the API testing page of an account have a name.
async fn states_named(panel: &Panel, user: &str, name: &str) -> usize {
    panel.rows("am-api-testing-states", user).await.iter().filter(|state| state["name"] == json!(name)).count()
}

/// The bytes of a file which is no text, for an SSR website : the branch has to keep them as they are.
const PIXEL: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0xFF, 0xFE, 0x80];

/// The SSR websites of an account, by their names : what `website.yaml` says of each, the hash of each of its files,
/// and what is wrong with it.
async fn websites_of(panel: &Panel, api_path: &str) -> BTreeMap<String, Value> {
    let listed = panel.data(Method::POST, &format!("/api/sites/ssr/{api_path}/list"), Some(&json!({}))).await;
    let mut all = BTreeMap::new();
    for website in listed.as_array().into_iter().flatten() {
        let got = panel
            .data(Method::POST, &format!("/api/sites/ssr/{api_path}/get"), Some(&json!({ "website": website["_id"] })))
            .await;
        let files: BTreeMap<String, Value> = got["files"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|file| (file["path"].as_str().unwrap_or_default().to_owned(), file["hash"].clone()))
            .collect();
        all.insert(
            got["name"].as_str().unwrap_or_default().to_owned(),
            json!({ "title": got["title"], "description": got["description"], "template": got["template"], "active": got["active"], "files": files, "problems": got["problems"] }),
        );
    }
    all
}

/// [`snapshot`] once a pull is over for good : the declarations of the utility classes are made again a moment after
/// the pull answered.
async fn snapshot_after_pull(panel: &Panel, user: &str) -> BTreeMap<String, BTreeMap<String, Value>> {
    let declared = |all: &BTreeMap<String, BTreeMap<String, Value>>| {
        all["utility-classes"]
            .values()
            .all(|class| class["utilityClassCodeTD"].as_str().is_some_and(|declared| declared.contains("declare ")))
    };
    let started = Instant::now();
    loop {
        let all = snapshot(panel, user).await;
        if declared(&all) {
            return all;
        }
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "the declarations of the utility classes were not made again after the pull"
        );
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
}

/// Every row of every kind is what it was : the same items, each with the same values.
fn assert_same(
    was: &BTreeMap<String, BTreeMap<String, Value>>,
    is: &BTreeMap<String, BTreeMap<String, Value>>,
    when: &str,
) {
    let mut different = Vec::new();
    for (model, _) in KINDS {
        let (was, is) = (&was[model], &is[model]);
        assert_eq!(was.keys().collect::<Vec<_>>(), is.keys().collect::<Vec<_>>(), "the items of '{model}' {when}");
        for (key, row) in was {
            differences(row, &is[key], &format!("{model} '{}'", row["name"].as_str().unwrap_or(key)), &mut different);
        }
    }
    assert!(different.is_empty(), "{} values differ {when} :\n{}", different.len(), different.join("\n"));
}

const HELLO: &str = "import * as T from 'types';\nasync function main(g: T.IAMGlobal) {\n    return { hello: 'world' };\n};\nmodule.exports = main;";

/// A hook as the panel sends it : with an id of its own.
fn hook(name: &str) -> Value {
    json!({ "_id": bson::oid::ObjectId::new().to_hex(), "name": name, "isActive": true, "hookCode": format!("import * as T from 'types';\nasync function main(g: T.IAMGlobal) {{\n    g.shared.{name} = true;\n}};\nmodule.exports = main;") })
}

/// An item of each kind the items of a new account do not cover.
fn more_items(user: &str, instance: &str, custom_api: &str) -> Vec<(&'static str, Value)> {
    let settings = "import * as T from 'types';\nlet settings: T.IInstanceApiSettingsTypes = {\n    enableCaching: false,\n    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,\n};\nmodule.exports = settings;";
    let system_settings = "import * as T from 'types';\nlet systemApi: T.ISystemApiSettingsTypes = {\n    enableCaching: false,\n    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,\n};\nmodule.exports = systemApi;";
    vec![
        (
            "schedulers",
            json!({
                "user": user, "name": "nightly report", "label": "nightly report", "active": true, "isActive": false, "isRunning": false,
                "intervalArr": [{ "timeZone": "Asia/Calcutta", "timeInterval": "0 0 2 * * *", "customInterval": null, "active": true }],
                "schedulerCode": HELLO,
                "versions": [
                    { "version": "-1", "name": "Original", "apiCodeStr": HELLO, "isActive": false, "preHooks": [], "postHooks": [] },
                    { "version": "1.0.0", "name": "v1", "apiCodeStr": HELLO, "isActive": true },
                ],
            }),
        ),
        (
            "instance-api-settings",
            json!({ "user": user, "instanceName": instance, "databaseName": "shop", "collectionName": "customers", "apiId": "__COLLECTION_SETTINGS__", "instanceApiSettingCode": settings }),
        ),
        (
            "instance-api-hooks",
            json!({ "user": user, "instanceName": instance, "databaseName": "shop", "collectionName": "customers", "apiId": "SCHEMA_GET_ALL", "active": true, "preHooks": [hook("before")], "postHooks": [hook("after")] }),
        ),
        ("system-api-settings", json!({ "user": user, "apiId": "ENCRYPT_DATA", "sysApiSettingCode": system_settings })),
        (
            "system-api-hooks",
            json!({ "user": user, "apiId": "GET_REDIS_KEY", "active": true, "preHooks": [hook("guard")], "postHooks": [] }),
        ),
        (
            "log-profile",
            json!({
                "user": user, "name": "events only", "isDefault": false, "active": true,
                "supportedApiLog": {}, "functionsLog": {}, "systemApisLog": {}, "eventLog": {}, "schedulersLog": {},
                "apisRegex": { "allInstances": false, "allDatabases": false, "allCollections": false, "allApis": false, "allFunctions": false, "allSystemApis": false, "allEvents": true, "allSchedulers": false },
                "queryParams": { "instanceNames": [], "databaseNames": [], "collectionNames": [], "supportedApiNames": [], "customApiNames": [], "systemApiNames": [], "eventNames": [], "schedulersNames": [] },
            }),
        ),
        (
            "process-initializers",
            json!({ "user": user, "name": "warm caches", "order": 1, "active": true, "processInitializerCode": HELLO }),
        ),
        (
            "am-test-cases",
            json!({
                "user": user, "name": "hello is answered", "testCaseType": "CUSTOM_APIS", "customApiName": custom_api, "testCaseDescription": "",
                "testCaseCode": "import * as T from 'types';\nimport * as assert from 'node:assert';\nmodule.exports = [{\n    name: 'adds',\n    code: async (g: T.IAMGlobal) => {\n        assert.equal(1 + 1, 2);\n    },\n}];",
                "mocks": [],
            }),
        ),
        (
            "am-api-testing-states",
            json!({
                "user": user, "name": "customers of a city", "kind": "SAVED", "scope": "SHARED", "apiCategory": "CUSTOM_APIS", "targetKey": format!("CUSTOM_APIS|{custom_api}"),
                "apiName": custom_api, "requestMethod": "GET", "headers": [], "params": [], "queryParams": [{ "key": "city", "value": "Surat" }], "reqBody": "{}",
                "code": "// nothing", "response": { "status": 200, "statusText": "OK", "head": "{\n  \"success\": true\n}" },
            }),
        ),
    ]
}

/// The files of the branch of a repository, as git has them.
fn files_of(bare: &Path, scratch: &Path, name: &str) -> BTreeMap<String, Vec<u8>> {
    let out = scratch.join(name);
    let _ = std::fs::remove_dir_all(&out);
    git(scratch, &["clone", "--quiet", "--branch", "main", bare.to_str().expect("a path"), name]);
    let listed = git(&out, &["ls-files", "-z"]);
    listed
        .split('\0')
        .filter(|path| !path.is_empty())
        .map(|path| (path.to_owned(), std::fs::read(out.join(path)).expect("a file of the branch")))
        .collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn every_kind_of_item_is_pushed_and_pulled_back_as_it_was() {
    if !std::process::Command::new("git").arg("--version").output().is_ok_and(|output| output.status.success()) {
        eprintln!("git is not on this machine : skipped");
        return;
    }
    let Some(mut installation) = Installation::start("git_round_trip", &[OWN_IMAGES]).await else { return };
    let served = seeded_repository(installation.folder.path());
    let bare = served.join("account.git");
    let git_port = serve_git(served).await;

    // The first administrator of the installation, with everything a new account gets.
    let started = Instant::now();
    let admin = installation.first_admin().await;
    eprintln!("the first administrator and its items were there after {:.1?}", started.elapsed());
    let (panel, store, folder) = (&installation.panel, &installation.store, installation.folder.path().to_path_buf());
    let user = admin["_id"].as_str().expect("an id").to_owned();
    let api_path = admin["apiPath"].as_str().expect("a path").to_owned();
    panel.sample_items(&user).await;
    let instance = panel
        .rows("instances", &user)
        .await
        .first()
        .and_then(|instance| instance["name"].as_str().map(str::to_owned))
        .expect("the sample instance");

    // An item of every kind the new account does not have yet.
    let custom_api = panel
        .rows("functions", &user)
        .await
        .first()
        .and_then(|api| api["name"].as_str().map(str::to_owned))
        .expect("a sample custom API");
    for (model, body) in more_items(&user, &instance, &custom_api) {
        panel.data(Method::POST, &format!("/api/sites/{model}"), Some(&body)).await;
    }
    // What a person recorded for itself on the API testing page, for an API which stays : no repository has it, and a
    // pull which takes the API away to save it again must leave it alone.
    let kept_api = panel.rows("functions", &user).await.last().cloned().expect("a custom API");
    let state_of = |name: &str, kind: &str, api: &Value| {
        json!({
            "user": user, "name": name, "kind": kind, "scope": "PERSONAL", "apiCategory": "CUSTOM_APIS", "apiGuid": api["guid"],
            "targetKey": format!("CUSTOM_APIS|{}", api["name"].as_str().unwrap_or_default()), "apiName": api["name"], "requestMethod": "GET",
            "headers": [], "params": [], "queryParams": [], "reqBody": "{}", "code": "", "response": { "status": 200, "head": "{}" },
        })
    };
    panel
        .data(Method::POST, "/api/sites/am-api-testing-states", Some(&state_of("my own request", "SAVED", &kept_api)))
        .await;
    panel
        .data(Method::POST, "/api/sites/am-api-testing-states", Some(&state_of("what I ran last", "AUTO", &kept_api)))
        .await;
    // An API user with a password of its own, as an installation of before passwords had to be in the secret has it :
    // the repository keeps it encrypted for the database. No request can make one any more.
    let group = panel
        .rows("groups", &user)
        .await
        .first()
        .and_then(|group| group["name"].as_str().map(str::to_owned))
        .expect("the default group");
    let with_password = json!({ "user": user, "name": "Reports", "username": "reports", "password": for_the_way("the password of reports"), "apiUserPasswordPath": "common.apiUserPasswords.default", "groupNames": [group] });
    let (status, answer) = panel.ask(Method::POST, "/api/sites/api-users", Some(&with_password)).await;
    assert_eq!(status, 400, "a request types no password : {}", short(&answer));
    let without_a_key = json!({ "user": user, "name": "Reports", "username": "reports", "groupNames": [group] });
    let (status, answer) = panel.ask(Method::POST, "/api/sites/api-users", Some(&without_a_key)).await;
    assert_eq!(status, 400, "a request names the key of the secret : {}", short(&answer));
    let by_key = json!({ "user": user, "name": "Reports", "username": "reports", "apiUserPasswordPath": "common.apiUserPasswords.default", "groupNames": [group] });
    let reports = panel.data(Method::POST, "/api/sites/api-users", Some(&by_key)).await;
    assert_eq!(
        reports["enablePasswordPath"],
        json!(true),
        "the key of the secret is where the password is : {reports}"
    );
    let id = bson::oid::ObjectId::parse_str(reports["_id"].as_str().expect("an id")).expect("an id");
    let kept =
        am_crypto::fixed_iv::encrypt("the password of reports", "0123456789abcdef0123456789abcdef").expect("encrypted");
    store
        .database()
        .collection::<bson::Document>("am_api_users")
        .update_one(
            bson::doc! { "_id": id },
            bson::doc! { "$set": { "password": kept, "enablePasswordPath": false }, "$unset": { "apiUserPasswordPath": 1 } },
        )
        .await
        .expect("an API user of before");
    let token_of_reports = || async {
        let (status, answer) = panel
            .ask(
                Method::POST,
                &format!("/api/system-api/{api_path}/token"),
                Some(&json!({ "u": "reports", "p": "the password of reports" })),
            )
            .await;
        (status, answer["data"]["token"].as_str().is_some_and(|token| !token.is_empty()))
    };
    assert_eq!(token_of_reports().await, (200, true), "the API user signs in with its password");
    // The report of the security of the account, with a finding the account accepts : the repository keeps what was
    // accepted.
    let report = panel
        .data(
            Method::POST,
            &format!("/api/sites/am-security-reports/{api_path}/scan"),
            Some(&json!({ "includeLiveCatalog": false })),
        )
        .await;
    let finding = report["findings"]
        .as_array()
        .and_then(|findings| findings.iter().find(|finding| finding["status"] == json!("OPEN")))
        .and_then(|finding| finding["key"].as_str().map(str::to_owned))
        .expect("a new account has a finding which is open");
    let skip =
        json!({ "findingKey": finding, "kind": "SKIP", "params": { "reason": "Accepted for the test of git." } });
    let skipped =
        panel.data(Method::POST, &format!("/api/sites/am-security-reports/{api_path}/action"), Some(&skip)).await;
    assert_eq!(skipped["report"]["skipped"][&finding]["reason"], json!("Accepted for the test of git."));
    let accepted = |report: &Value| {
        let status = report["findings"]
            .as_array()
            .and_then(|findings| findings.iter().find(|one| one["key"] == json!(finding)))
            .map(|one| one["status"].clone());
        (report["skipped"][&finding]["reason"].clone(), status.unwrap_or(Value::Null))
    };
    // A setting of the account itself : where its APIs may be called from.
    let origins = json!(["https://one.example.com", "https://two.example.com"]);
    let mut settings = panel.data(Method::GET, &format!("/api/sites/users/{user}"), None).await["settings"].clone();
    settings["allowedOrigins"] = origins.clone();
    panel.data(Method::PUT, &format!("/api/sites/users/{user}"), Some(&json!({ "settings": settings }))).await;
    let origins_of_account = || async {
        panel.data(Method::GET, &format!("/api/sites/users/{user}"), None).await["settings"]["allowedOrigins"].clone()
    };
    assert_eq!(origins_of_account().await, origins);
    // An SSR website made from a template, with a file which is no text.
    let ssr = |name: &str| format!("/api/sites/ssr/{api_path}/{name}");
    let made = panel
        .data(Method::POST, &ssr("create"), Some(&json!({ "name": "shop", "title": "Calm Home", "template": "shop" })))
        .await;
    assert_eq!(made["problems"], json!([]), "the template builds without a problem");
    let shop = made["_id"].clone();
    let pixel = json!({ "website": shop, "path": "public/pixel.png", "base64": am_value::base64::encode(PIXEL) });
    panel.data(Method::POST, &ssr("save-file"), Some(&pixel)).await;
    // More of them, to see what an account of some size costs.
    let extra: usize = std::env::var("AM_TEST_GIT_ITEMS").ok().and_then(|count| count.parse().ok()).unwrap_or(0);
    for at in 0..extra {
        let info = format!(
            "import * as T from 'types';\nlet customApi: T.ICustomApiSettingsTypes = {{\n    name: 'load_{at}',\n    label: 'load_{at}',\n    path: '/load_{at}',\n    enableCaching: false,\n    requestMethod: T.ERequestMethod.GET,\n    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,\n}};\nmodule.exports = customApi;"
        );
        panel
            .data(
                Method::POST,
                "/api/sites/functions",
                Some(&json!({ "user": user, "apiDocs": "", "functionBasicInfo": info, "functionCode": HELLO })),
            )
            .await;
        let all = json!({ "allInstances": true, "allDatabases": true, "allCollections": true, "allInstanceApis": true, "allFields": true, "allCustomApis": true, "allSystemApis": true, "allEvents": true, "allSchedulers": true, "allWebSocketEvents": true });
        panel
            .data(
                Method::POST,
                "/api/sites/groups",
                Some(&json!({ "user": user, "name": format!("load_{at}"), "active": true, "apisRegex": all })),
            )
            .await;
    }
    let counts = |all: &BTreeMap<String, BTreeMap<String, Value>>| {
        all.iter().map(|(model, rows)| format!("{model}={}", rows.len())).collect::<Vec<_>>().join(" ")
    };
    // The second factor of the person and a webhook of the engine belong to this server : neither reaches the repository.
    let users = store.database().collection::<bson::Document>("am_users");
    let person = bson::doc! { "_id": bson::oid::ObjectId::parse_str(&user).expect("an id") };
    let second_factor = bson::doc! { "totpEnabled": true, "totpSecret": "THETOTPSECRETOFTHETEST", "recoveryCodes": ["THERECOVERYCODEOFTHETEST"] };
    users.update_one(person.clone(), bson::doc! { "$set": { "mfa": second_factor.clone() } }).await.expect("saved");
    let engine_hook = json!({
        "name": "Never in git", "hookUrl": "HOOKURLOFTHETEST", "hookAccessToken": "HOOKTOKENOFTHETEST",
        "hookSecret": for_the_way("the secret of the hook"), "allowedIPs": [], "allowDowngrade": false, "user": user,
    });
    panel.data(Method::POST, "/api/sites/engine-hooks", Some(&engine_hook)).await;

    let before_git = snapshot(panel, &user).await;
    eprintln!("the account : {}", counts(&before_git));
    for (model, _) in KINDS {
        assert!(
            !before_git[model].is_empty(),
            "the account has no item of '{model}' : the test would say nothing of it"
        );
    }

    // The account is pointed at the repository.
    let url = format!("http://tester:secret@127.0.0.1:{git_port}/account.git");
    let git_of_user = json!({ "gitUrlWithCredentials": for_the_way(&url), "gitBranch": "main", "gitCommitUserEmail": "committer@example.com" });
    panel.data(Method::PUT, &format!("/api/sites/users/{user}"), Some(&git_of_user)).await;

    // Everything is new for the repository : every kind has files to add.
    let (status, changes) = panel.git(&api_path, "get-git-status", &json!({})).await;
    assert_eq!(status, 200, "{}", short(&changes));
    let changes = changes["data"].as_array().cloned().expect("the changes");
    if std::env::var_os("AM_TEST_GIT_SHOW").is_some() {
        for change in &changes {
            eprintln!(
                "  {} {}",
                change["gitStatus"].as_str().unwrap_or_default(),
                change["filePathOriginal"].as_str().unwrap_or_default()
            );
        }
    }
    for (model, part) in KINDS {
        assert!(
            changes.iter().any(|change| change["filePathOriginal"]
                .as_str()
                .is_some_and(|path| path.starts_with(&format!("src/{part}/")))),
            "no file of '{part}' ({model}) to commit"
        );
    }
    // The guide for AI agents is a part of its own, which only a commit writes : the page can not take it back.
    let agents =
        changes.iter().find(|change| change["filePathOriginal"] == json!("AGENTS.md")).expect("AGENTS.md to commit");
    assert_eq!(
        (&agents["gitSyncTypeMain"], &agents["gitStatus"], &agents["isRevertSupported"]),
        (&json!("AGENTS.md"), &json!("added, staged"), &json!(false)),
        "{agents}"
    );
    // The skills for AI agents are two parts of their own, written in both folders the tools read, never taken back.
    for (folder, path) in [(".agents/skills", "SKILL.md"), (".claude/skills", "references/going-live.md")] {
        let file = format!("{folder}/api-maker-moving-from-supabase/{path}");
        let skill = changes.iter().find(|change| change["filePathOriginal"] == json!(file)).expect("a skill to commit");
        assert_eq!(
            (&skill["gitSyncTypeMain"], &skill["gitStatus"], &skill["isRevertSupported"]),
            (&json!(folder), &json!("added, staged"), &json!(false)),
            "{skill}"
        );
    }
    let skills_listed = changes
        .iter()
        .filter(|change| change["filePathOriginal"].as_str().is_some_and(am_core::skills::is_in_a_skills_folder))
        .count();
    assert_eq!(skills_listed, am_core::skills::FILES.len() * 2, "every file of every skill, in both folders");
    for path in
        ["website.yaml", "site.config.ts", "pages/index.tsx", "public/pixel.png", "tsconfig.json", "am-ssr.d.ts"]
    {
        assert!(
            changes.iter().any(|change| change["filePathOriginal"] == json!(format!("src/ssr/shop/{path}"))),
            "no src/ssr/shop/{path} to commit"
        );
    }

    // Committed and pushed.
    let started = Instant::now();
    let (status, pushed) = panel
        .git(&api_path, "commit-changes-to-branch", &json!({ "commitMessage": "everything", "commitItems": [] }))
        .await;
    let commit_took = started.elapsed();
    assert!(status == 200 && pushed["data"]["ok"] == json!(true), "the push : {status} {}", short(&pushed));
    let pushed_files = files_of(&bare, &folder, "after-push");
    for (model, part) in KINDS {
        let yaml = pushed_files
            .keys()
            .filter(|path| path.starts_with(&format!("src/{part}/")) && path.ends_with(".yaml"))
            .count();
        assert!(yaml >= before_git[model].len().min(1), "the branch has no item of '{part}' ({model})");
    }
    let pushed_text = |path: &str| {
        pushed_files.get(path).map(|content| String::from_utf8_lossy(content).into_owned()).unwrap_or_default()
    };
    for (path, content) in &pushed_files {
        let content = String::from_utf8_lossy(content);
        for never in [
            "THETOTPSECRETOFTHETEST",
            "THERECOVERYCODEOFTHETEST",
            "totpSecret",
            "HOOKURLOFTHETEST",
            "HOOKTOKENOFTHETEST",
        ] {
            assert!(!content.contains(never), "{path} holds {never}");
        }
    }
    assert!(
        pushed_text("src/admin_user/data.yaml").contains("https://two.example.com"),
        "the settings of the account are in the branch"
    );
    assert!(
        pushed_text("src/api_security_report/actions.yaml").contains("Accepted for the test of git."),
        "what the account accepted is in the branch"
    );
    assert_eq!(
        pushed_text("AGENTS.md"),
        am_core::git::agents_md::block(),
        "the branch has the guide for AI agents of this version"
    );
    for (path, text) in am_core::skills::for_a_folder() {
        assert_eq!(pushed_text(&path), text, "the branch has the skills of this version : {path}");
    }
    let api_user = pushed_text("src/api_users/Reports/Reports.yaml");
    assert!(
        api_user.contains("username: reports") && !api_user.contains("the password of reports"),
        "the password of an API user is never plain in the branch"
    );
    // A website is a folder of its files, as they are, and of what editors need to check them.
    let website_yaml = pushed_text("src/ssr/shop/website.yaml");
    assert!(website_yaml.contains("title: Calm Home") && website_yaml.contains("template: shop"), "{website_yaml}");
    assert!(pushed_text("src/ssr/shop/pages/index.tsx").contains("export default"));
    assert_eq!(pushed_files.get("src/ssr/shop/public/pixel.png").map(Vec::as_slice), Some(PIXEL));
    assert!(pushed_text("src/ssr/shop/tsconfig.json").contains("\"jsx\""));
    assert!(pushed_text("src/ssr/shop/am-ssr.d.ts").contains("declare module 'am-ssr'"));
    assert!(
        pushed_text("tsconfig.json").contains("\"src/ssr\""),
        "the project of the account leaves the websites to theirs"
    );
    // Every hook is a folder of its own, named by the hook : its code, and its YAML, which says its place, its list and
    // where it is there. No hook is in the folder of its row.
    let hooks_pushed: Vec<&String> = pushed_files.keys().filter(|path| path.contains("_hooks/")).collect();
    for path in [
        "src/instance_hooks/restrictToOwnerInstance/restrictToOwnerInstance",
        "src/database_hooks/restrictToOwnerDatabase/restrictToOwnerDatabase",
        "src/collection_hooks/restrictToOwnerOrders/restrictToOwnerOrders",
        "src/instance_api_hooks/before/before",
        "src/instance_api_hooks/after/after",
        "src/system_api_hooks/guard/guard",
    ] {
        for end in [".ts", ".yaml"] {
            assert!(pushed_files.contains_key(&format!("{path}{end}")), "{path}{end} : {hooks_pushed:?}");
        }
    }
    assert!(
        hooks_pushed.iter().all(|path| !path.contains("/pre-hooks/") && !path.contains("/post-hooks/")),
        "{hooks_pushed:?}"
    );
    let after_hook = pushed_text("src/instance_api_hooks/after/after.yaml");
    assert!(
        after_hook.contains("hookType: post")
            && after_hook.contains("apiId: SCHEMA_GET_ALL")
            && after_hook.contains("order: 1")
            && !after_hook.contains("hookCode"),
        "{after_hook}"
    );
    assert_eq!(
        git(&bare, &["log", "-1", "--format=%an <%ae> %s", "main"]).trim(),
        format!("{} <committer@example.com> everything", admin["name"].as_str().unwrap_or_default())
    );

    // Nothing differs any more.
    let started = Instant::now();
    let (_, clean) = panel.git(&api_path, "get-git-status", &json!({})).await;
    let status_took = started.elapsed();
    assert_eq!(clean["data"], json!([]), "after the push the account and its branch are the same");
    let (_, nothing) = panel
        .git(&api_path, "commit-changes-to-branch", &json!({ "commitMessage": "nothing", "commitItems": [] }))
        .await;
    assert_eq!(nothing["data"], json!("No changes found."));

    // The database changes behind the back of the repository : items go, change, and come.
    let pushed_rows = snapshot(panel, &user).await;
    let pushed_websites = websites_of(panel, &api_path).await;
    let page = |path: &str, text: &str| {
        let content = format!("export default function Page() {{\n    return <p>{text}</p>;\n}}\n");
        json!({ "website": shop, "path": path, "content": content })
    };
    panel.data(Method::POST, &ssr("save-file"), Some(&page("pages/index.tsx", "Changed"))).await;
    panel.data(Method::POST, &ssr("save-file"), Some(&page("pages/never-committed.tsx", "Never committed"))).await;
    panel.data(Method::POST, &ssr("remove-file"), Some(&json!({ "website": shop, "path": "pages/cart.tsx" }))).await;
    panel.data(Method::POST, &ssr("update"), Some(&json!({ "website": shop, "title": "Changed" }))).await;
    panel
        .data(Method::POST, &ssr("create"), Some(&json!({ "name": "stray", "title": "Stray", "template": "blank" })))
        .await;
    assert_ne!(websites_of(panel, &api_path).await, pushed_websites);
    let (status, _) = panel.ask_as(None, Method::GET, &format!("/ssr/{api_path}/stray/"), None).await;
    assert_eq!(status, 200, "the website which was never committed answers");
    for (model, _) in KINDS {
        // Instances and schemas stay : what refers to them is checked against them when it is saved.
        if matches!(model, "instances" | "schemas") {
            continue;
        }
        // A row which went with the item it belonged to (the test cases of a custom API) is gone already. Of the
        // states of the API testing page, the one the repository has.
        let rows = panel.rows(model, &user).await;
        let Some(first) =
            rows.into_iter().find(|row| model != "am-api-testing-states" || row["scope"] == json!("SHARED"))
        else {
            continue;
        };
        panel
            .data(Method::DELETE, &format!("/api/sites/{model}/{}", first["_id"].as_str().expect("an id")), None)
            .await;
    }
    let all = json!({ "allInstances": true, "allDatabases": true, "allCollections": true, "allInstanceApis": true, "allFields": true, "allCustomApis": true, "allSystemApis": true, "allEvents": true, "allSchedulers": true, "allWebSocketEvents": true });
    panel
        .data(
            Method::POST,
            "/api/sites/groups",
            Some(&json!({ "user": user, "name": "never committed", "active": true, "apisRegex": all })),
        )
        .await;
    // An API which was never committed, with a request a person kept for it : the branch does not have the API, the
    // pull takes it away for good, and the request with it.
    let stray = "import * as T from 'types';\nlet customApi: T.ICustomApiSettingsTypes = {\n    name: 'never committed',\n    label: 'never committed',\n    path: '/never-committed',\n    enableCaching: false,\n    requestMethod: T.ERequestMethod.GET,\n    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,\n};\nmodule.exports = customApi;";
    let stray = panel
        .data(
            Method::POST,
            "/api/sites/functions",
            Some(&json!({ "user": user, "apiDocs": "", "functionBasicInfo": stray, "functionCode": HELLO })),
        )
        .await;
    panel
        .data(
            Method::POST,
            "/api/sites/am-api-testing-states",
            Some(&state_of("a request for what goes", "SAVED", &stray)),
        )
        .await;
    assert_eq!(states_named(panel, &user, "a request for what goes").await, 1);
    let changed = snapshot(panel, &user).await;
    assert_ne!(changed, pushed_rows);
    for api_user in
        panel.rows("api-users", &user).await.iter().filter(|api_user| api_user["username"] == json!("reports"))
    {
        panel
            .data(Method::DELETE, &format!("/api/sites/api-users/{}", api_user["_id"].as_str().expect("an id")), None)
            .await;
    }
    assert!(!token_of_reports().await.1, "the API user is gone");
    let mut other_settings =
        panel.data(Method::GET, &format!("/api/sites/users/{user}"), None).await["settings"].clone();
    other_settings["allowedOrigins"] = json!(["https://changed.example.com"]);
    panel.data(Method::PUT, &format!("/api/sites/users/{user}"), Some(&json!({ "settings": other_settings }))).await;
    let unskip = json!({ "findingKey": finding, "kind": "UNSKIP", "params": {} });
    let open_again =
        panel.data(Method::POST, &format!("/api/sites/am-security-reports/{api_path}/action"), Some(&unskip)).await;
    assert_eq!(accepted(&open_again["report"]), (Value::Null, json!("OPEN")));
    let (_, differs) = panel.git(&api_path, "get-git-status", &json!({})).await;
    assert!(
        differs["data"].as_array().is_some_and(|changes| !changes.is_empty()),
        "the changes of the database are seen"
    );

    // The pull puts every row back.
    let started = Instant::now();
    let (status, pulled) = panel.git(&api_path, "sync-branch", &json!({ "syncMode": "SYNC_ALL" })).await;
    let pull_took = started.elapsed();
    assert!(status == 200 && pulled["data"] == json!(true), "the pull : {status} {}", short(&pulled));
    let after_pull = snapshot_after_pull(panel, &user).await;
    assert_same(&pushed_rows, &after_pull, "after the pull");
    assert_eq!(websites_of(panel, &api_path).await, pushed_websites, "the SSR websites after the pull");
    for (path, answer) in [("shop/", 200), ("shop/never-committed", 404), ("stray/", 404)] {
        let path = format!("/ssr/{api_path}/{path}");
        let (status, _) = panel.ask_as(None, Method::GET, &path, None).await;
        assert_eq!(status, answer, "{path} after the pull");
    }
    assert_eq!(origins_of_account().await, origins, "the settings of the account after the pull");
    assert_eq!(
        (states_named(panel, &user, "my own request").await, states_named(panel, &user, "what I ran last").await),
        (1, 1),
        "what a person recorded for an API which stays is still there"
    );
    assert_eq!(
        states_named(panel, &user, "a request for what goes").await,
        0,
        "the states of an API the branch does not have went with it"
    );
    assert_eq!(token_of_reports().await, (200, true), "the API user signs in with its password after the pull");
    let report =
        panel.data(Method::POST, &format!("/api/sites/am-security-reports/{api_path}/report"), Some(&json!({}))).await;
    assert_eq!(
        accepted(&report),
        (json!("Accepted for the test of git."), json!("SKIPPED")),
        "what the account accepted after the pull"
    );
    // The account and its branch are the same again, but for the log of the report of security : it is the story of
    // what was done on this server, and taking the accepted finding back after the push is part of it. A pull puts
    // back what was accepted, never the story.
    let (_, clean) = panel.git(&api_path, "get-git-status", &json!({})).await;
    let left: Vec<&Value> = clean["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|change| {
            !change["filePathOriginal"].as_str().is_some_and(|path| path.starts_with("src/api_security_report/"))
        })
        .collect();
    assert!(
        left.is_empty(),
        "after the pull the account and its branch are not the same :\n{}",
        changes_of(&clean["data"])
    );
    let story = changes_of(&clean["data"]);
    assert!(
        !story.lines().any(|line| line.starts_with("    - ")),
        "nothing the branch has of the report is gone, the action taken after the push is new :\n{story}"
    );

    // The pull took neither from the branch : they are as this server had them.
    let found = users.find_one(person.clone()).await.expect("read").expect("the person");
    assert_eq!(found.get_document("mfa").expect("kept"), &second_factor);
    let hooks = panel.rows("engine-hooks", &user).await;
    assert!(hooks.iter().any(|hook| hook["hookUrl"] == "HOOKURLOFTHETEST"), "{hooks:?}");

    // A second pull of the same branch changes nothing either.
    let (status, pulled) = panel.git(&api_path, "sync-branch", &json!({})).await;
    assert!(status == 200 && pulled["data"] == json!(true), "the second pull : {status} {}", short(&pulled));
    assert_same(&after_pull, &snapshot_after_pull(panel, &user).await, "after the second pull");
    assert_eq!(websites_of(panel, &api_path).await, pushed_websites, "the SSR websites after the second pull");
    assert_eq!(files_of(&bare, &folder, "after-pull"), pushed_files, "a pull pushes nothing");

    // A page changed and a page added, taken back from the Git page : the website is what the branch has again.
    panel.data(Method::POST, &ssr("save-file"), Some(&page("pages/index.tsx", "Changed again"))).await;
    panel.data(Method::POST, &ssr("save-file"), Some(&page("pages/added.tsx", "Added"))).await;
    let (_, differs) = panel.git(&api_path, "get-git-status", &json!({})).await;
    let of_website: Vec<Value> = differs["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|change| change["filePathOriginal"].as_str().is_some_and(|path| path.starts_with("src/ssr/")))
        .cloned()
        .collect();
    let mut seen: Vec<(&str, bool)> = of_website
        .iter()
        .map(|change| {
            (change["filePathOriginal"].as_str().unwrap_or_default(), change["isRevertSupported"] == json!(true))
        })
        .collect();
    seen.sort_unstable();
    assert_eq!(seen, [("src/ssr/shop/pages/added.tsx", true), ("src/ssr/shop/pages/index.tsx", true)]);
    let (status, reverted) = panel.git(&api_path, "revert-git-changes", &json!(of_website)).await;
    assert_eq!(status, 200, "{}", short(&reverted));
    assert_eq!(websites_of(panel, &api_path).await, pushed_websites, "the SSR websites after the changes went back");

    // A person writes notes of the team in AGENTS.md of the branch, around a block of an older version : the next
    // commit writes the block of today and keeps the notes.
    let clone = folder.join("agents-md");
    let _ = std::fs::remove_dir_all(&clone);
    git(&folder, &["clone", "--quiet", "--branch", "main", bare.to_str().expect("a path"), "agents-md"]);
    let notes = "# Our team\n\nAsk Diya before a migration.\n\n";
    let older = "<!-- api-maker:begin : an older version -->\nAn older guide.\n<!-- api-maker:end -->\n";
    let after = "\n## After the guide\nKeep me as I am.\n";
    std::fs::write(clone.join("AGENTS.md"), format!("{notes}{older}{after}")).expect("the notes of the team");
    git(
        &clone,
        &["-c", "user.name=Diya", "-c", "user.email=diya@example.com", "commit", "--quiet", "-am", "Our notes"],
    );
    git(&clone, &["push", "--quiet", "origin", "main"]);
    let (_, differs) = panel.git(&api_path, "get-git-status", &json!({})).await;
    let agents = differs["data"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|change| change["filePathOriginal"] == json!("AGENTS.md"))
        .cloned()
        .expect("the block of an older version differs from the one of today");
    assert_eq!((&agents["gitStatus"], &agents["isRevertSupported"]), (&json!("modified, staged"), &json!(false)));
    let (status, pushed) = panel
        .git(
            &api_path,
            "commit-changes-to-branch",
            &json!({ "commitMessage": "the guide of today", "commitItems": [], "commitFiles": ["AGENTS.md"] }),
        )
        .await;
    assert!(status == 200 && pushed["data"]["ok"] == json!(true), "the push : {status} {}", short(&pushed));
    let branch = files_of(&bare, &folder, "after-agents-md");
    assert_eq!(
        String::from_utf8_lossy(&branch["AGENTS.md"]),
        format!("{notes}{}{after}", am_core::git::agents_md::block()),
        "the notes of the team stay around the guide of today"
    );
    let (_, clean) = panel.git(&api_path, "get-git-status", &json!({})).await;
    assert!(
        !clean["data"].as_array().into_iter().flatten().any(|change| change["filePathOriginal"] == json!("AGENTS.md")),
        "AGENTS.md is what a commit writes"
    );
    assert!(
        !clean["data"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|change| { change["filePathOriginal"].as_str().is_some_and(am_core::skills::is_in_a_skills_folder) }),
        "the skills are what a commit writes"
    );

    let items: usize = pushed_rows.values().map(BTreeMap::len).sum();
    eprintln!(
        "{items} items in {} files : commit and push {commit_took:.2?}, status {status_took:.2?}, pull {pull_took:.2?}",
        pushed_files.len()
    );
    installation.end().await;
}

/// What the account accepted of its code outlives a pull, which makes every row anew : before the next scan and after it, and also
/// when the branch still has the `actions.yaml` of 4.8.1, whose keys name the rows of that time.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_was_accepted_of_the_code_outlives_a_pull() {
    if !std::process::Command::new("git").arg("--version").output().is_ok_and(|output| output.status.success()) {
        return;
    }
    let Some(mut installation) = Installation::start("git_accepted", &[OWN_IMAGES]).await else { return };
    let served = seeded_repository(installation.folder.path());
    let bare = served.join("account.git");
    let git_port = serve_git(served).await;
    let admin = installation.first_admin().await;
    let (panel, folder) = (&installation.panel, installation.folder.path().to_path_buf());
    let user = admin["_id"].as_str().expect("an id").to_owned();
    let api_path = admin["apiPath"].as_str().expect("a path").to_owned();
    let url = format!("http://tester:secret@127.0.0.1:{git_port}/account.git");
    let git_of_user = json!({ "gitUrlWithCredentials": for_the_way(&url), "gitBranch": "main", "gitCommitUserEmail": "committer@example.com" });
    panel.data(Method::PUT, &format!("/api/sites/users/{user}"), Some(&git_of_user)).await;

    // A mistake in a custom API, in a utility class and in a hook : the first two are accepted.
    let code = "import * as T from 'types';\nimport * as https from 'node:https';\nasync function main(g: T.IAMGlobal) {\n    return new https.Agent({ rejectUnauthorized: false });\n};\nmodule.exports = main;";
    let info = "import * as T from 'types';\nlet customApi: T.ICustomApiSettingsTypes = {\n    name: 'ask partner',\n    label: 'ask partner',\n    path: '/ask-partner',\n    enableCaching: false,\n    requestMethod: T.ERequestMethod.GET,\n    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,\n};\nmodule.exports = customApi;";
    let mut mistaken = hook("guard");
    mistaken["hookCode"] = json!(code);
    for (model, body) in [
        ("functions", json!({ "user": user, "apiDocs": "", "functionBasicInfo": info, "functionCode": code })),
        (
            "utility-classes",
            json!({ "user": user, "name": "Partner", "folderPath": "/", "active": true, "codeLanguage": "typescript", "utilityClassCode": code }),
        ),
        (
            "system-api-hooks",
            json!({ "user": user, "apiId": "GET_REDIS_KEY", "active": true, "preHooks": [mistaken], "postHooks": [] }),
        ),
    ] {
        panel.data(Method::POST, &format!("/api/sites/{model}"), Some(&body)).await;
    }
    let report_route = |what: &str| format!("/api/sites/am-security-reports/{api_path}/{what}");
    let scan = || async {
        panel.data(Method::POST, &report_route("scan"), Some(&json!({ "includeLiveCatalog": false }))).await
    };
    // What the report knows of the mistakes, by where they are : the key, the status, the reason, since when it is there.
    let known = |report: &Value| -> BTreeMap<String, Vec<Value>> {
        let mut known: BTreeMap<String, Vec<Value>> = BTreeMap::new();
        for finding in report["findings"].as_array().into_iter().flatten() {
            if finding["type"] == json!("CODE_TLS_VERIFY_DISABLED") {
                let of = [&finding["key"], &finding["status"], &finding["statusNote"], &finding["firstSeenAt"]];
                known.entry(finding["target"]["codeKind"].to_string()).or_default().push(json!(of));
            }
        }
        known
    };
    let found = known(&scan().await);
    assert_eq!(
        found.keys().collect::<Vec<_>>(),
        ["\"CUSTOM_API\"", "\"SYSTEM_API_HOOK\"", "\"UTILITY_CLASS\""],
        "{found:?}"
    );
    for kind in ["\"CUSTOM_API\"", "\"UTILITY_CLASS\""] {
        let skip = json!({ "findingKey": found[kind][0][0], "kind": "SKIP", "params": { "reason": format!("The partner of {kind}") } });
        panel.data(Method::POST, &report_route("action"), Some(&skip)).await;
    }
    let decided = known(&scan().await);
    let statuses = |known: &BTreeMap<String, Vec<Value>>| -> Vec<Value> {
        known.values().flatten().map(|of| of[1].clone()).collect()
    };
    assert_eq!(statuses(&decided), ["SKIPPED", "OPEN", "SKIPPED"].map(|status| json!(status)), "{decided:?}");
    let ids = || async {
        let mut ids: Vec<Value> = Vec::new();
        for model in ["functions", "utility-classes", "system-api-hooks"] {
            ids.extend(panel.rows(model, &user).await.iter().map(|row| row["_id"].clone()));
        }
        ids
    };
    let pull = || async {
        let (status, pulled) = panel.git(&api_path, "sync-branch", &json!({ "syncMode": "SYNC_ALL" })).await;
        assert!(status == 200 && pulled["data"] == json!(true), "the pull : {status} {}", short(&pulled));
    };
    let report = || async { panel.data(Method::POST, &report_route("report"), Some(&json!({}))).await };

    let (status, pushed) = panel
        .git(&api_path, "commit-changes-to-branch", &json!({ "commitMessage": "accepted", "commitItems": [] }))
        .await;
    assert!(status == 200 && pushed["data"]["ok"] == json!(true), "the push : {status} {}", short(&pushed));
    let pushed = files_of(&bare, &folder, "accepted");
    let actions_yaml = "src/api_security_report/actions.yaml";
    let accepted = String::from_utf8_lossy(&pushed[actions_yaml]).into_owned();
    assert!(accepted.contains("The partner of"), "{accepted}");
    let of_the_open_one =
        |path: &&String| path.starts_with("src/api_security_report/findings/CODE_TLS_VERIFY_DISABLED/");
    assert_eq!(pushed.keys().filter(of_the_open_one).count(), 1, "the open one has a file");

    // Pulled : every row is another one, and the report says what it said, before the next scan and after it.
    let before = ids().await;
    pull().await;
    let after = ids().await;
    assert!(!after.is_empty() && !after.iter().any(|id| before.contains(id)), "a pull makes the rows anew");
    assert_eq!(known(&report().await), decided, "after the pull");
    assert_eq!(known(&scan().await), decided, "after the pull and a scan");
    // Each file of the report is what the branch has : its name and its words.
    let (_, clean) = panel.git(&api_path, "get-git-status", &json!({})).await;
    assert_eq!(clean["data"], json!([]), "the account and its branch are the same");

    // The branch of an account which comes from 4.8.1 : `actions.yaml` names the rows of that time.
    let guids: Vec<String> = decided
        .values()
        .flatten()
        .filter(|of| of[1] == json!("SKIPPED"))
        .map(|of| of[0].as_str().expect("a key").split('|').nth(2).expect("the item").to_owned())
        .collect();
    assert!(guids.iter().all(|guid| guid.len() == 26), "{guids:?}");
    let of_before = guids
        .iter()
        .enumerate()
        .fold(accepted, |text, (at, guid)| text.replace(guid.as_str(), &format!("6b336a0b9ca74cbc342b72{at:02x}")));
    assert!(guids.iter().all(|guid| !of_before.contains(guid.as_str())), "{of_before}");
    git(&folder, &["clone", "--quiet", "--branch", "main", bare.to_str().expect("a path"), "of-before"]);
    let clone = folder.join("of-before");
    std::fs::write(clone.join(actions_yaml), of_before).expect("written");
    git(&clone, &["-c", "user.name=Diya", "-c", "user.email=diya@example.com", "commit", "--quiet", "-am", "of 4.8.1"]);
    git(&clone, &["push", "--quiet", "origin", "main"]);
    pull().await;
    assert_eq!(known(&report().await), decided, "after the pull of an older file");
    let scanned = scan().await;
    assert_eq!(known(&scanned), decided, "after the pull of an older file and a scan");
    let kept: Vec<&String> = scanned["skipped"].as_object().expect("what was accepted").keys().collect();
    assert!(kept.len() == 2 && guids.iter().all(|guid| kept.iter().any(|key| key.contains(guid.as_str()))), "{kept:?}");
    installation.end().await;
}

/// The other things the Git page does with a repository : its branches, the history of an item with its versions, an
/// item taken back to a version, and changes of the account taken back to what the branch has.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_git_page_shows_the_history_of_an_item_and_takes_changes_back() {
    if !std::process::Command::new("git").arg("--version").output().is_ok_and(|output| output.status.success()) {
        return;
    }
    let Some(mut installation) = Installation::start("git_history", &[OWN_IMAGES]).await else { return };
    let served = seeded_repository(installation.folder.path());
    let bare = served.join("account.git");
    let git_port = serve_git(served).await;
    let admin = installation.first_admin().await;
    let panel = &installation.panel;
    let user = admin["_id"].as_str().expect("an id").to_owned();
    let api_path = admin["apiPath"].as_str().expect("a path").to_owned();
    panel.sample_items(&user).await;

    // Without a repository the page has nothing to say.
    let (_, branches) = panel.git(&api_path, "get-git-branch-list", &json!({})).await;
    assert_eq!(branches["data"], json!([]));
    let (_, nothing) =
        panel.git(&api_path, "commit-changes-to-branch", &json!({ "commitMessage": "x", "commitItems": [] })).await;
    assert_eq!(nothing["data"], Value::Null);
    let (_, nothing) = panel.git(&api_path, "sync-branch", &json!({})).await;
    assert_eq!(nothing["data"], Value::Null);
    let (status, unknown) = panel.git("no-such-account", "get-git-branch-list", &json!({})).await;
    assert_eq!(
        (status, unknown["errors"][0]["message"].as_str()),
        (400, Some("Can not find user with apiPath 'no-such-account'."))
    );

    let url = format!("http://tester:secret@127.0.0.1:{git_port}/account.git");
    let git_of_user = json!({ "gitUrlWithCredentials": for_the_way(&url), "gitBranch": "main", "gitCommitUserEmail": "committer@example.com" });
    panel.data(Method::PUT, &format!("/api/sites/users/{user}"), Some(&git_of_user)).await;

    // The branches of the repository; a branch made from another, and taken away.
    let names = |answer: &Value| {
        answer["data"]
            .as_array()
            .map(|branches| {
                branches.iter().filter_map(|branch| branch["name"].as_str().map(str::to_owned)).collect::<Vec<_>>()
            })
            .unwrap_or_default()
    };
    let (_, branches) = panel.git(&api_path, "get-git-branch-list", &json!({ "takeFresh": true })).await;
    assert_eq!(names(&branches), ["main"]);
    let (status, made) = panel.git(&api_path, "create-branch", &json!({ "from": "main", "name": "feature" })).await;
    assert_eq!(status, 200, "{}", short(&made));
    let (_, branches) = panel.git(&api_path, "get-git-branch-list", &json!({ "takeFresh": true })).await;
    assert_eq!(names(&branches), ["feature", "main"]);
    assert!(git(&bare, &["branch", "--list"]).contains("feature"));
    let (status, gone) = panel.git(&api_path, "delete-branch", &json!({ "name": "feature" })).await;
    assert_eq!(status, 200, "{}", short(&gone));
    let (_, branches) = panel.git(&api_path, "get-git-branch-list", &json!({ "takeFresh": true })).await;
    assert_eq!(names(&branches), ["main"]);

    // Two commits which change one custom API : its history has both, newest first, each with its files.
    let (status, first) =
        panel.git(&api_path, "commit-changes-to-branch", &json!({ "commitMessage": "first", "commitItems": [] })).await;
    assert!(status == 200 && first["data"]["ok"] == json!(true), "{}", short(&first));
    let api = panel.rows("functions", &user).await.into_iter().next().expect("a custom API");
    let id = api["_id"].as_str().expect("an id").to_owned();
    let changed_code = "import * as T from 'types';\nasync function main(g: T.IAMGlobal) {\n    return { changed: true };\n};\nmodule.exports = main;";
    let mut versions = api["versions"].clone();
    versions[0]["apiCodeStr"] = json!(changed_code);
    let change =
        json!({ "functionBasicInfo": api["functionBasicInfo"], "functionCode": changed_code, "versions": versions });
    panel.data(Method::PUT, &format!("/api/sites/functions/{id}"), Some(&change)).await;
    let (_, differs) = panel.git(&api_path, "get-git-status", &json!({})).await;
    let differs = differs["data"].as_array().cloned().expect("the changes");
    assert_eq!(differs.len(), 1, "one file changed : {}", short(&json!(differs)));
    assert_eq!(
        (differs[0]["gitStatus"].as_str(), differs[0]["isRevertSupported"].as_bool()),
        (Some("modified, staged"), Some(true))
    );
    let (status, second) = panel
        .git(
            &api_path,
            "commit-changes-to-branch",
            &json!({ "commitMessage": "second", "commitItems": ["CUSTOM_APIS"] }),
        )
        .await;
    assert!(status == 200 && second["data"]["ok"] == json!(true), "{}", short(&second));

    let asked = json!({ "gitSyncType": "Custom APIs", "itemId": id, "guid": api["guid"], "depth": 10 });
    let (status, history) = panel.git(&api_path, "get-git-item-history", &asked).await;
    assert_eq!(status, 200, "{}", short(&history));
    let commits = history["data"]["versions"]
        .as_array()
        .or_else(|| history["data"]["commits"].as_array())
        .cloned()
        .unwrap_or_else(|| panic!("the versions of the item : {}", short(&history)));
    assert_eq!(commits.len(), 2, "{}", short(&history));
    let oid_of = |commit: &Value| commit["oid"].as_str().map(str::to_owned).expect("the id of a commit");
    let text_of = |commit: &Value| commit.to_string();
    assert!(
        text_of(&commits[0]).contains("changed: true") && !text_of(&commits[1]).contains("changed: true"),
        "newest first"
    );
    // A kind without history, an item which is not there.
    let (status, refused) = panel
        .git(&api_path, "get-git-item-history", &json!({ "gitSyncType": "tsconfig.json", "itemId": id, "depth": 10 }))
        .await;
    assert!(
        status != 200
            && refused["errors"][0]["message"]
                .as_str()
                .is_some_and(|said| said.contains("git history is not available")),
        "{}",
        short(&refused)
    );
    let (status, _) = panel
        .git(
            &api_path,
            "get-git-item-history",
            &json!({ "gitSyncType": "Custom APIs", "itemId": "507f1f77bcf86cd799439011", "depth": 10 }),
        )
        .await;
    assert_ne!(status, 200);

    // The item taken back to its first version : the account has the code it had then.
    let back = json!({ "gitSyncType": "Custom APIs", "itemId": id, "guid": api["guid"], "oid": oid_of(&commits[1]), "depth": 10 });
    let (status, reverted) = panel.git(&api_path, "revert-git-item-to-version", &back).await;
    assert_eq!(status, 200, "{}", short(&reverted));
    let now = panel
        .rows("functions", &user)
        .await
        .into_iter()
        .find(|row| row["guid"] == api["guid"])
        .expect("the custom API");
    assert_eq!(now["functionCode"], api["functionCode"], "the code of the first version");

    // Changes of the account which were not committed, taken back from the page : an item which changed, one which was
    // removed, one which was added.
    panel.git(&api_path, "commit-changes-to-branch", &json!({ "commitMessage": "third", "commitItems": [] })).await;
    let group = panel.rows("groups", &user).await.into_iter().next().expect("the default group");
    panel
        .data(
            Method::PUT,
            &format!("/api/sites/groups/{}", group["_id"].as_str().expect("an id")),
            Some(&json!({ "active": false })),
        )
        .await;
    let event = panel.rows("am-events", &user).await.into_iter().next().expect("the sample event");
    panel.data(Method::DELETE, &format!("/api/sites/am-events/{}", event["_id"].as_str().expect("an id")), None).await;
    let all = json!({ "allInstances": true, "allDatabases": true, "allCollections": true, "allInstanceApis": true, "allFields": true, "allCustomApis": true, "allSystemApis": true, "allEvents": true, "allSchedulers": true, "allWebSocketEvents": true });
    panel
        .data(
            Method::POST,
            "/api/sites/groups",
            Some(&json!({ "user": user, "name": "added by mistake", "active": true, "apisRegex": all })),
        )
        .await;
    let (_, differs) = panel.git(&api_path, "get-git-status", &json!({})).await;
    let differs = differs["data"].as_array().cloned().expect("the changes");
    let states: Vec<&str> = differs.iter().filter_map(|change| change["gitStatus"].as_str()).collect();
    for state in ["modified, staged", "deleted, staged", "added, staged"] {
        assert!(states.contains(&state), "a change which is '{state}' : {states:?}");
    }
    let takes_back: Vec<Value> =
        differs.iter().filter(|change| change["isRevertSupported"] == json!(true)).cloned().collect();
    assert!(!takes_back.is_empty());
    let (status, reverted) = panel.git(&api_path, "revert-git-changes", &json!(takes_back)).await;
    assert_eq!(status, 200, "{}", short(&reverted));
    let (_, left) = panel.git(&api_path, "get-git-status", &json!({})).await;
    assert_eq!(left["data"], json!([]), "everything is what the branch has again");
    assert_eq!(
        panel.rows("groups", &user).await.iter().filter(|group| group["name"] == json!("added by mistake")).count(),
        0
    );
    assert_eq!(panel.rows("am-events", &user).await.len(), 1, "the event is back");
    assert_eq!(panel.rows("groups", &user).await[0]["active"], json!(true));

    // The Git page commits the changes picked in its list (`commitFiles`) : the commit holds those files only, and the
    // next status still lists the others.
    panel
        .data(
            Method::PUT,
            &format!("/api/sites/groups/{}", group["_id"].as_str().expect("an id")),
            Some(&json!({ "active": false })),
        )
        .await;
    panel
        .data(
            Method::POST,
            "/api/sites/groups",
            Some(&json!({ "user": user, "name": "picked to commit", "active": true, "apisRegex": all })),
        )
        .await;
    let path_of = |change: &Value| change["filePathOriginal"].as_str().unwrap_or_default().to_owned();
    let (_, differs) = panel.git(&api_path, "get-git-status", &json!({})).await;
    let differs: Vec<String> = differs["data"].as_array().expect("the changes").iter().map(path_of).collect();
    let mut picked: Vec<String> = differs.iter().filter(|path| path.contains("picked_to_commit")).cloned().collect();
    picked.sort();
    assert!(!picked.is_empty() && picked.len() < differs.len(), "a new group and one which changed : {differs:?}");
    let pick = json!({ "commitMessage": "the picked group", "commitItems": [], "commitFiles": picked });
    let (status, committed) = panel.git(&api_path, "commit-changes-to-branch", &pick).await;
    assert!(status == 200 && committed["data"]["ok"] == json!(true), "{}", short(&committed));
    let in_commit = git(&bare, &["diff", "--name-only", "main~1", "main"]);
    assert_eq!(in_commit.lines().collect::<Vec<_>>(), picked, "the commit holds the files picked only");
    let (_, left) = panel.git(&api_path, "get-git-status", &json!({})).await;
    let left = left["data"].as_array().cloned().expect("the changes");
    let mut left_paths: Vec<String> = left.iter().map(path_of).collect();
    left_paths.sort();
    let mut others: Vec<String> = differs.iter().filter(|path| !picked.contains(path)).cloned().collect();
    others.sort();
    assert_eq!(left_paths, others, "what was not picked is still a change");
    // Nothing picked : nothing to commit.
    let none = json!({ "commitMessage": "nothing", "commitItems": [], "commitFiles": [] });
    let (_, nothing) = panel.git(&api_path, "commit-changes-to-branch", &none).await;
    assert_eq!(nothing["data"], json!("No changes found."));
    let (status, reverted) = panel.git(&api_path, "revert-git-changes", &json!(left)).await;
    assert_eq!(status, 200, "{}", short(&reverted));
    let (_, left) = panel.git(&api_path, "get-git-status", &json!({})).await;
    assert_eq!(left["data"], json!([]), "everything is what the branch has again");
    assert_eq!(panel.rows("groups", &user).await[0]["active"], json!(true));

    // What is no list of changes.
    let (status, _) = panel.git(&api_path, "revert-git-changes", &json!({ "not": "a list" })).await;
    assert_ne!(status, 200);

    // A change is taken back into a row of the account of the page. The page names the row by its id : changes
    // which name a row of another account (here its groups, a row to remove and a row to put back) leave that
    // account as it is.
    let second = json!({ "name": "Second", "email": "second@example.com", "password": for_the_way("the password of the second"), "apiPath": "second", "userType": "ADMIN", "active": true });
    let second = panel.data(Method::POST, "/api/sites/users", Some(&second)).await;
    let second = second["_id"].as_str().expect("the id of the second account").to_owned();
    let theirs = panel.rows("groups", &second).await;
    let their_group = theirs
        .first()
        .and_then(|group| group["_id"].as_str())
        .expect("the default group of the second account")
        .to_owned();
    let state = |rows: &[Value]| -> Vec<Value> {
        rows.iter().map(|row| json!([row["_id"], row["name"], row["active"], row["user"], row["updatedAt"]])).collect()
    };
    panel
        .data(
            Method::PUT,
            &format!("/api/sites/groups/{}", group["_id"].as_str().expect("an id")),
            Some(&json!({ "active": false })),
        )
        .await;
    panel
        .data(
            Method::POST,
            "/api/sites/groups",
            Some(&json!({ "user": user, "name": "added by mistake", "active": true, "apisRegex": all })),
        )
        .await;
    let (_, differs) = panel.git(&api_path, "get-git-status", &json!({})).await;
    let differs = differs["data"].as_array().cloned().expect("the changes");
    let own_changes: Vec<Value> =
        differs.iter().filter(|change| change["isRevertSupported"] == json!(true)).cloned().collect();
    assert!(own_changes.len() >= 2, "a group which changed and one which was added : {}", short(&json!(differs)));
    let aimed: Vec<Value> = own_changes
        .iter()
        .cloned()
        .map(|mut change| {
            change["itemObjectIdMain"] = json!(their_group);
            change
        })
        .collect();
    let (status, answer) = panel.git(&api_path, "revert-git-changes", &json!(aimed)).await;
    assert_eq!(
        state(&panel.rows("groups", &second).await),
        state(&theirs),
        "the groups of the other account are as they were : {status} {}",
        short(&answer)
    );
    // Its own changes are still taken back.
    let (status, reverted) = panel.git(&api_path, "revert-git-changes", &json!(own_changes)).await;
    assert_eq!(status, 200, "{}", short(&reverted));
    let (_, left) = panel.git(&api_path, "get-git-status", &json!({})).await;
    assert_eq!(left["data"], json!([]), "everything is what the branch has again");
    assert_eq!(state(&panel.rows("groups", &second).await), state(&theirs));
    // The history of an item of another account is not read from this page, by its id or by its guid.
    let their_api =
        panel.rows("functions", &second).await.into_iter().next().expect("a custom API of the second account");
    for asked in [
        json!({ "gitSyncType": "Custom APIs", "itemId": their_api["_id"], "depth": 10 }),
        json!({ "gitSyncType": "Custom APIs", "guid": their_api["guid"], "depth": 10 }),
        json!({ "gitSyncType": "Admin user", "itemId": second, "depth": 10 }),
    ] {
        let (status, refused) = panel.git(&api_path, "get-git-item-history", &asked).await;
        assert!(
            status != 200
                && refused["errors"][0]["message"].as_str().is_some_and(|said| said.starts_with("Can not find")),
            "{asked} : {}",
            short(&refused)
        );
    }

    // A hook is a folder of its own : its history is the one of its folder, and a version taken back is that hook only.
    let hooks_row = || async {
        panel.rows("collection-hooks", &user).await.into_iter().next().expect("the hooks of the table of the sample")
    };
    let row = hooks_row().await;
    let row_id = row["_id"].as_str().expect("an id").to_owned();
    let mut with_two = row.clone();
    let audit = "import * as T from 'types';\nasync function main(g: T.IAMGlobal) {\n    g.shared.audited = true;\n};\nmodule.exports = main;";
    with_two["preHooks"].as_array_mut().expect("the pre hooks").push(
        json!({ "_id": bson::oid::ObjectId::new().to_hex(), "name": "audit", "isActive": true, "hookCode": audit }),
    );
    panel.data(Method::PUT, &format!("/api/sites/collection-hooks/{row_id}"), Some(&with_two)).await;
    let path = api_path.as_str();
    let commit = |message: &'static str, items: Value| async move {
        let (status, committed) = panel
            .git(path, "commit-changes-to-branch", &json!({ "commitMessage": message, "commitItems": items }))
            .await;
        assert!(status == 200 && committed["data"]["ok"] == json!(true), "{message} : {}", short(&committed));
    };
    commit("two hooks", json!([])).await;
    let row = hooks_row().await;
    let hook_id = row["preHooks"][0]["_id"].as_str().expect("the id of the hook").to_owned();
    let first_code = row["preHooks"][0]["hookCode"].as_str().unwrap_or_default().to_owned();
    let mut changed = row.clone();
    changed["preHooks"][0]["hookCode"] = json!(format!("{first_code}\n// changed"));
    panel.data(Method::PUT, &format!("/api/sites/collection-hooks/{row_id}"), Some(&changed)).await;
    let (_, differs) = panel.git(&api_path, "get-git-status", &json!({})).await;
    let paths: Vec<&str> = differs["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|change| change["filePathOriginal"].as_str())
        .collect();
    assert_eq!(paths, ["src/collection_hooks/restrictToOwnerOrders/restrictToOwnerOrders.ts"], "{}", short(&differs));
    commit("hook changed", json!(["COLLECTION_HOOKS"])).await;
    let asked = json!({ "gitSyncType": "Collection hooks", "itemId": row_id, "hookId": hook_id, "depth": 10 });
    let (status, history) = panel.git(&api_path, "get-git-item-history", &asked).await;
    assert_eq!(status, 200, "{}", short(&history));
    assert_eq!(history["data"]["name"], json!("restrictToOwnerOrders"));
    let versions = history["data"]["versions"].as_array().cloned().expect("the versions of the hook");
    assert_eq!(versions.len(), 2, "the commits which changed its folder : {}", short(&history));
    assert!(
        versions[0]["contents"]["restrictToOwnerOrders.ts"].as_str().is_some_and(|code| code.contains("// changed"))
            && !versions[1]["contents"]["restrictToOwnerOrders.ts"]
                .as_str()
                .is_some_and(|code| code.contains("// changed")),
        "newest first : {}",
        short(&history)
    );
    let files: Vec<&str> =
        history["data"]["files"].as_array().into_iter().flatten().filter_map(|file| file["path"].as_str()).collect();
    assert_eq!(files, ["restrictToOwnerOrders.yaml", "restrictToOwnerOrders.ts"]);
    let back = json!({ "gitSyncType": "Collection hooks", "itemId": row_id, "hookId": hook_id, "oid": versions[1]["oid"], "depth": 10 });
    let (status, reverted) = panel.git(&api_path, "revert-git-item-to-version", &back).await;
    assert_eq!(status, 200, "{}", short(&reverted));
    let row = hooks_row().await;
    assert_eq!(row["preHooks"][0]["hookCode"], json!(first_code), "the code of the first version");
    assert_eq!(row["preHooks"][1]["name"], json!("audit"), "the other hook of the table stays");
    commit("the first version again", json!([])).await;

    // A hook switched on and one added behind the back of the branch, taken back from the Git page, hook by hook.
    let mut changed = hooks_row().await;
    changed["preHooks"][0]["isActive"] = json!(true);
    changed["preHooks"].as_array_mut().expect("the pre hooks").push(
        json!({ "_id": bson::oid::ObjectId::new().to_hex(), "name": "added by mistake", "isActive": true, "hookCode": audit }),
    );
    panel.data(Method::PUT, &format!("/api/sites/collection-hooks/{row_id}"), Some(&changed)).await;
    let (_, differs) = panel.git(&api_path, "get-git-status", &json!({})).await;
    let differs = differs["data"].as_array().cloned().expect("the changes");
    let mut seen: Vec<(String, bool)> = differs
        .iter()
        .map(|change| {
            (
                format!(
                    "{} {}",
                    change["gitStatus"].as_str().unwrap_or_default(),
                    change["filePathOriginal"].as_str().unwrap_or_default()
                ),
                change["isRevertSupported"] == json!(true),
            )
        })
        .collect();
    seen.sort();
    assert_eq!(
        seen,
        [
            ("added, staged src/collection_hooks/added_by_mistake/added_by_mistake.ts".to_owned(), false),
            ("added, staged src/collection_hooks/added_by_mistake/added_by_mistake.yaml".to_owned(), true),
            ("modified, staged src/collection_hooks/restrictToOwnerOrders/restrictToOwnerOrders.yaml".to_owned(), true),
        ]
    );
    let takes_back: Vec<Value> =
        differs.iter().filter(|change| change["isRevertSupported"] == json!(true)).cloned().collect();
    let (status, reverted) = panel.git(&api_path, "revert-git-changes", &json!(takes_back)).await;
    assert_eq!(status, 200, "{}", short(&reverted));
    let (_, left) = panel.git(&api_path, "get-git-status", &json!({})).await;
    assert_eq!(left["data"], json!([]), "the hooks are what the branch has again");
    let row = hooks_row().await;
    let names: Vec<&str> =
        row["preHooks"].as_array().into_iter().flatten().filter_map(|hook| hook["name"].as_str()).collect();
    assert_eq!(names, ["restrictToOwnerOrders", "audit"]);
    assert_eq!(row["preHooks"][0]["isActive"], json!(false));
    installation.end().await;
}
