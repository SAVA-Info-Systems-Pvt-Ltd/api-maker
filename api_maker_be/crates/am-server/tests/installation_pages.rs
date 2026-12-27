//! The pages of an installation which change the installation itself, on one of its own : accounts made, changed and
//! removed by another program (`operate-api-maker-using-api`) from a repository, with their deployment address; the
//! routes of the models as the people of two accounts are answered by them; and the pages of the panel as a person who
//! is not the root user sees them.
//!
//! The test needs what a server needs (`tests/common`), and git on the machine : it does nothing without them.

#![expect(clippy::expect_used, reason = "a test says what it expects")]

use http::Method;
use serde_json::{Value, json};

mod common;

use common::{COMMUNICATION, Installation, TOKEN, for_the_way, seeded_repository, serve_git, short};

/// The token another program operates the installation with : at least 48 characters.
const PROGRAM: &str = "the token of the other program, 48 characters long";

/// The users a new installation is made with : the test signs in as they do.
const DEFAULT_USERS: &str = include_str!("../../am-core/assets/standalone/default-users.json");

fn default_user(kind: &str) -> (String, String) {
    let users: Value = serde_json::from_str(DEFAULT_USERS).expect("the default users");
    let user = users
        .as_array()
        .and_then(|users| users.iter().find(|user| user["userType"] == json!(kind)))
        .cloned()
        .expect("a user of the kind");
    (user["email"].as_str().expect("an email").to_owned(), user["password"].as_str().expect("a password").to_owned())
}

fn from_the_way(sent: &str) -> String {
    am_crypto::passphrase::decrypt(am_crypto::passphrase::Cipher::Aes, sent, COMMUNICATION).expect("decrypted")
}

/// The token of a person who signs in with its password (the token of the process stands for the captcha).
async fn sign_in(installation: &Installation, email: &str, password: &str) -> String {
    let body = json!({ "email": email, "password": for_the_way(password), "captcha": TOKEN });
    let (status, answer) = installation.panel.ask_as(None, Method::POST, "/api/sites/users/login", Some(&body)).await;
    assert_eq!(status, 200, "{}", short(&answer));
    answer["data"]["accessToken"].as_str().map(str::to_owned).unwrap_or_else(|| panic!("a token : {}", short(&answer)))
}

/// The token of one of the users a new installation is made with.
async fn token_of(installation: &Installation, kind: &str) -> String {
    let (email, password) = default_user(kind);
    sign_in(installation, &email, &password).await
}

