//! Every account has a default secret (`isDefault`) : the very first start of an installation makes the one of its
//! first administrator, a save which fails leaves the default where it was, a save which takes it away makes
//! another the default, and a later start makes again what is missing : the default of an account whose secrets lost
//! it, and the secret of an account which has none.
//!
//! The test needs what a server needs (`tests/common`) : it does nothing without it.

#![allow(clippy::expect_used, reason = "a test says what it expects")]

use std::time::{Duration, Instant};

use bson::{Document, doc, oid::ObjectId};
use http::Method;
use serde_json::{Value, json};

mod common;

use common::{Installation, short};

const NAME: &str = "default_secret";

/// The secrets of an account as the database keeps them, in the order they were made.
async fn stored(installation: &Installation, user: ObjectId) -> Vec<Document> {
    let secrets = installation.store.database().collection::<Document>("am_secrets");
    let mut cursor = secrets.find(doc! { "user": user }).sort(doc! { "_id": 1 }).await.expect("the secrets");
    let mut all = Vec::new();
    while cursor.advance().await.expect("a secret") {
        all.push(cursor.deserialize_current().expect("a document"));
    }
    all
}

/// The names of the secrets of an account which are its default.
async fn defaults(installation: &Installation, user: ObjectId) -> Vec<String> {
    stored(installation, user)
        .await
        .iter()
        .filter(|secret| secret.get_bool("isDefault").unwrap_or(false))
        .map(|secret| secret.get_str("name").unwrap_or_default().to_owned())
        .collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn every_account_keeps_a_default_secret() {
    let Some(mut installation) = Installation::start(NAME, &[]).await else { return };
    let admin = installation.first_admin().await;
    let user = admin["_id"].as_str().expect("an id").to_owned();
    let id = ObjectId::parse_str(&user).expect("an id of an object");

    // The very first start : the first administrator has one secret, its default.
    assert_eq!(defaults(&installation, id).await, ["Default"]);
    assert_eq!(stored(&installation, id).await.len(), 1);

    // A new default whose save fails (a second secret named `Default`) : the default stays where it was.
    // The server makes the indexes of its collections once it started : the unique one of the names among them.
    assert!(am_core::model_indexes::made(Duration::from_secs(60)).await, "the indexes : not within a minute");
    let panel = &installation.panel;
    let secret = panel.rows("secrets", &user).await.into_iter().next().expect("the default secret");
    let code = secret["keysCode"].clone();
    let same_name = json!({ "user": user, "name": "Default", "keysCode": code, "isDefault": true });
    let (_, answer) = panel.ask(Method::POST, "/api/sites/secrets", Some(&same_name)).await;
    assert_eq!(answer["success"], json!(false), "a second secret of the same name : {}", short(&answer));
    assert_eq!(defaults(&installation, id).await, ["Default"], "the default after a save which failed");

    // A save which takes the default away from the only one there is : it stays the default.
    let default_id = secret["_id"].as_str().expect("an id").to_owned();
    panel.data(Method::PUT, &format!("/api/sites/secrets/{default_id}"), Some(&json!({ "isDefault": false }))).await;
    assert_eq!(defaults(&installation, id).await, ["Default"], "the default after a save which took it away");

    // A new default which is saved takes the place of the old one.
    let second = json!({ "user": user, "name": "Second", "keysCode": code, "isDefault": true });
    panel.data(Method::POST, "/api/sites/secrets", Some(&second)).await;
    assert_eq!(defaults(&installation, id).await, ["Second"]);

    // An old secret made the default by its id alone, the body naming no account : the account is the one of the
    // stored secret, and its default moves (the API test sheets save `{ isDefault: true }` this way).
    panel.data(Method::PUT, &format!("/api/sites/secrets/{default_id}"), Some(&json!({ "isDefault": true }))).await;
    assert_eq!(defaults(&installation, id).await, ["Default"], "the default after a save of isDefault alone");

    // Behind the back of the server : the secrets lose their default, and an administrator comes without secrets.
    let database = installation.store.database();
    database
        .collection::<Document>("am_secrets")
        .update_many(doc! { "user": id }, doc! { "$set": { "isDefault": false } })
        .await
        .expect("the defaults are taken away");
    let other = ObjectId::new();
    let person = doc! {
        "_id": other, "userType": "ADMIN", "name": "Other", "email": "other@example.com", "apiPath": "other",
        "active": true,
    };
    database.collection::<Document>("am_users").insert_one(person).await.expect("an administrator");
    assert!(defaults(&installation, id).await.is_empty());

    // A later start : the active secret named `Default` is the default again, the other administrator gets one.
    installation.restart(NAME, &[]).await;
    let started = Instant::now();
    loop {
        let (mine, theirs) = (defaults(&installation, id).await, defaults(&installation, other).await);
        if !mine.is_empty() && !theirs.is_empty() {
            assert_eq!(mine, ["Default"]);
            assert_eq!(theirs, ["Default"]);
            break;
        }
        assert!(started.elapsed() < Duration::from_secs(120), "the defaults after a start : {mine:?} {theirs:?}");
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    assert_eq!(stored(&installation, other).await.len(), 1, "one secret for the administrator which had none");
    let made = installation.panel.rows("secrets", &other.to_hex()).await;
    assert!(
        made.first().is_some_and(|secret| secret["keysCode"].as_str().is_some_and(|code| !code.is_empty())),
        "{}",
        short(&Value::Array(made))
    );
    installation.end().await;
}
