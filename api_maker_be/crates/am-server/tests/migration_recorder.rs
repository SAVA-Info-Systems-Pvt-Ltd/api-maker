//! The migration recorder through the pages of the panel, on the sample instance of MongoDB a new account gets.
//!
//! Changes made with the designer are recorded into a new migration script : only what changed the database, in its
//! order. The pages of the recorder list the script and say what became of each change here. Then the installation is
//! "another server" : the database of the changes is removed, and the notes of this installation are forgotten. The
//! script runs as a deploy runs it, and makes every change again ; a second run makes nothing. On a server which has
//! what a change makes already, the change is found there and the others run.
//!
//! A git pull which brings a change another server recorded into a script marks the script as not run here, so the
//! next deploy makes that change.
//!
//! The changes of a script are made by other code too : the script sent from the page of API testing, and a custom
//! API which calls `applyRecordedChanges`.
//!
//! The tests need what a server needs (`tests/common`), the second one git too : they do nothing without them.

#![allow(clippy::expect_used, reason = "a test says what it expects")]

use http::Method;
use serde_json::{Value, json};

mod common;

use common::{
    COMMUNICATION, Installation, TOKEN, for_the_way, git, seeded_repository, serve_git, short, through_the_panel,
};

/// The images of the sandboxes of these servers have a name of their own : a server removes the old images of its name.
const IMAGES: [(&str, &str); 1] = [("am__sandbox__imageName__sandboxNode", "am/sandbox-recorder-test-node")];

/// A text the panel was sent encrypted for the way (`passCommunication`), as it is.
fn from_the_way(sent: &str) -> String {
    am_crypto::passphrase::decrypt(am_crypto::passphrase::Cipher::Aes, sent, COMMUNICATION)
        .unwrap_or_else(|_| sent.to_owned())
}

/// Points the sample secret of the account at the scratch MongoDB of the test (`AM_TEST_MONGODB`) : the sample
/// instance of MongoDB reaches that server then.
async fn sample_secret_on_the_scratch_server(panel: &common::Panel, user: &str) {
    let server = std::env::var("AM_TEST_MONGODB").expect("a MongoDB");
    let sample = "mongodb://your_username:your_password@server_ip:server_port(27017)/?authSource=admin&replicaSet=rs0&directConnection=true";
    let secret = panel
        .rows("secrets", user)
        .await
        .into_iter()
        .find(|secret| secret["keysCode"].as_str().is_some_and(|code| from_the_way(code).contains(sample)));
    let secret = secret.expect("the sample secret");
    let code = from_the_way(secret["keysCode"].as_str().expect("its code")).replace(sample, &server);
    let id = secret["_id"].as_str().expect("an id").to_owned();
    panel
        .data(Method::PUT, &format!("/api/sites/secrets/{id}"), Some(&json!({ "keysCode": for_the_way(&code) })))
        .await;
}

/// What the page of API testing does when its SEND button is pressed for code of its editor, inside the encrypted
/// channel of the panel : the code is kept under a hash with its category (`getCodeHash`), then the request goes to
/// `path` (the path of tests `test--hook` for a migration script, the path of the API for a custom API) and names the
/// hash, the item the code is of and its category (`x-am-code-hash`). The status and the answer.
async fn sent_from_the_page_of_api_testing(
    port: u16,
    api_path: &str,
    path: &str,
    code: &str,
    (api_id, category): (&str, &str),
) -> (u16, Value) {
    let kept = json!({ "code": code, "a": category, "n": "false" });
    let asked = format!("/api/sites/functions/{api_path}/is-server-ready");
    let (status, answer) = through_the_panel(port, Method::POST, &asked, &[], Some(TOKEN), Some(&kept)).await;
    assert_eq!(status, 200, "the code is kept : {}", short(&answer));
    let hash = answer["data"]["data"].as_str().or_else(|| answer["data"].as_str());
    let hash = hash.unwrap_or_else(|| panic!("the hash of the code : {}", short(&answer))).to_owned();
    let named = json!({ "hash": hash, "apiId": api_id, "apiCategory": category }).to_string();
    let headers = [("x-am-code-hash", named.as_str())];
    through_the_panel(port, Method::POST, path, &headers, Some(TOKEN), Some(&json!({}))).await
}