/// The paths of the models which have routes (`/api/sites/<path>`).
fn model_paths() -> Vec<&'static str> {
    am_core::sites::models::ALL.iter().map(|spec| spec.path).collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn another_program_makes_an_account_from_a_repository_and_deploys_it() {
    if !std::process::Command::new("git").arg("--version").output().is_ok_and(|output| output.status.success()) {
        return;
    }
    let Some(mut installation) = Installation::start("operate_by_api", &[]).await else { return };
    let served = seeded_repository(installation.folder.path());
    let git_port = serve_git(served).await;
    let admin = installation.first_admin().await;
    let panel = &installation.panel;
    let (user, api_path) =
        (admin["_id"].as_str().expect("an id").to_owned(), admin["apiPath"].as_str().expect("a path").to_owned());
    let operate = |body: Value| async move {
        panel.ask_as(None, Method::POST, "/api/sites/root-user-settings/operate-api-maker-using-api", Some(&body)).await
    };

    // The items of the first account go to the repository : the account another program makes is made from them.
    panel.sample_items(&user).await;
    let url = format!("http://tester:secret@127.0.0.1:{git_port}/account.git");
    panel
        .data(
            Method::PUT,
            &format!("/api/sites/users/{user}"),
            Some(&json!({ "gitUrlWithCredentials": for_the_way(&url), "gitBranch": "main" })),
        )
        .await;
    let (status, pushed) = panel
        .git(&api_path, "commit-changes-to-branch", &json!({ "commitMessage": "the items", "commitItems": [] }))
        .await;
    assert!(status == 200 && pushed["data"]["ok"] == json!(true), "{}", short(&pushed));
    let secret = panel.rows("secrets", &user).await.into_iter().next().expect("the default secret");
    let keys_code = from_the_way(secret["keysCode"].as_str().expect("the code of the secret"));

    // Nothing is done until the root user names the token the other program sends, and not while the feature is off.
    let create = |token: &str, path: &str| {
        json!({
            "token": token, "operation": "CREATE_ADMIN_USER",
            "payload": {
                "user": { "name": "Second", "email": format!("{path}@example.com"), "password": "the password of the second", "apiPath": path, "gitUrlWithCredentials": url, "gitBranch": "main" },
                "secret": { "name": "Default", "keysCode": keys_code },
            },
        })
    };
    let (status, no_token) = operate(create(PROGRAM, "second")).await;
    assert_eq!(
        (status, no_token["errors"][0]["message"].as_str()),
        (403, Some("Please set communication token from root user settings.")),
        "{}",
        short(&no_token)
    );
    panel
        .data(
            Method::PUT,
            "/api/sites/root-user-settings/set-root-user-settings",
            Some(&json!({ "operateUsingApi": false })),
        )
        .await;
    let (status, off) = operate(create(PROGRAM, "second")).await;
    assert_eq!(
        (status, off["errors"][0]["message"].as_str()),
        (403, Some("Operate using API feature is not enabled.")),
        "{}",
        short(&off)
    );
    panel
        .data(
            Method::PUT,
            "/api/sites/root-user-settings/set-root-user-settings",
            Some(&json!({ "operateUsingApi": true })),
        )
        .await;
    let (status, no_token) = operate(create(PROGRAM, "second")).await;
    assert_eq!(
        (status, no_token["errors"][0]["message"].as_str()),
        (403, Some("Please set communication token from root user settings."))
    );
    let settings = json!({ "operateUsingApi": true, "rootUserCommunicationToken": for_the_way(PROGRAM) });
    panel.data(Method::PUT, "/api/sites/root-user-settings/set-root-user-settings", Some(&settings)).await;
    let (status, wrong) =
        operate(create("another token, as long as a token has to be : 48 characters", "second")).await;
    assert_eq!(
        (status, wrong["errors"][0]["message"].as_str()),
        (401, Some("Unauthorized. Invalid communication token."))
    );
    let (status, invalid) = operate(json!({ "token": PROGRAM })).await;
    assert_eq!(status, 400, "a body without its operation is refused : {}", short(&invalid));

    // The account is made : as the panel makes one, with the items of its branch, the secret which was sent, and an
    // address which deploys it.
    let (status, made) = operate(create(PROGRAM, "second")).await;
    assert_eq!(status, 200, "{}", short(&made));
    let made = &made["data"];
    assert_eq!(
        (made["userResponse"]["apiPath"].as_str(), made["userResponse"]["userType"].as_str()),
        (Some("second"), Some("ADMIN")),
        "{}",
        short(made)
    );
    assert!(made["userResponse"]["password"].is_null(), "the answer has no secret of the account");
    assert_eq!(
        (made["gitPullResponse"].clone(), made["secretSaveResponse"].clone()),
        (json!(true), json!(true)),
        "{}",
        short(made)
    );
    let second =
        panel.data(Method::POST, "/api/sites/users/query", Some(&json!({ "find": { "apiPath": "second" } }))).await;
    let second_id = second[0]["_id"].as_str().expect("the account").to_owned();
    for model in ["functions", "schemas", "groups", "am-events", "utility-classes"] {
        assert_eq!(
            panel.rows(model, &second_id).await.len(),
            panel.rows(model, &user).await.len(),
            "the '{model}' of the branch"
        );
    }
    assert_eq!(panel.rows("secrets", &second_id).await.len(), 1, "the secret which was sent is its only one");
    let (status, twice) = operate(create(PROGRAM, "second")).await;
    assert_eq!(
        (status, twice["errors"][0]["message"].as_str()),
        (400, Some("User already exists with apiPath : 'second'"))
    );

    // Its deployment address pulls its branch again : what was removed meanwhile is back.
    let address = made["deploymentHookResponse"]["deploymentUrl"].as_str().expect("an address").to_owned();
    let path = address.split_once("/api/").map(|(_, path)| format!("/api/{path}")).expect("a path of the server");
    let event = panel.rows("am-events", &second_id).await.into_iter().next().expect("the event of the branch");
    panel.data(Method::DELETE, &format!("/api/sites/am-events/{}", event["_id"].as_str().expect("an id")), None).await;
    let (status, deployed) = panel.ask_as(None, Method::GET, &path, None).await;
    assert_eq!(status, 200, "{}", short(&deployed));
    assert_eq!(panel.rows("am-events", &second_id).await.len(), 1, "the deployment put the event back");
    let (status, refused) = panel.ask_as(None, Method::GET, &path.replace("token=", "token=x"), None).await;
    assert_ne!(status, 200, "a deployment with another token is refused : {}", short(&refused));
    // Only the addresses the hook names may deploy : a call from another one is refused, and where it came from is
    // kept for the page of the hook (so the address can be added), until the list is cleared.
    let hook = panel
        .rows("deployment-hooks", &second_id)
        .await
        .into_iter()
        .next()
        .expect("the deployment hook of the account");
    let only = json!({ "allowedIPs": [{ "_id": bson::oid::ObjectId::new().to_hex(), "hookAllowedIP": "10.9.8.7" }] });
    panel
        .data(
            Method::PUT,
            &format!("/api/sites/deployment-hooks/{}", hook["_id"].as_str().expect("an id")),
            Some(&only),
        )
        .await;
    let (status, refused) = panel.ask_as(None, Method::GET, &path, None).await;
    assert!(
        status != 200 && refused.to_string().contains("You are not allowed to perform deployment."),
        "{}",
        short(&refused)
    );
    let hits = panel
        .data(Method::POST, "/api/sites/deployment-hooks/second/get-list-of-recent-hits-from-ips", Some(&json!({})))
        .await;
    assert!(
        hits.as_array()
            .is_some_and(|hits| !hits.is_empty() && hits.iter().all(|hit| hit["hitReceivedFromIP"].is_string())),
        "{}",
        short(&hits)
    );
    panel
        .data(Method::POST, "/api/sites/deployment-hooks/second/clear-list-of-recent-hits-from-ips", Some(&json!({})))
        .await;
    let hits = panel
        .data(Method::POST, "/api/sites/deployment-hooks/second/get-list-of-recent-hits-from-ips", Some(&json!({})))
        .await;
    assert_eq!(hits, json!([]));
    let (status, unknown) = panel
        .ask(
            Method::POST,
            "/api/sites/deployment-hooks/no-such-account/get-list-of-recent-hits-from-ips",
            Some(&json!({})),
        )
        .await;
    assert!(
        status != 200 && unknown.to_string().contains("Invalid user path 'no-such-account' provided."),
        "{}",
        short(&unknown)
    );
    // The counters of the APIs of the account, for its dashboard.
    let (status, dashboard) =
        panel.ask(Method::GET, &format!("/api/sites/admin-dashboards/get-admin-dashboard/{second_id}"), None).await;
    assert_eq!(status, 200, "{}", short(&dashboard));

    // Changed, its secret replaced, removed.
    let update = json!({ "token": PROGRAM, "operation": "UPDATE_ADMIN_USER", "payload": { "find": { "apiPath": "second" }, "updateData": { "name": "Second renamed" } } });
    let (status, updated) = operate(update).await;
    assert_eq!(status, 200, "{}", short(&updated));
    let renamed = panel.data(Method::GET, &format!("/api/sites/users/{second_id}"), None).await;
    assert_eq!(renamed["name"], json!("Second renamed"));
    let new_secret = json!({ "token": PROGRAM, "operation": "UPDATE_SECRET", "payload": { "apiPath": "second", "keysCode": keys_code } });
    let (status, replaced) = operate(new_secret).await;
    assert_eq!(status, 200, "{}", short(&replaced));
    // A list of operations is answered as a list; an operation nobody knows is answered with nothing.
    let both = json!([
        { "token": PROGRAM, "operation": "UPDATE_ADMIN_USER", "payload": { "find": { "apiPath": "second" }, "updateData": { "name": "Second" } } },
        { "token": PROGRAM, "operation": "DELETE_ADMIN_USER", "payload": { "apiPath": "second" } },
    ]);
    // What the two accounts hold in every model, before the second is removed.
    let mut held = Vec::new();
    for model in model_paths() {
        held.push((model, panel.rows(model, &second_id).await.len(), panel.rows(model, &user).await.len()));
    }
    for model in ["secrets", "api-users", "groups", "functions", "schemas", "utility-classes", "deployment-hooks"] {
        assert!(
            held.iter().any(|(path, of_second, _)| *path == model && *of_second > 0),
            "the second account has '{model}'"
        );
    }
    let (status, answers) = operate(both).await;
    assert_eq!((status, answers["data"].as_array().map(Vec::len)), (200, Some(2)), "{}", short(&answers));
    assert_eq!(answers["data"][1], json!(true), "{}", short(&answers));
    let gone =
        panel.data(Method::POST, "/api/sites/users/query", Some(&json!({ "find": { "apiPath": "second" } }))).await;
    assert_eq!(gone, json!([]), "the account is removed");
    // With everything it held, as the panel removes an account : its secrets, its API users, its items. The first
    // account has all of its own.
    for (model, _, of_first) in held {
        assert_eq!(panel.rows(model, &second_id).await.len(), 0, "'{model}' of the removed account are left");
        assert_eq!(panel.rows(model, &user).await.len(), of_first, "'{model}' of the first account");
    }
    // An account which is not there : nothing to change, nothing to remove.
    for missing in ["UPDATE_ADMIN_USER", "UPDATE_SECRET"] {
        let payload = if missing == "UPDATE_ADMIN_USER" {
            json!({ "find": { "apiPath": "second" }, "updateData": { "name": "x" } })
        } else {
            json!({ "apiPath": "second", "keysCode": keys_code })
        };
        let (status, answer) = operate(json!({ "token": PROGRAM, "operation": missing, "payload": payload })).await;
        assert_ne!(status, 200, "{missing} of an account which is not there : {}", short(&answer));
    }
    let (status, nothing) =
        operate(json!({ "token": PROGRAM, "operation": "DELETE_ADMIN_USER", "payload": { "apiPath": "second" } }))
            .await;
    assert_eq!((status, nothing["data"].clone()), (200, json!(false)));
    installation.end().await;
}

