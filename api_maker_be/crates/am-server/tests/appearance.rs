//! The appearance of the admin panel over real sockets : what a person keeps of it, that a person reads and writes its
//! own only, that a save of the person never takes it back, and that it never reaches git.
//!
//! The tests need what a server needs (`tests/common`) : they do nothing without it.

#![expect(clippy::expect_used, reason = "a test says what it expects")]

use std::time::Duration;

use bson::{Document, doc};
use http::Method;
use serde_json::{Value, json};

mod common;

use common::{Installation, Panel, TOKEN, for_the_way, seeded_repository, serve_git, short};

/// A route of the appearance, with the token of the process.
async fn appearance(panel: &Panel, api_path: &str, name: &str, body: &Value) -> Value {
    panel.data(Method::POST, &format!("/api/sites/appearance/{api_path}/{name}"), Some(body)).await
}

/// The status and the answer of a route of the appearance, with a token of a person.
async fn appearance_as(panel: &Panel, token: &str, api_path: &str, name: &str, body: &Value) -> (u16, Value) {
    panel.ask_as(Some(token), Method::POST, &format!("/api/sites/appearance/{api_path}/{name}"), Some(body)).await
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

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_a_person_keeps_of_its_appearance() {
    let Some(mut installation) = Installation::start("appearance_state", &[]).await else { return };
    installation.first_admin().await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    let panel = &installation.panel;

    let ada = person(panel, "ADMIN", "ada", json!({ "insertDefaultData": false })).await;
    let ada_id = ada["_id"].as_str().expect("an id").to_owned();
    person(panel, "DEVELOPER", "dev", json!({ "user": ada_id, "insertDefaultData": false })).await;

    // A new person has chosen nothing : the panel shows its defaults.
    assert_eq!(appearance(panel, "ada", "state", &json!({})).await["appearance"], json!({}));

    // A save writes the keys it names, one by one ; a colour is kept in small letters.
    appearance(panel, "ada", "save", &json!({ "mode": "light", "palette": "sunset" })).await;
    let saved = appearance(
        panel,
        "ada",
        "save",
        &json!({
            "flat": true, "font": "inter", "textSize": 15, "custom": { "primary": "#7C3AED", "accent": "#db2777" },
            "logoDark": "gold", "logoLight": "ink", "radius": "square",
        }),
    )
    .await;
    let wanted = json!({
        "mode": "light", "palette": "sunset", "flat": true, "font": "inter", "textSize": 15,
        "custom": { "primary": "#7c3aed", "accent": "#db2777" }, "logoDark": "gold", "logoLight": "ink", "radius": "square",
    });
    assert_eq!(saved["appearance"], wanted, "{}", short(&saved));
    appearance(panel, "ada", "save", &json!({ "palette": "ocean" })).await;
    let state = appearance(panel, "ada", "state", &json!({})).await;
    assert_eq!(state["appearance"]["palette"], json!("ocean"));
    assert_eq!(state["appearance"]["textSize"], json!(15), "the keys a save does not name stay");

    // What a save refuses : nothing of it is written.
    let path = "/api/sites/appearance/ada/save";
    for body in [
        json!({ "password": "x" }),
        json!({ "mode": "dim" }),
        json!({ "palette": "a.b" }),
        json!({ "flat": "yes" }),
        json!({ "textSize": 40 }),
        json!({ "radius": 2 }),
        json!({ "custom": { "primary": "#123456" } }),
        json!({ "palette": "grape", "textSize": 3 }),
    ] {
        let (status, answer) = panel.ask(Method::POST, path, Some(&body)).await;
        assert_eq!(answer["success"], json!(false), "{body} : {status} {}", short(&answer));
    }
    assert_eq!(appearance(panel, "ada", "state", &json!({})).await["appearance"]["palette"], json!("ocean"));

    // A person reads and writes its own appearance only.
    let ada_token = sign_in(panel, "ada@example.com", "Password_123456").await;
    let dev_token = sign_in(panel, "dev@example.com", "Password_123456").await;
    let (status, answer) = appearance_as(panel, &ada_token, "ada", "state", &json!({})).await;
    assert_eq!((status, answer["data"]["appearance"]["palette"].clone()), (200, json!("ocean")));
    let (status, answer) = appearance_as(panel, &dev_token, "ada", "save", &json!({ "mode": "dark" })).await;
    assert_eq!(status, 403, "{}", short(&answer));
    let (status, answer) = panel.ask_as(None, Method::POST, path, Some(&json!({ "mode": "dark" }))).await;
    assert_eq!(status, 401, "{}", short(&answer));

    // A developer has an appearance of its own, on the path of its account : its token says who it is.
    let (status, answer) = appearance_as(panel, &dev_token, "dev", "save", &json!({ "palette": "forest" })).await;
    assert_eq!(
        (status, answer["data"]["appearance"].clone()),
        (200, json!({ "palette": "forest" })),
        "{}",
        short(&answer)
    );
    assert_eq!(appearance(panel, "ada", "state", &json!({})).await["appearance"]["palette"], json!("ocean"));

    // The root user has one of its own, by its token, whatever the path says.
    let root = installation.root().await;
    let root_email = root["email"].as_str().expect("an email").to_owned();
    let defaults = include_str!("../../am-core/assets/standalone/default-users.json");
    let defaults: Value = serde_json::from_str(defaults).expect("the default users");
    let root_password = defaults
        .as_array()
        .and_then(|users| users.iter().find(|user| user["userType"] == json!("ROOT")))
        .and_then(|user| user["password"].as_str())
        .expect("the password of the root user");
    let root_token = sign_in(panel, &root_email, root_password).await;
    let (status, answer) = appearance_as(panel, &root_token, "root", "save", &json!({ "mode": "system" })).await;
    assert_eq!(status, 200, "{}", short(&answer));
    let (_, answer) = appearance_as(panel, &root_token, "root", "state", &json!({})).await;
    assert_eq!(answer["data"]["appearance"], json!({ "mode": "system" }));
    assert!(stored_person(&installation, &root_email).await.get_document("appearance").is_ok());

    // A save of the person through its own routes takes nothing back, and can not write the appearance.
    let before = appearance(panel, "ada", "state", &json!({})).await;
    let mut whole = panel.data(Method::GET, &format!("/api/sites/users/{ada_id}"), None).await;
    whole["appearance"] = json!({ "palette": "hacked" });
    whole["name"] = json!("Ada again");
    if let Some(whole) = whole.as_object_mut() {
        whole.remove("password");
    }
    panel.data(Method::PUT, &format!("/api/sites/users/{ada_id}"), Some(&whole)).await;
    let (status, answer) = panel
        .ask(
            Method::PUT,
            &format!("/api/sites/users/{ada_id}"),
            Some(&json!({ "appearance.palette": "hacked", "name": "Ada" })),
        )
        .await;
    assert_eq!(status, 200, "{}", short(&answer));
    assert_eq!(appearance(panel, "ada", "state", &json!({})).await["appearance"], before["appearance"]);
    let kept = stored_person(&installation, "ada@example.com").await;
    assert_eq!(kept.get_str("name").ok(), Some("Ada"), "the rest of the save is saved");

    // Reset : the panel as it comes.
    assert_eq!(appearance(panel, "ada", "reset", &json!({})).await["appearance"], json!({}));
    assert_eq!(appearance(panel, "ada", "state", &json!({})).await["appearance"], json!({}));

    installation.end().await;
}

/// The appearance of a person is no change of its account : git has nothing to commit after a save, and a commit never
/// holds it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_appearance_never_reaches_git() {
    let Some(mut installation) = Installation::start("appearance_git", &[]).await else { return };
    let served = seeded_repository(installation.folder.path());
    let git_port = serve_git(served).await;
    let admin = installation.first_admin().await;
    let panel = &installation.panel;
    let (user, api_path) = (admin["_id"].as_str().expect("an id"), admin["apiPath"].as_str().expect("a path"));
    let url = format!("http://tester:secret@127.0.0.1:{git_port}/account.git");
    let git_of_user = json!({ "gitUrlWithCredentials": for_the_way(&url), "gitBranch": "main", "gitCommitUserEmail": "committer@example.com" });
    panel.data(Method::PUT, &format!("/api/sites/users/{user}"), Some(&git_of_user)).await;

    let (status, answer) = panel
        .git(api_path, "commit-changes-to-branch", &json!({ "commitMessage": "everything", "commitItems": [] }))
        .await;
    assert_eq!(status, 200, "{}", short(&answer));
    let (_, clean) = panel.git(api_path, "get-git-status", &json!({})).await;
    assert_eq!(clean["data"].as_array().map(Vec::len), Some(0), "nothing left : {}", short(&clean));

    appearance(panel, api_path, "save", &json!({ "palette": "grape", "flat": true, "textSize": 13 })).await;
    let (_, after) = panel.git(api_path, "get-git-status", &json!({})).await;
    assert_eq!(after["data"].as_array().map(Vec::len), Some(0), "a colour is no change : {}", short(&after));

    installation.end().await;
}