/// The statuses of the results of `applyRecordedChanges`, in their order.
fn statuses(results: &Value) -> Vec<String> {
    let results = results.as_array().unwrap_or_else(|| panic!("a list of results : {}", short(results)));
    results.iter().map(|result| result["status"].as_str().unwrap_or_default().to_owned()).collect()
}

/// The names of the collections of a database of the instance, as the panel lists them.
async fn collections(panel: &common::Panel, api_path: &str, instance: &str, database: &str) -> Vec<String> {
    let databases = json!([{ "instanceName": instance, "database": database }]);
    let listed =
        panel.data(Method::POST, &format!("/api/sites/instances/{api_path}/get-collections"), Some(&databases)).await;
    listed
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .flat_map(|list| list.as_array().cloned().unwrap_or_default())
        .filter(|each| each["isCollectionDeleted"] != json!(true))
        .filter_map(|each| each["name"].as_str().map(str::to_owned))
        .collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn changes_of_the_designer_are_recorded_and_made_again_by_their_migration_script_on_another_server() {
    let Some(mut installation) = Installation::start("migration_recorder", &IMAGES).await else { return };
    let admin = installation.first_admin().await;
    let panel = &installation.panel;
    let user = admin["_id"].as_str().expect("an id").to_owned();
    let api_path = admin["apiPath"].as_str().expect("a path").to_owned();
    panel.mongodb_instance(&user).await;
    let instance =
        panel.rows("instances", &user).await.into_iter().find(|instance| instance["type"] == json!("MONGO_DB"));
    let instance =
        instance.and_then(|instance| instance["name"].as_str().map(str::to_owned)).expect("the sample instance");
    let designer = |name: &str| format!("/api/sites/instances/{api_path}/table-designer/{instance}/{name}");
    let recorder = |name: &str| format!("/api/sites/instances/{api_path}/migration-recorder/{name}");

    // The secret of the account names the scratch server instead of the sample one.
    sample_secret_on_the_scratch_server(panel, &user).await;

    // The database of the changes : removed again when another server is played.
    let shop = format!("am_recorder_{}", std::process::id());
    let remove_shop = || {
        let path = designer("drop-database");
        let body = json!({ "database": shop, "run": true });
        async move { panel.ask(Method::POST, &path, Some(&body)).await }
    };
    let run = |script: &str, record: Value| {
        let mut body = json!({ "database": shop, "script": script, "stopOnError": true });
        if !record.is_null() {
            body["record"] = record;
        }
        let path = designer("run-script");
        async move { panel.data(Method::POST, &path, Some(&body)).await }
    };

    // A collection made with the designer, recorded into a new script.
    let design = json!({ "name": "people", "columns": [{ "name": "email", "type": "string", "nullable": false, "unique": true }] });
    let made = panel.data(Method::POST, &designer("generate"), Some(&json!({ "design": design }))).await;
    let script = made["script"].as_str().expect("a script").to_owned();
    let new_script = json!({ "newScript": { "name": "add_people", "label": "People" }, "operation": "CREATE_TABLE", "table": "people" });
    let report = run(&script, new_script.clone()).await;
    assert_eq!(report["done"], json!(2), "{}", short(&report));
    let recorded = &report["recorded"];
    assert_eq!(
        (recorded["script"].clone(), recorded["created"].clone(), recorded["changes"].clone()),
        (json!("add_people"), json!(true), json!(1)),
        "{}",
        short(&report)
    );
    assert_eq!(recorded["summary"], json!("Create collection people"));
    assert!(collections(panel, &api_path, &instance, &shop).await.contains(&"people".to_owned()));

    // A script of the editor : what only reads is not recorded, what writes is.
    let into = json!({ "script": "add_people" });
    let read = "db.runCommand({ \"find\": \"people\", \"filter\": {} })";
    let report =
        run(&format!("{read}\ndb.people.createIndex({{ \"name\": 1 }}, {{ \"name\": \"name_1\" }})"), into.clone())
            .await;
    assert_eq!(report["recorded"]["changes"], json!(2), "{}", short(&report));
    let report = run(read, into.clone()).await;
    assert!(report["recorded"].is_null() && report["recordSkipped"].is_string(), "{}", short(&report));

    // A collection made and removed.
    assert_eq!(run("db.createCollection(\"scratch\")", into.clone()).await["recorded"]["changes"], json!(3));
    let removed = panel
        .data(
            Method::POST,
            &designer("drop-table"),
            Some(&json!({ "database": shop, "table": "scratch", "run": true, "record": into })),
        )
        .await;
    assert_eq!(removed["recorded"]["changes"], json!(4), "{}", short(&removed));
    assert_eq!(removed["recorded"]["summary"], json!("Remove collection scratch"));

    // An index made by the index form : the panel records it once the index is made, in the words of createIndexes.
    run("db.people.createIndex({ \"email\": 1, \"name\": 1 }, { \"name\": \"email_name\" })", Value::Null).await;
    let index = json!({
        "record": { "script": "add_people", "operation": "CREATE_INDEX", "table": "people" },
        "change": {
            "operation": "CREATE_INDEX", "instance": instance, "database": shop, "table": "people",
            "index": { "name": "email_name", "fields": [{ "name": "email" }, { "name": "name" }] },
        },
    });
    let recorded = panel.data(Method::POST, &recorder("record"), Some(&index)).await;
    assert_eq!(recorded["recorded"]["changes"], json!(5), "{}", short(&recorded));
    assert_eq!(recorded["recorded"]["summary"], json!("Create index email_name on people"));
    // The other changes are recorded by the pages which make them : this page does not take statements.
    let statements = json!({ "record": { "script": "add_people" }, "change": { "operation": "RUN_SCRIPT", "instance": instance, "database": shop, "statements": ["db.createCollection(\"x\")"] } });
    let (status, _) = panel.ask(Method::POST, &recorder("record"), Some(&statements)).await;
    assert_ne!(status, 200);

    // A new script can not take a name there is ; a script which is not there takes nothing. The changes were made.
    let report = run("db.createCollection(\"twice\")", new_script).await;
    assert!(report["recordError"].as_str().is_some_and(|said| said.contains("is there already")), "{}", short(&report));
    let report = run("db.twice.drop()", json!({ "script": "nowhere" })).await;
    assert!(
        report["recordError"].as_str().is_some_and(|said| said.contains("no migration script")),
        "{}",
        short(&report)
    );

    // The pages of the recorder : the script, its changes, what became of each here.
    let scripts = panel.data(Method::POST, &recorder("scripts"), Some(&json!({}))).await;
    let listed =
        scripts.as_array().expect("scripts").iter().find(|script| script["name"] == json!("add_people")).cloned();
    let listed = listed.expect("the script");
    assert_eq!(
        (
            listed["recorder"].clone(),
            listed["changes"].clone(),
            listed["pending"].clone(),
            listed["executedHere"].clone()
        ),
        (json!(true), json!(5), json!(0), json!(true)),
        "{}",
        short(&listed)
    );
    let script_id = listed["_id"].as_str().expect("an id").to_owned();
    let changes = panel.data(Method::POST, &recorder("changes"), Some(&json!({ "script": "add_people" }))).await;
    let list = changes["changes"].as_array().expect("changes").clone();
    let operations: Vec<&str> = list.iter().filter_map(|change| change["operation"].as_str()).collect();
    assert_eq!(operations, ["CREATE_TABLE", "RUN_SCRIPT", "RUN_SCRIPT", "DROP_TABLE", "CREATE_INDEX"]);
    assert!(list.iter().all(|change| change["here"]["how"] == json!("RECORDED_HERE")), "{}", short(&changes));
    assert_eq!(
        list[1]["statements"].as_array().map(Vec::len),
        Some(1),
        "the read is not recorded : {}",
        short(&list[1])
    );
    assert_eq!(list[0]["database"], json!(shop), "the database of the change");
    let ids: Vec<Value> = list.iter().map(|change| change["id"].clone()).collect();
    // The script is code : the list between its markers, and the call which makes it.
    let row = panel.rows("databases-migration", &user).await.into_iter().find(|row| row["name"] == json!("add_people"));
    let row = row.expect("the script");
    let code = row["dbMigrationScriptCode"].as_str().unwrap_or_default();
    assert!(code.contains("// <am-recorded-changes>") && code.contains("g.sys.system.applyRecordedChanges"), "{code}");
    assert!(row["dbMigrationScriptCodeJS"].as_str().is_some_and(|js| js.contains("applyRecordedChanges")));

    // Another server : the database is not there, and nothing of the changes was made there.
    let (status, removed) = remove_shop().await;
    assert_eq!(status, 200, "{}", short(&removed));
    let forgot = panel.data(Method::POST, &recorder("mark"), Some(&json!({ "ids": ids, "made": false }))).await;
    assert_eq!(forgot["marked"], json!(5));
    assert!(!collections(panel, &api_path, &instance, &shop).await.contains(&"people".to_owned()));
    let execute = |id: String| {
        let body = json!([id]);
        async move { panel.ask(Method::POST, "/api/sites/instances/execute-data-migration-script", Some(&body)).await }
    };
    let (status, answer) = execute(script_id.clone()).await;
    assert_eq!(status, 200, "{}", short(&answer));
    let there = collections(panel, &api_path, &instance, &shop).await;
    assert!(there.contains(&"people".to_owned()) && !there.contains(&"scratch".to_owned()), "{there:?}");
    let described =
        panel.data(Method::POST, &designer("describe"), Some(&json!({ "database": shop, "table": "people" }))).await;
    let indexes: Vec<&str> = described["design"]["indexes"]
        .as_array()
        .map(|indexes| indexes.iter().filter_map(|index| index["name"].as_str()).collect())
        .unwrap_or_default();
    assert!(indexes.contains(&"name_1") && indexes.contains(&"email_name"), "{}", short(&described));
    let changes = panel.data(Method::POST, &recorder("changes"), Some(&json!({ "script": "add_people" }))).await;
    assert_eq!(changes["pending"], json!(0), "{}", short(&changes));
    assert!(changes["changes"].as_array().expect("changes").iter().all(|change| change["here"]["how"] == json!("RUN")));
    // The next deploy : nothing runs again.
    let (status, answer) = execute(script_id.clone()).await;
    assert_eq!(status, 200, "{}", short(&answer));

    // A third server, where `people` is there already (it never ran the script) : what the first change makes is
    // found there and left as it is, noted as found, and the changes after it run.
    let (status, removed) = remove_shop().await;
    assert_eq!(status, 200, "{}", short(&removed));
    panel.data(Method::POST, &recorder("mark"), Some(&json!({ "ids": ids, "made": false }))).await;
    run("db.createCollection(\"people\")", Value::Null).await;
    run("db.people.createIndex({ \"email\": 1 }, { \"name\": \"email_1\", \"unique\": true })", Value::Null).await;
    let (status, answer) = execute(script_id.clone()).await;
    assert_eq!(status, 200, "{}", short(&answer));
    let changes = panel.data(Method::POST, &recorder("changes"), Some(&json!({ "script": "add_people" }))).await;
    assert_eq!(changes["pending"], json!(0), "{}", short(&changes));
    let list = changes["changes"].as_array().expect("changes").clone();
    assert_eq!(list[0]["here"]["how"], json!("FOUND"), "{}", short(&changes));
    assert!(list[1..].iter().all(|change| change["here"]["how"] == json!("RUN")), "{}", short(&changes));
    let there = collections(panel, &api_path, &instance, &shop).await;
    assert!(there.contains(&"people".to_owned()) && !there.contains(&"scratch".to_owned()), "{there:?}");
    // A person says this server has a change (made by hand) : taken as made.
    panel
        .data(Method::POST, &recorder("mark"), Some(&json!({ "script": "add_people", "ids": [ids[0].clone()] })))
        .await;
    let (status, answer) = execute(script_id.clone()).await;
    assert_eq!(status, 200, "{}", short(&answer));
    let changes = panel.data(Method::POST, &recorder("changes"), Some(&json!({ "script": "add_people" }))).await;
    assert_eq!(changes["pending"], json!(0), "{}", short(&changes));
    assert_eq!(changes["changes"][0]["here"]["how"], json!("MARKED"));

    // A change taken out of the script : the servers which did not make it never will.
    let taken = panel
        .data(Method::POST, &recorder("remove-change"), Some(&json!({ "script": "add_people", "id": ids[2] })))
        .await;
    assert_eq!(taken["changes"], json!(4));

    // The database of the test is removed, by the page of databases.
    let (status, dropped) = remove_shop().await;
    let failed = dropped["data"]["report"]["failed"].clone();
    assert_eq!((status, failed), (200, json!(0)), "{}", short(&dropped));
    installation.end().await;
}

/// A migration script the panel records its changes into, pulled with a change another server recorded : the pull says
/// the script has to run again here (`executedMigrationScripts`), so the next deploy makes the new change and skips
/// the ones made already. A pull which leaves the code of the script as it is leaves it marked as run. It needs git on
/// the machine, as the test of git does.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_pull_which_brings_a_recorded_change_runs_its_script_again() {
    if !std::process::Command::new("git").arg("--version").output().is_ok_and(|output| output.status.success()) {
        return;
    }
    let Some(mut installation) = Installation::start("recorder_pulled", &IMAGES).await else { return };
    let folder = installation.folder.path().to_path_buf();
    let served = seeded_repository(&folder);
    let bare = served.join("account.git");
    let git_port = serve_git(served).await;
    let admin = installation.first_admin().await;
    let panel = &installation.panel;
    let user = admin["_id"].as_str().expect("an id").to_owned();
    let api_path = admin["apiPath"].as_str().expect("a path").to_owned();
    panel.mongodb_instance(&user).await;
    let instance = panel
        .rows("instances", &user)
        .await
        .first()
        .and_then(|instance| instance["name"].as_str().map(str::to_owned))
        .expect("the sample instance");
    let url = format!("http://tester:secret@127.0.0.1:{git_port}/account.git");
    let git_of_user = json!({ "gitUrlWithCredentials": for_the_way(&url), "gitBranch": "main", "gitCommitUserEmail": "committer@example.com" });
    panel.data(Method::PUT, &format!("/api/sites/users/{user}"), Some(&git_of_user)).await;
    let executed = || async {
        panel.data(Method::GET, &format!("/api/sites/users/{user}"), None).await["executedMigrationScripts"]
            ["add_people"]
            .clone()
    };
    let recorder = |name: &str| format!("/api/sites/instances/{api_path}/migration-recorder/{name}");

    // A script of the recorder, made from the panel and pushed : it has no change yet, so it counts as run here.
    let made =
        panel.data(Method::POST, &recorder("create"), Some(&json!({ "name": "add_people", "label": "People" }))).await;
    assert_eq!((made["script"].clone(), made["changes"].clone()), (json!("add_people"), json!(0)), "{}", short(&made));
    assert_eq!(executed().await, json!(true));
    let (status, pushed) = panel
        .git(&api_path, "commit-changes-to-branch", &json!({ "commitMessage": "everything", "commitItems": [] }))
        .await;
    assert!(status == 200 && pushed["data"]["ok"] == json!(true), "the push : {status} {}", short(&pushed));

    // A pull which leaves the script as it is.
    let (status, pulled) = panel.git(&api_path, "sync-branch", &json!({})).await;
    assert!(status == 200 && pulled["data"] == json!(true), "the first pull : {status} {}", short(&pulled));
    assert_eq!(executed().await, json!(true), "a script the pull did not change is still run here");

    // Another server recorded a change into the script and pushed it.
    git(&folder, &["clone", "--quiet", "--branch", "main", bare.to_str().expect("a path"), "other-server"]);
    let clone = folder.join("other-server");
    let files = git(&clone, &["ls-files"]);
    let path = files
        .lines()
        .find(|path| {
            path.starts_with("src/database_migrations/") && path.contains("add_people") && path.ends_with(".ts")
        })
        .map(str::to_owned)
        .unwrap_or_else(|| panic!("the code of the script in the branch :\n{files}"));
    let code = std::fs::read_to_string(clone.join(&path)).expect("the code of the script");
    let change = json!({
        "id": "20261023-090000-a1b2c3",
        "operation": "RUN_SCRIPT",
        "summary": "Run a script on shop",
        "instance": instance,
        "database": "shop",
        "statements": ["db.runCommand({ \"create\": \"people\" })"],
        "recordedAt": "2026-10-23T09:00:00.000Z",
        "recordedBy": "Other <other@example.com>",
    });
    let changed = code.replace(
        "const CHANGES: T.IRecordedChange[] = [];",
        &format!(
            "const CHANGES: T.IRecordedChange[] = [\n{}\n];",
            serde_json::to_string_pretty(&change).expect("JSON")
        ),
    );
    assert_ne!(changed, code, "the region of a script with no change :\n{code}");
    std::fs::write(clone.join(&path), &changed).expect("the code of the script");
    git(
        &clone,
        &["-c", "user.name=Other", "-c", "user.email=other@example.com", "commit", "-qam", "a recorded change"],
    );
    git(&clone, &["push", "-q", "origin", "main"]);

    // The pull brings the change : the script runs again on the next deploy, where the change waits to be made.
    let (status, pulled) = panel.git(&api_path, "sync-branch", &json!({})).await;
    assert!(status == 200 && pulled["data"] == json!(true), "the second pull : {status} {}", short(&pulled));
    let script = panel
        .rows("databases-migration", &user)
        .await
        .into_iter()
        .find(|script| script["name"] == json!("add_people"))
        .expect("the script");
    assert!(
        script["dbMigrationScriptCode"].as_str().is_some_and(|code| code.contains("20261023-090000-a1b2c3")),
        "the code the branch has : {}",
        script["dbMigrationScriptCode"]
    );
    assert_eq!(executed().await, json!(false), "the script runs again on the next deploy");
    let changes = panel.data(Method::POST, &recorder("changes"), Some(&json!({ "script": "add_people" }))).await;
    assert_eq!(
        (changes["pending"].clone(), changes["changes"][0]["id"].clone(), changes["changes"][0]["here"].clone()),
        (json!(1), json!("20261023-090000-a1b2c3"), Value::Null),
        "{}",
        short(&changes)
    );
    installation.end().await;
}