/// A path with its parameters filled in : the account it names, and `x` for what names something else.
fn filled(pattern: &str, api_path: &str, account: &str) -> String {
    let parts: Vec<&str> = pattern
        .split('/')
        .map(|part| match part {
            ":apiPath" => api_path,
            ":adminUserId" | ":adminId" => account,
            part if part.starts_with(':') => "x",
            part => part,
        })
        .collect();
    parts.join("/")
}

/// The pages which are found outside the table of the router, each with the account of its path.
const OTHER_PAGES: [(&str, &str); 31] = [
    ("POST", "/api/sites/git/:apiPath/get-git-branch-list"),
    ("POST", "/api/sites/git/:apiPath/commit-changes-to-branch"),
    ("POST", "/api/sites/git/:apiPath/get-git-status"),
    ("POST", "/api/sites/git/:apiPath/sync-branch"),
    ("POST", "/api/sites/git/:apiPath/create-branch"),
    ("POST", "/api/sites/git/:apiPath/delete-branch"),
    ("POST", "/api/sites/git/:apiPath/revert-git-changes"),
    ("POST", "/api/sites/git/:apiPath/get-git-item-history"),
    ("POST", "/api/sites/git/:apiPath/revert-git-item-to-version"),
    ("POST", "/api/sites/am-test-cases/:apiPath/run"),
    ("POST", "/api/sites/am-test-cases/:apiPath/run/r1/cancel"),
    ("GET", "/api/sites/am-test-cases/:apiPath/run/last"),
    ("DELETE", "/api/sites/am-test-cases/:apiPath/run/last"),
    ("DELETE", "/api/sites/am-test-cases/:apiPath/run/last/coverage"),
    ("POST", "/api/sites/am-test-cases/:apiPath/test-all-selected-test-cases"),
    ("POST", "/api/sites/am-security-reports/:apiPath/scan"),
    ("POST", "/api/sites/am-security-reports/:apiPath/report"),
    ("POST", "/api/sites/am-security-reports/:apiPath/action"),
    ("POST", "/api/sites/am-security-reports/:apiPath/export"),
    ("POST", "/api/sites/am-security-reports/:apiPath/settings"),
    ("GET", "/api/sites/instances/:apiPath/get-full-system-information"),
    ("POST", "/api/sites/database-installer/:apiPath/catalog"),
    ("POST", "/api/sites/database-installer/:apiPath/suggest"),
    ("POST", "/api/sites/database-installer/:apiPath/install"),
    ("POST", "/api/sites/database-installer/:apiPath/job"),
    ("POST", "/api/sites/database-installer/:apiPath/list"),
    ("POST", "/api/sites/database-installer/:apiPath/action"),
    ("POST", "/api/sites/database-installer/:apiPath/logs"),
    ("POST", "/api/sites/database-installer/:apiPath/details"),
    ("POST", "/api/sites/database-installer/:apiPath/attach"),
    ("POST", "/api/sites/database-installer/:apiPath/remove"),
];