/// The settings of a custom API which makes recorded changes : open to everybody, on `/recorded-changes`.
const RECORDING_API_INFO: &str = "import * as T from 'types';\nlet customApi: T.ICustomApiSettingsTypes = <any>{\n    name: 'recorded_changes',\n    path: '/recorded-changes',\n    requestMethod: T.ERequestMethod.POST,\n    enableCaching: false,\n    apiAccessType: T.EAPIAccessType.IS_PUBLIC,\n};\nmodule.exports = customApi;\n";

/// The code of a custom API which makes `changes` (and answers with what became of each), or only looks at them
/// (`dry_run`).
fn recording_api_code(changes: &[Value], dry_run: bool) -> String {
    let list = serde_json::to_string_pretty(&Value::Array(changes.to_vec())).expect("JSON");
    format!(
        "import * as T from 'types';\n\nconst CHANGES: T.IRecordedChange[] = {list};\n\nasync function main(g: T.IAMGlobal) {{\n    return await g.sys.system.applyRecordedChanges({{ changes: CHANGES, dryRun: {dry_run}, script: 'from_a_custom_api' }});\n}}\nmodule.exports = main;\n"
    )
}

/// The recorded changes of a migration script are made by other code than a deploy too : the code of the script sent
/// from the page of API testing (it runs as a custom API runs : it was refused there with « runs in a database
/// migration script only, not in CUSTOM_APIS »), a custom API which calls `applyRecordedChanges`, and its code sent
/// from the same page. The Database Migration page then says the change was made here. A collection the script made,
/// removed by hand, is made again by the script sent again (it answered `ALREADY_APPLIED` and made nothing before).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_page_of_api_testing_and_a_custom_api_make_the_recorded_changes() {
    let Some(mut installation) = Installation::start("recorder_from_code", &IMAGES).await else { return };
    let admin = installation.first_admin().await;
    let port = installation.port;
    let panel = &installation.panel;
    let user = admin["_id"].as_str().expect("an id").to_owned();
    let api_path = admin["apiPath"].as_str().expect("a path").to_owned();
    panel.mongodb_instance(&user).await;
    let instance =
        panel.rows("instances", &user).await.into_iter().find(|instance| instance["type"] == json!("MONGO_DB"));
    let instance =
        instance.and_then(|instance| instance["name"].as_str().map(str::to_owned)).expect("the sample instance");
    sample_secret_on_the_scratch_server(panel, &user).await;
    // The database of the changes : a database of the test.
    let real = format!("am_recorder_code_{}", std::process::id());
    let recorder = |name: &str| format!("/api/sites/instances/{api_path}/migration-recorder/{name}");
    let change = |id: &str, collection: &str| {
        json!({
            "id": id, "operation": "RUN_SCRIPT", "summary": format!("Make {collection}"), "instance": instance,
            "database": real, "statements": [format!("db.createCollection(\"{collection}\")")],
        })
    };
    let people = change("20261125-130000-c0de01", "people");
    let orders = change("20261125-130100-c0de02", "orders");
    let invoices = change("20261125-130200-c0de03", "invoices");

    // A script of the recorder, which holds a change written by hand : the collection `people`, not made here yet.
    let made =
        panel.data(Method::POST, &recorder("create"), Some(&json!({ "name": "code_people", "label": "People" }))).await;
    assert_eq!(made["script"], json!("code_people"), "{}", short(&made));
    let row =
        panel.rows("databases-migration", &user).await.into_iter().find(|row| row["name"] == json!("code_people"));
    let row = row.expect("the script");
    let script_id = row["_id"].as_str().expect("an id").to_owned();
    let empty = row["dbMigrationScriptCode"].as_str().expect("its code").to_owned();
    let listed = serde_json::to_string_pretty(&Value::Array(vec![people.clone()])).expect("JSON");
    let code = empty.replace(
        "const CHANGES: T.IRecordedChange[] = [];",
        &format!("const CHANGES: T.IRecordedChange[] = {listed};"),
    );
    assert_ne!(code, empty, "the region of a script with no change :\n{empty}");
    assert!(code.contains("await g.sys.system.applyRecordedChanges({ changes: CHANGES });"), "{code}");
    // Saved as the editor of the page saves it : the code is compiled with the save.
    let saved = json!({ "dbMigrationScriptCode": code });
    panel.data(Method::PUT, &format!("/api/sites/databases-migration/{script_id}"), Some(&saved)).await;
    let changes = panel.data(Method::POST, &recorder("changes"), Some(&json!({ "script": "code_people" }))).await;
    assert_eq!(
        (changes["pending"].clone(), changes["changes"][0]["here"].clone()),
        (json!(1), Value::Null),
        "{}",
        short(&changes)
    );

    // The page of API testing sends the code of the script : the change is made, once. The script answers what
    // became of each change (`status : summary`).
    let test_path = format!("/api/custom-api/{api_path}/test--hook");
    let script = (script_id.as_str(), "MIGRATION_SCRIPT");
    let (status, answer) = sent_from_the_page_of_api_testing(port, &api_path, &test_path, &code, script).await;
    assert_eq!((status, &answer["success"]), (200, &json!(true)), "{}", short(&answer));
    assert_eq!(answer["data"], json!(["APPLIED : Make people"]), "{}", short(&answer));
    assert!(collections(panel, &api_path, &instance, &real).await.contains(&"people".to_owned()));
    let changes = panel.data(Method::POST, &recorder("changes"), Some(&json!({ "script": "code_people" }))).await;
    assert_eq!(
        (changes["pending"].clone(), changes["changes"][0]["here"]["how"].clone()),
        (json!(0), json!("RUN")),
        "{}",
        short(&changes)
    );
    // Sent again : made already.
    let (status, answer) = sent_from_the_page_of_api_testing(port, &api_path, &test_path, &code, script).await;
    assert_eq!((status, &answer["data"]), (200, &json!(["ALREADY_APPLIED : Make people"])), "{}", short(&answer));
    // The collection removed by hand, in the editor of scripts of the designer, without recording : the script sent
    // again makes it again (it answered ALREADY_APPLIED and made nothing before), and once only.
    let editor = format!("/api/sites/instances/{api_path}/table-designer/{instance}/run-script");
    let (status, ran) =
        panel.ask(Method::POST, &editor, Some(&json!({ "database": real, "script": "db.people.drop();" }))).await;
    assert_eq!((status, ran["data"]["failed"].clone()), (200, json!(0)), "{}", short(&ran));
    assert!(!collections(panel, &api_path, &instance, &real).await.contains(&"people".to_owned()));
    let (status, answer) = sent_from_the_page_of_api_testing(port, &api_path, &test_path, &code, script).await;
    assert_eq!((status, &answer["data"]), (200, &json!(["APPLIED : Make people"])), "{}", short(&answer));
    assert!(collections(panel, &api_path, &instance, &real).await.contains(&"people".to_owned()));
    let (status, answer) = sent_from_the_page_of_api_testing(port, &api_path, &test_path, &code, script).await;
    assert_eq!((status, &answer["data"]), (200, &json!(["ALREADY_APPLIED : Make people"])), "{}", short(&answer));

    // A custom API which makes changes, called by anybody : it makes the new one, and finds the other made already.
    let both = [people.clone(), orders.clone()];
    panel
        .data(
            Method::POST,
            "/api/sites/functions",
            Some(&json!({
                "user": user, "apiDocs": "", "functionBasicInfo": RECORDING_API_INFO,
                "functionCode": recording_api_code(&both, false),
            })),
        )
        .await;
    let api_url = format!("/api/custom-api/{api_path}/recorded-changes");
    let (status, answer) = panel.ask_as(None, Method::POST, &api_url, Some(&json!({}))).await;
    assert_eq!(status, 200, "{}", short(&answer));
    assert_eq!(statuses(&answer["data"]), ["ALREADY_APPLIED", "APPLIED"], "{}", short(&answer));
    assert!(collections(panel, &api_path, &instance, &real).await.contains(&"orders".to_owned()));
    let (status, answer) = panel.ask_as(None, Method::POST, &api_url, Some(&json!({}))).await;
    assert_eq!(status, 200, "{}", short(&answer));
    assert_eq!(statuses(&answer["data"]), ["ALREADY_APPLIED", "ALREADY_APPLIED"], "{}", short(&answer));

    // The code of the custom API changed in the editor of the page of API testing, and sent from there : it looks at
    // one more change, which would run, and makes nothing.
    let custom_api =
        panel.rows("functions", &user).await.into_iter().find(|api| api["name"] == json!("recorded_changes"));
    let custom_api = custom_api.expect("the custom API");
    let api_id = custom_api["_id"].as_str().expect("an id").to_owned();
    let three = [people, orders, invoices];
    let looking = recording_api_code(&three, true);
    let api = (api_id.as_str(), "CUSTOM_APIS");
    let (status, answer) = sent_from_the_page_of_api_testing(port, &api_path, &api_url, &looking, api).await;
    assert_eq!(status, 200, "{}", short(&answer));
    assert_eq!(statuses(&answer["data"]), ["ALREADY_APPLIED", "ALREADY_APPLIED", "PENDING"], "{}", short(&answer));
    assert!(!collections(panel, &api_path, &instance, &real).await.contains(&"invoices".to_owned()));

    // The database of the test is removed, by the page of databases.
    let designer = format!("/api/sites/instances/{api_path}/table-designer/{instance}/drop-database");
    let (status, dropped) = panel.ask(Method::POST, &designer, Some(&json!({ "database": real, "run": true }))).await;
    assert_eq!((status, dropped["data"]["report"]["failed"].clone()), (200, json!(0)), "{}", short(&dropped));
    installation.end().await;
}