/// How many files are in a folder, and in the ones in it.
fn files_in(folder: &std::path::Path) -> usize {
    let paths = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path());
    paths.map(|path| if path.is_dir() { files_in(&path) } else { 1 }).sum()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_pages_of_the_panel_answer_a_person_for_its_own_account_only() {
    const OTHER_PAGE: &str = am_core::sites::reach::PAGE_OF_OTHER_ACCOUNT;
    const OTHER_ACCOUNT: &str = am_core::sites::reach::OTHER_ACCOUNT;
    let Some(mut installation) = Installation::start("reach_pages", &[]).await else { return };
    let admin = installation.first_admin().await;
    let panel = &installation.panel;
    let first = admin["_id"].as_str().expect("an id").to_owned();
    let first_path = admin["apiPath"].as_str().expect("a path").to_owned();
    let as_first = token_of(&installation, "ADMIN").await;
    let as_root = token_of(&installation, "ROOT").await;
    let asked = |token: Option<&str>, method: &str, path: String, body: Option<Value>| {
        let token = token.map(str::to_owned);
        let method = Method::from_bytes(method.as_bytes()).expect("a method");
        async move { panel.ask_as(token.as_deref(), method, &path, body.as_ref()).await }
    };
    let refused =
        |answer: &(u16, Value)| (answer.0, answer.1["errors"][0]["message"].as_str().unwrap_or_default().to_owned());
    let state = |rows: &[Value]| -> Vec<Value> {
        rows.iter().map(|row| json!([row["_id"], row["name"], row["active"], row["user"], row["updatedAt"]])).collect()
    };

    // A second account, made by the root user as the panel makes one, and a developer of the first.
    let second = json!({ "name": "Second", "email": "second@example.com", "password": for_the_way("the password of the second"), "apiPath": "second", "userType": "ADMIN", "active": true });
    let (status, made) = asked(Some(&as_root), "POST", "/api/sites/users".to_owned(), Some(second)).await;
    assert_eq!(status, 200, "{}", short(&made));
    let second = made["data"]["_id"].as_str().expect("the id of the second account").to_owned();
    panel.sample_items(&second).await;
    let as_second = sign_in(&installation, "second@example.com", "the password of the second").await;
    let developer = json!({ "name": "Dev", "email": "dev@example.com", "password": for_the_way("the password of the developer"), "apiPath": "dev", "userType": "DEVELOPER", "active": true, "user": first });
    let (status, made) = asked(Some(&as_first), "POST", "/api/sites/users".to_owned(), Some(developer)).await;
    assert_eq!(status, 200, "{}", short(&made));
    let dev = made["data"]["_id"].as_str().expect("the id of the developer").to_owned();
    let as_dev = sign_in(&installation, "dev@example.com", "the password of the developer").await;

    // Every page which names an account in its path, asked by a person for another account : refused before the
    // page does anything, whatever the page is. The pages of the table of the router, then the ones outside it.
    let named = |pattern: &str| [":apiPath", ":adminUserId", ":adminId"].iter().any(|part| pattern.contains(part));
    let mut pages: Vec<(String, String)> = Vec::new();
    for (route, page) in am_core::sites::router::pages() {
        let (method, pattern) = route.split_once(' ').expect("a method and a path");
        if !page.is_public() && named(pattern) {
            pages.push((method.to_owned(), pattern.to_owned()));
        }
    }
    assert!(pages.len() >= 60, "{} pages of the table name an account", pages.len());
    pages.extend(OTHER_PAGES.iter().map(|(method, pattern)| ((*method).to_owned(), (*pattern).to_owned())));
    let before: Vec<(&str, Vec<Value>)> = {
        let mut held = Vec::new();
        for model in ["secrets", "groups", "functions", "schemas", "instances", "am-events", "users"] {
            held.push((model, state(&panel.rows(model, &second).await)));
        }
        held
    };
    for (method, pattern) in &pages {
        // The first account asks for the second, the second for the first.
        let answer = asked(Some(&as_first), method, filled(pattern, "second", &second), Some(json!({}))).await;
        assert_eq!(refused(&answer), (403, OTHER_PAGE.to_owned()), "{method} {pattern} : {}", short(&answer.1));
        assert_eq!(answer.1["success"], json!(false), "{method} {pattern}");
        let answer = asked(Some(&as_second), method, filled(pattern, &first_path, &first), Some(json!({}))).await;
        assert_eq!(refused(&answer), (403, OTHER_PAGE.to_owned()), "{method} {pattern} : {}", short(&answer.1));
        // A developer is an account of its own : it does not ask for its administrator, nor its administrator for it.
        let answer = asked(Some(&as_dev), method, filled(pattern, &first_path, &first), Some(json!({}))).await;
        assert_eq!(
            refused(&answer),
            (403, OTHER_PAGE.to_owned()),
            "a developer, {method} {pattern} : {}",
            short(&answer.1)
        );
        let answer = asked(Some(&as_first), method, filled(pattern, "dev", &dev), Some(json!({}))).await;
        assert_eq!(
            refused(&answer),
            (403, OTHER_PAGE.to_owned()),
            "its developer, {method} {pattern} : {}",
            short(&answer.1)
        );
        // A path which names nobody is nobody's own.
        if pattern.contains(":apiPath") {
            let answer = asked(Some(&as_first), method, filled(pattern, "root", &first), Some(json!({}))).await;
            assert_eq!(
                refused(&answer),
                (403, OTHER_PAGE.to_owned()),
                "no account, {method} {pattern} : {}",
                short(&answer.1)
            );
        }
    }
    // Nothing of the second account changed while it was asked about.
    for (model, was) in &before {
        assert_eq!(&state(&panel.rows(model, &second).await), was, "'{model}' of the second account");
    }

    // The same pages for its own account : none says the page is somebody else's. (A page may refuse an empty body
    // in words of its own.) The ones which change the installation, restart it or run code are not asked.
    let harmless = |pattern: &str| {
        ![
            "restart-all",
            "deploy-api-maker",
            "clear-",
            "delete-",
            "drop-",
            "remove-",
            "compact",
            "create-",
            "run",
            "scan",
            "sync-branch",
            "revert",
            "commit",
            "update-",
            "/collections",
            "/databases",
            "settings",
            "action",
        ]
        .iter()
        .any(|word| pattern.contains(word))
    };
    let mut own = 0;
    for (method, pattern) in pages.iter().filter(|(_, pattern)| harmless(pattern)) {
        let answer = asked(Some(&as_first), method, filled(pattern, &first_path, &first), Some(json!({}))).await;
        assert_ne!(answer.0, 403, "{method} {pattern} : {}", short(&answer.1));
        assert_ne!(refused(&answer).1, OTHER_PAGE, "{method} {pattern}");
        own += 1;
    }
    assert!(own >= 50, "{own} pages asked for the own account");
    let listed = |pattern: &str, path: &str, account: &str| filled(pattern, path, account);
    for (token, path, account) in [
        (&as_first, first_path.as_str(), first.as_str()),
        (&as_second, "second", second.as_str()),
        (&as_dev, "dev", dev.as_str()),
    ] {
        let (status, apis) = asked(
            Some(token),
            "POST",
            listed("/api/sites/functions/:apiPath/custom-api-list-arr", path, account),
            Some(json!({})),
        )
        .await;
        assert!(status == 200 && apis["data"].is_array(), "{path} : {}", short(&apis));
        let (status, tree) = asked(
            Some(token),
            "POST",
            listed("/api/sites/instances/:apiPath/get-all-schemas-tree", path, account),
            Some(json!({})),
        )
        .await;
        assert!(status == 200 && tree["success"] == json!(true), "{path} : {}", short(&tree));
        let (status, dashboard) = asked(
            Some(token),
            "GET",
            listed("/api/sites/admin-dashboards/get-admin-dashboard/:adminId", path, account),
            None,
        )
        .await;
        assert!(status == 200 && dashboard["success"] == json!(true), "{path} : {}", short(&dashboard));
    }

    // The root user and the token of the process ask for any account, as before.
    for token in [as_root.as_str(), TOKEN] {
        for path in [first_path.as_str(), "second", "dev"] {
            let (status, apis) =
                asked(Some(token), "POST", format!("/api/sites/functions/{path}/custom-api-list-arr"), Some(json!({})))
                    .await;
            assert!(status == 200 && apis["data"].is_array(), "{path} : {}", short(&apis));
        }
        let (status, files) =
            asked(Some(token), "POST", format!("/api/sites/types/{second}/db-interfaces"), Some(json!({}))).await;
        assert!(
            status == 200
                && files.as_object().is_some_and(|files| files.keys().any(|name| name.ends_with("db-interfaces.d.ts"))),
            "{}",
            short(&files)
        );
    }

    // The declarations of an account for the code editors : with the token of the panel, for the account itself.
    for name in ["db-interfaces", "utility-class-types", "get-common-types-from-be", "language-types", "settings-types"]
    {
        let (status, nobody) = asked(None, "POST", format!("/api/sites/types/{second}/{name}"), Some(json!({}))).await;
        assert_eq!(status, 401, "{name} without a token : {}", short(&nobody));
        let answer = asked(Some(&as_first), "POST", format!("/api/sites/types/{second}/{name}"), Some(json!({}))).await;
        assert_eq!(refused(&answer), (403, OTHER_PAGE.to_owned()), "{name}");
        let (status, own) =
            asked(Some(&as_first), "POST", format!("/api/sites/types/{first}/{name}"), Some(json!({}))).await;
        assert_eq!(status, 200, "{name} : {}", short(&own));
    }
    // The files a sandbox is made from are the same for everybody, and stay open.
    let (status, dockerfile) =
        asked(None, "POST", "/api/sites/types/get-default-dockerfile".to_owned(), Some(json!({}))).await;
    assert!(status == 200 && dockerfile["data"].is_string(), "{}", short(&dockerfile));

    // An account a body or a query names is the one of the person, too.
    let instance = panel.rows("instances", &second).await.into_iter().next();
    let named_in_body = [
        (
            "POST",
            "/api/sites/instances/test-instance".to_owned(),
            json!({ "name": "theirs", "type": "MONGO_DB", "user": second }),
        ),
        ("POST", "/api/sites/instances/test-instance".to_owned(), json!({ "name": "nobody's", "type": "MONGO_DB" })),
        (
            "POST",
            "/api/sites/instances/settings/get-installed-packages-and-schemas".to_owned(),
            json!({ "adminId": second }),
        ),
        ("POST", "/api/sites/instances/settings/get-installed-packages-and-schemas".to_owned(), json!({})),
        (
            "POST",
            "/api/sites/instances/generate-payload-for-api".to_owned(),
            json!({ "adminId": second, "categoryId": "INSTANCES", "api": {}, "type": "OBJECT", "rowsCount": 1 }),
        ),
        ("GET", format!("/api/sites/instances/get-default-content?apiCategory=CUSTOM_APIS&user={second}"), json!({})),
    ];
    for (method, path, body) in named_in_body {
        let answer = asked(Some(&as_first), method, path.clone(), Some(body)).await;
        assert_eq!(refused(&answer), (403, OTHER_PAGE.to_owned()), "{method} {path} : {}", short(&answer.1));
    }
    let (status, packages) = asked(
        Some(&as_first),
        "POST",
        "/api/sites/instances/settings/get-installed-packages-and-schemas".to_owned(),
        Some(json!({ "adminId": first })),
    )
    .await;
    assert!(status == 200 && packages["data"]["tpNpmPackageAndVersion"].is_object(), "{}", short(&packages));
    for query in [format!("apiCategory=CUSTOM_APIS&user={first}"), "apiCategory=CUSTOM_APIS".to_owned()] {
        let (status, content) =
            asked(Some(&as_first), "GET", format!("/api/sites/instances/get-default-content?{query}"), None).await;
        assert!(status == 200 && content["success"] == json!(true), "{query} : {}", short(&content));
    }
    // (The token of the process names any account in a body, as before.)
    let (status, packages) = asked(
        Some(TOKEN),
        "POST",
        "/api/sites/instances/settings/get-installed-packages-and-schemas".to_owned(),
        Some(json!({ "adminId": second })),
    )
    .await;
    assert!(status == 200 && packages["data"]["tpNpmPackageAndVersion"].is_object(), "{}", short(&packages));

    // A page works for the account of its path : what a request names by an id is looked for there. An event, an
    // instance and a migration script of the second account are not found from the path of the first.
    let event =
        panel.rows("am-events", &second).await.into_iter().next().expect("the sample event of the second account");
    let event_id = event["_id"].as_str().expect("an id");
    let answer = asked(
        Some(&as_first),
        "POST",
        format!("/api/sites/am-events/{first_path}/{event_id}/events-api-list-arr"),
        Some(json!({})),
    )
    .await;
    assert!(
        answer.0 != 200 && refused(&answer).1.contains("Cannot read properties of null (reading 'eventListeners')"),
        "{}",
        short(&answer.1)
    );
    let (status, own) = asked(
        Some(&as_second),
        "POST",
        format!("/api/sites/am-events/second/{event_id}/events-api-list-arr"),
        Some(json!({})),
    )
    .await;
    assert!(status == 200 && own["data"].is_array(), "its own event : {}", short(&own));
    // (Also for the token of the process : the page is the one of the account of its path.)
    let answer = asked(
        Some(TOKEN),
        "POST",
        format!("/api/sites/am-events/{first_path}/{event_id}/events-api-list-arr"),
        Some(json!({})),
    )
    .await;
    assert_ne!(answer.0, 200, "{}", short(&answer.1));
    if let Some(instance) = instance {
        let body = json!({ "instanceIds": [instance["_id"]] });
        let answer =
            asked(Some(&as_first), "POST", format!("/api/sites/instances/{first_path}/get-databases"), Some(body))
                .await;
        assert!(
            answer.0 != 200 && refused(&answer).1.contains("Cannot read properties of null (reading 'type')"),
            "{}",
            short(&answer.1)
        );
    }
    let script = panel
        .rows("databases-migration", &second)
        .await
        .into_iter()
        .next()
        .expect("the sample migration script of the second account");
    let script_id = script["_id"].clone();
    for body in [json!([script_id]), script_id.clone()] {
        let answer =
            asked(Some(&as_first), "POST", "/api/sites/instances/execute-data-migration-script".to_owned(), Some(body))
                .await;
        assert_eq!(refused(&answer), (403, OTHER_ACCOUNT.to_owned()), "{}", short(&answer.1));
    }
    // It did not run : a script which ran is noted as such, and this one is as it was saved.
    let kept = panel
        .data(Method::GET, &format!("/api/sites/databases-migration/{}", script_id.as_str().expect("an id")), None)
        .await;
    assert_eq!(
        kept["updatedAt"],
        script["updatedAt"],
        "the script of the second account is as it was : {}",
        short(&kept)
    );
    // Its own account runs it.
    let (status, ran) = asked(
        Some(&as_second),
        "POST",
        "/api/sites/instances/execute-data-migration-script".to_owned(),
        Some(json!([script_id])),
    )
    .await;
    assert_ne!(refused(&(status, ran.clone())).0, 403, "{}", short(&ran));

    // The page of the updates takes a package as a file of a form. The file is written for a caller the page lets
    // through only : nothing of the form of nobody, of a token which is none, or of a person of another account.
    let uploads = am_core::files::folder_of(&installation.folder.path().join("app"));
    // (An account has a folder of its own there once something of it ran, and that one stays.)
    let left = || files_in(&uploads);
    assert_eq!(left(), 0, "no upload yet : {}", uploads.display());
    let answer =
        panel.upload_as(None, "/api/sites/instances/second/deploy-api-maker", "package.tgz", "no package").await;
    assert_eq!(refused(&answer), (401, "Please provide 'authorization' header.".to_owned()), "{}", short(&answer.1));
    let answer = panel
        .upload_as(Some("no token"), "/api/sites/instances/second/deploy-api-maker", "package.tgz", "no package")
        .await;
    assert_eq!(answer.0, 401, "{}", short(&answer.1));
    for token in [&as_first, &as_dev] {
        let answer = panel
            .upload_as(Some(token), "/api/sites/instances/second/deploy-api-maker", "package.tgz", "no package")
            .await;
        assert_eq!(refused(&answer), (403, OTHER_PAGE.to_owned()), "{}", short(&answer.1));
    }
    assert_eq!(left(), 0, "the form of a caller who is refused leaves no file : {}", uploads.display());
    // The form of a caller who is let through is read : a page which then fails leaves nothing of it either.
    let answer =
        panel.upload_as(Some(TOKEN), "/api/sites/instances/nobody/deploy-api-maker", "package.tgz", "no package").await;
    assert!(
        answer.0 != 200 && refused(&answer).1.contains("Invalid user path 'nobody' provided."),
        "{}",
        short(&answer.1)
    );
    assert_eq!(left(), 0, "a page which fails leaves no file of its form : {}", uploads.display());
    // A package of some mebibytes is written while it arrives, in as many pieces as the connection brings it in :
    // nothing of it is kept in memory, and nothing of it is left either. It is longer than a body which is kept
    // in memory may be : a form has a limit of its own.
    let package = "p".repeat(20 * 1024 * 1024);
    let answer =
        panel.upload_as(Some(TOKEN), "/api/sites/instances/nobody/deploy-api-maker", "package.tgz", &package).await;
    assert!(
        answer.0 != 200 && refused(&answer).1.contains("Invalid user path 'nobody' provided."),
        "{}",
        short(&answer.1)
    );
    assert_eq!(left(), 0, "a page which fails leaves no file of its form : {}", uploads.display());

    installation.end().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_routes_of_the_models_give_a_person_its_own_account_only() {
    const OTHER_ACCOUNT: &str = am_core::sites::reach::OTHER_ACCOUNT;
    let Some(mut installation) = Installation::start("reach", &[]).await else { return };
    let admin = installation.first_admin().await;
    let panel = &installation.panel;
    let first = admin["_id"].as_str().expect("an id").to_owned();
    let as_first = token_of(&installation, "ADMIN").await;
    let as_root = token_of(&installation, "ROOT").await;
    let asked = |token: &str, method: Method, path: String, body: Option<Value>| {
        let token = token.to_owned();
        async move { panel.ask_as(Some(&token), method, &path, body.as_ref()).await }
    };
    let refused =
        |answer: &(u16, Value)| (answer.0, answer.1["errors"][0]["message"].as_str().unwrap_or_default().to_owned());

    // A second account, made by the root user as the panel makes one, with its defaults ; then the items the default
    // data of a database gives.
    let second = json!({ "name": "Second", "email": "second@example.com", "password": for_the_way("the password of the second"), "apiPath": "second", "userType": "ADMIN", "active": true });
    let (status, made) = asked(&as_root, Method::POST, "/api/sites/users".to_owned(), Some(second)).await;
    assert_eq!(status, 200, "{}", short(&made));
    let second = made["data"]["_id"].as_str().expect("the id of the second account").to_owned();
    panel.sample_items(&second).await;
    let as_second = sign_in(&installation, "second@example.com", "the password of the second").await;

    let ids = |rows: &Value| {
        let mut ids: Vec<String> = rows
            .as_array()
            .map(|rows| rows.iter().filter_map(|row| row["_id"].as_str().map(str::to_owned)).collect())
            .unwrap_or_default();
        ids.sort();
        ids
    };
    // What says a document is as it was : a secret is encrypted for the way anew at every read.
    let state = |rows: &[Value]| -> Vec<Value> {
        rows.iter().map(|row| json!([row["_id"], row["name"], row["active"], row["user"], row["updatedAt"]])).collect()
    };
    let everything = json!({ "find": {}, "limit": 100_000 });
    let mut reached = 0;
    for model in model_paths() {
        // What a person is listed is what its account holds : every document of it, and none of another one. The
        // people of an account are the account itself.
        let (status, listed) =
            asked(&as_first, Method::POST, format!("/api/sites/{model}/query"), Some(everything.clone())).await;
        assert_eq!(status, 200, "{model} : {}", short(&listed));
        let mut own = ids(&Value::Array(panel.rows(model, &first).await));
        if model == "users" {
            own.push(first.clone());
            own.sort();
        }
        assert_eq!(ids(&listed["data"]), own, "{model}");
        let (_, of_second) = asked(
            &as_first,
            Method::POST,
            format!("/api/sites/{model}/query"),
            Some(json!({ "find": { "user": second } })),
        )
        .await;
        assert_eq!(of_second["data"], json!([]), "{model}");
        let (_, counted) =
            asked(&as_first, Method::POST, format!("/api/sites/{model}/count"), Some(json!({ "user": second }))).await;
        assert_eq!(counted["data"], json!(0), "{model} : {}", short(&counted));
        let (_, all) = asked(&as_first, Method::GET, format!("/api/sites/{model}"), None).await;
        assert_eq!(ids(&all["data"]), own, "{model} : {}", short(&all));

        // A document of the other account, by its id : not read, not changed, not replaced, not removed.
        let theirs = panel.rows(model, &second).await;
        let Some(row) = theirs.first() else { continue };
        reached += 1;
        let id = row["_id"].as_str().expect("an id");
        for (method, path, body) in [
            (Method::GET, format!("/api/sites/{model}/{id}"), None),
            (Method::PUT, format!("/api/sites/{model}/{id}"), Some(json!({ "name": "taken", "active": false }))),
            (Method::PUT, format!("/api/sites/{model}/{id}/replace"), Some(json!({ "name": "taken", "user": first }))),
            (Method::DELETE, format!("/api/sites/{model}/{id}"), None),
        ] {
            let answer = asked(&as_first, method.clone(), path.clone(), body).await;
            assert_eq!(refused(&answer), (403, OTHER_ACCOUNT.to_owned()), "{method} {path} : {}", short(&answer.1));
        }
        let (_, removed) =
            asked(&as_first, Method::POST, format!("/api/sites/{model}/query/delete"), Some(json!({ "user": second })))
                .await;
        // (The steps after a delete by query of a model or two read the answer as a document and fail, whoever asks,
        // as they do in api_maker_be : what counts is that nothing was removed.)
        assert!(
            removed["data"]["deletedCount"] == json!(0) || removed["success"] == json!(false),
            "{model} : {}",
            short(&removed)
        );
        assert_eq!(
            state(&panel.rows(model, &second).await),
            state(&theirs),
            "{model} : the documents of the other account are as they were"
        );
    }
    assert!(reached >= 12, "the second account has documents in {reached} models only");
    // The same from the other side, and the other account itself.
    let secret =
        panel.rows("secrets", &first).await.into_iter().next().expect("the default secret of the first account");
    let answer =
        asked(&as_second, Method::GET, format!("/api/sites/secrets/{}", secret["_id"].as_str().expect("an id")), None)
            .await;
    assert_eq!(refused(&answer), (403, OTHER_ACCOUNT.to_owned()));
    for (method, body) in [(Method::GET, None), (Method::PUT, Some(json!({ "name": "taken" }))), (Method::DELETE, None)]
    {
        let answer = asked(&as_second, method, format!("/api/sites/users/{first}"), body).await;
        assert_eq!(refused(&answer), (403, OTHER_ACCOUNT.to_owned()));
    }
    // A pipeline starts with the documents of the account; the values of a field are the ones of its documents.
    let (_, grouped) = asked(
        &as_first,
        Method::POST,
        "/api/sites/secrets/aggregate".to_owned(),
        Some(json!([{ "$group": { "_id": "$user" } }])),
    )
    .await;
    assert_eq!(grouped["data"], json!([{ "_id": first }]), "{}", short(&grouped));
    let (_, owners) = asked(&as_first, Method::GET, "/api/sites/groups/distinct/user/asc".to_owned(), None).await;
    assert_eq!(owners["data"], json!([first]), "{}", short(&owners));
    // Nothing is saved for another account.
    let planted = json!({ "user": second, "name": "Planted", "apisRegex": { "allInstances": true } });
    let answer = asked(&as_first, Method::POST, "/api/sites/groups".to_owned(), Some(planted)).await;
    assert_eq!(refused(&answer), (403, am_core::sites::reach::FOR_OTHER_ACCOUNT.to_owned()));
    let group = panel.rows("groups", &first).await.into_iter().next().expect("the default group");
    let group_path = format!("/api/sites/groups/{}", group["_id"].as_str().expect("an id"));
    let answer = asked(&as_first, Method::PUT, group_path.clone(), Some(json!({ "user": second }))).await;
    assert_eq!(refused(&answer), (403, am_core::sites::reach::FOR_OTHER_ACCOUNT.to_owned()));

    // Its own account is its own, as the panel uses it : its settings read, a group changed.
    let (status, own) = asked(&as_first, Method::GET, format!("/api/sites/users/{first}?select=settings"), None).await;
    assert!(status == 200 && own["data"]["_id"] == json!(first), "{}", short(&own));
    let (status, changed) =
        asked(&as_first, Method::PUT, group_path, Some(json!({ "name": group["name"], "user": first }))).await;
    assert!(status == 200 && changed["data"]["_id"] == group["_id"], "{}", short(&changed));

    // A developer the account adds is one of its people, and an account of its own : its administrator lists it and
    // removes it, and does not read what it holds; it does not read its administrator.
    let developer = json!({ "name": "Dev", "email": "dev@example.com", "password": for_the_way("the password of the developer"), "apiPath": "dev", "userType": "DEVELOPER", "active": true, "user": first });
    let (status, made) = asked(&as_first, Method::POST, "/api/sites/users".to_owned(), Some(developer.clone())).await;
    assert_eq!(status, 200, "{}", short(&made));
    let dev = made["data"]["_id"].as_str().expect("the id of the developer").to_owned();
    let mut for_second = developer;
    (for_second["user"], for_second["email"], for_second["apiPath"]) =
        (json!(second), json!("dev2@example.com"), json!("dev2"));
    let answer = asked(&as_first, Method::POST, "/api/sites/users".to_owned(), Some(for_second)).await;
    assert_eq!(
        refused(&answer),
        (403, am_core::sites::reach::FOR_OTHER_ACCOUNT.to_owned()),
        "a developer is not added to another account"
    );
    let (_, people) =
        asked(&as_first, Method::POST, "/api/sites/users/query".to_owned(), Some(everything.clone())).await;
    let mut both = vec![first.clone(), dev.clone()];
    both.sort();
    assert_eq!(ids(&people["data"]), both);
    let as_dev = sign_in(&installation, "dev@example.com", "the password of the developer").await;
    let (_, people) = asked(&as_dev, Method::POST, "/api/sites/users/query".to_owned(), Some(everything.clone())).await;
    assert_eq!(ids(&people["data"]), std::slice::from_ref(&dev));
    let (_, groups) =
        asked(&as_dev, Method::POST, "/api/sites/groups/query".to_owned(), Some(everything.clone())).await;
    let of_dev = panel.rows("groups", &dev).await;
    assert!(!of_dev.is_empty() && ids(&groups["data"]) == ids(&Value::Array(of_dev.clone())), "{}", short(&groups));
    let answer = asked(&as_dev, Method::GET, format!("/api/sites/users/{first}"), None).await;
    assert_eq!(refused(&answer), (403, OTHER_ACCOUNT.to_owned()));
    let answer =
        asked(&as_first, Method::GET, format!("/api/sites/groups/{}", of_dev[0]["_id"].as_str().expect("an id")), None)
            .await;
    assert_eq!(refused(&answer), (403, OTHER_ACCOUNT.to_owned()));
    let (status, own) = asked(
        &as_dev,
        Method::PUT,
        format!("/api/sites/users/{dev}"),
        Some(json!({ "name": "Developer", "user": first })),
    )
    .await;
    assert!(status == 200 && own["data"]["name"] == json!("Developer"), "a developer saves itself : {}", short(&own));
    let (status, removed) = asked(&as_first, Method::DELETE, format!("/api/sites/users/{dev}"), None).await;
    assert_eq!(status, 200, "{}", short(&removed));
    assert_eq!(panel.rows("groups", &dev).await.len(), 0, "what the developer held went with it");

    // The root user reaches every account.
    let (status, groups) = asked(&as_root, Method::POST, "/api/sites/groups/query".to_owned(), Some(everything)).await;
    let owners: std::collections::BTreeSet<&str> = groups["data"]
        .as_array()
        .map(|groups| groups.iter().filter_map(|group| group["user"].as_str()).collect())
        .unwrap_or_default();
    assert!(status == 200 && owners.contains(first.as_str()) && owners.contains(second.as_str()), "{}", short(&groups));
    let (status, read) = asked(&as_root, Method::GET, format!("/api/sites/users/{second}"), None).await;
    assert!(status == 200 && read["data"]["apiPath"] == json!("second"), "{}", short(&read));
    installation.end().await;
}
