//! `g.sys.system.getSecret` read at once ([`super::Sys::at_once`]) answers what the whole way of the system API
//! answers ([`super::Sys::system`]), the same value or the same errors, with the id of a request in the logs of the code
//! : every case is asked both ways and compared. The cases which the way at once has to leave to the whole way (the
//! whole answer, what the validation refuses, a secret which is not there, settings of the API, hooks which run, a
//! token of the admin panel, an origin the account refuses, a refresh token) are counted : they went the whole way.
//!
//! Needs `AM_TEST_MONGODB` and `AM_TEST_REDIS` (the settings of the root user, which sign the tokens of API users).

use std::sync::Arc;

use am_sandbox::{Called, Calls as _, There, Wrong};
use bson::oid::ObjectId;
use bson::{Bson, Document, bson, doc};
use futures_util::future::BoxFuture;

use super::{AT_ONCE, REQUEST_ID_PREFIX, Sys};
use crate::app::{App, collection};

#[derive(Debug)]
struct Runner;

impl There for Runner {
    fn runtime(&self) -> &str {
        "node"
    }

    fn ask<'a>(&'a self, what: &'a str, _of: Bson) -> BoxFuture<'a, Result<Bson, Wrong>> {
        Box::pin(async move { Err(Wrong::said(&format!("the runner of the test does not do '{what}'"))) })
    }
}

/// The keys of the default secret of the account.
fn default_keys() -> Document {
    doc! {
        "db": { "url": "mysql://u:p@db.shop:3306/shop", "user": "shop", "port": 3306 },
        "list": [{ "name": "first" }, { "name": "second" }],
        "x.y": "a key with a dot",
        "shop": { "v1": { "token": "of the version", "db": { "url": "of the bundle" } }, "token": "of the bundle" },
        "empty": "",
        "nothing": Bson::Null,
    }
}

fn encrypted(keys: &Document) -> String {
    let text = am_value::json::to_string(&Bson::Document(keys.clone()));
    am_crypto::fixed_iv::encrypt(&text, crate::testing::DB_KEY).expect("a key of the right length")
}

struct Installation {
    app: Arc<App>,
    _root: tempfile::TempDir,
    user_id: ObjectId,
    default_id: ObjectId,
    /// The path of the account : the calls read at once are counted by it.
    path: &'static str,
}

const PATH: &str = "secretfast";

async fn installation() -> Option<Installation> {
    installation_named("sys_secret", PATH).await
}

/// An installation of its own database and an account of its own path : tests which run at once never drop the
/// database of another, nor change what another counts.
async fn installation_named(name: &str, path: &'static str) -> Option<Installation> {
    installation_named_with(name, path, &[]).await
}

/// [`installation_named`] with more settings and variables of the environment.
async fn installation_named_with(name: &str, path: &'static str, settings: &[(&str, &str)]) -> Option<Installation> {
    let (app, root) = crate::testing::installation_with(name, settings).await?;
    let (user_id, default_id) = (ObjectId::new(), ObjectId::new());
    let database = app.meta.database();
    let user = doc! {
        "_id": user_id, "name": path, "apiPath": path, "email": format!("{path}@shop.test"), "userType": "ADMIN", "active": true,
        "settings": { "allowedOrigins": ["https://shop.test"] },
    };
    database.collection::<Document>(collection::USERS).insert_one(user).await.expect("the account");
    let secrets = [
        doc! { "_id": default_id, "user": user_id, "name": "Default", "isDefault": true, "active": true, "keys": encrypted(&default_keys()) },
        doc! { "_id": ObjectId::new(), "user": user_id, "name": "other", "isDefault": false, "active": true, "keys": encrypted(&doc! { "db": { "url": "of the other secret" } }) },
        doc! { "_id": ObjectId::new(), "user": user_id, "name": "gone", "isDefault": false, "active": false, "keys": encrypted(&doc! { "db": { "url": "inactive" } }) },
        doc! { "_id": ObjectId::new(), "user": user_id, "name": "broken", "isDefault": false, "active": true, "keys": "not what an encryption makes" },
    ];
    database.collection::<Document>(collection::SECRETS).insert_many(secrets).await.expect("the secrets");
    app.meta.cache().invalidate_all();
    Some(Installation { app, _root: root, user_id, default_id, path })
}

impl Installation {
    /// The path of the account whose code runs : the one the request names, else the one of the installation.
    fn path_of<'a>(&'a self, req: &'a Document) -> &'a str {
        req.get_document("params").ok().and_then(|params| params.get_str("apiPath").ok()).unwrap_or(self.path)
    }

    fn sys(&self, category: &str, req: &Document) -> Sys {
        Sys::new(Arc::clone(&self.app), category, self.path_of(req), req)
    }
}

/// What a call answers, and whether the logs of the code got the id of its request.
fn answered(called: Called) -> (Result<Bson, Vec<Bson>>, bool) {
    let marked = called.logs.len() == 1 && called.logs[0].starts_with(REQUEST_ID_PREFIX);
    (called.outcome, marked)
}

/// A call both ways : at once where it can be, and the whole way (a request whose parameters carry headers, which
/// change nothing of the call, goes the whole way). Gives what was answered, and whether the call was read at once.
async fn both_ways(installation: &Installation, category: &str, req: &Document, args: Vec<Bson>) -> (Bson, bool) {
    let mut whole_req = req.clone();
    let mut params = whole_req.get_document("params").cloned().unwrap_or_default();
    params.insert("headers", Document::new());
    whole_req.insert("params", params);

    let path = installation.path_of(req).to_owned();
    let read = || AT_ONCE.lock().get(&(path.clone(), "GET_SECRET")).copied().unwrap_or_default();
    let before = read();
    let sys = installation.sys(category, req);
    let at_once = answered(sys.call("system.getSecret", args.clone(), Arc::new(Runner)).await);
    let read_at_once = read() > before;
    let sys = installation.sys(category, &whole_req);
    let whole = answered(sys.call("system.getSecret", args.clone(), Arc::new(Runner)).await);
    assert_eq!(at_once, whole, "{category} {req} {args:?} : at once and the whole way");
    let value = match at_once.0 {
        Ok(value) => value,
        Err(errors) => Bson::Document(doc! { "errors": errors }),
    };
    (value, read_at_once)
}

fn request(params: Document, headers: Document) -> Document {
    doc! { "params": params, "headers": headers, "requestId": "a-request" }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_secret_read_at_once_is_what_the_system_api_answers() {
    let Some(installation) = installation().await else { return };
    let plain = request(Document::new(), Document::new());
    let custom = "CUSTOM_APIS";

    // What the way at once answers : every form of what a call asks for.
    for (args, expected) in [
        (vec![bson!("db.url")], bson!("mysql://u:p@db.shop:3306/shop")),
        (vec![bson!("db")], bson!({ "url": "mysql://u:p@db.shop:3306/shop", "user": "shop", "port": 3306 })),
        (vec![bson!("db.port")], bson!(3306)),
        (vec![bson!("list[1].name")], bson!("second")),
        (vec![bson!("list.0.name")], bson!("first")),
        (vec![bson!("x.y")], bson!("a key with a dot")),
        (vec![bson!("empty")], bson!("")),
        (vec![bson!("nothing")], Bson::Null),
        (vec![bson!("not.there")], Bson::Null),
        (vec![bson!("")], Bson::Null),
        (
            vec![bson!(["db.url", "not.there", ["db", "user"]])],
            bson!(["mysql://u:p@db.shop:3306/shop", Bson::Undefined, "shop"]),
        ),
        (vec![bson!([])], bson!([])),
        (vec![bson!([["list", "0", "name"]])], bson!(["first"])),
        (vec![bson!("db.url"), bson!("other")], bson!("of the other secret")),
        (vec![bson!("db.url"), bson!("")], bson!("mysql://u:p@db.shop:3306/shop")),
        (vec![bson!("db.url"), bson!(false)], bson!("mysql://u:p@db.shop:3306/shop")),
        (vec![bson!("db.url"), bson!("other"), bson!(false)], bson!("of the other secret")),
        (vec![bson!("db.url"), Bson::Undefined, Bson::Undefined], bson!("mysql://u:p@db.shop:3306/shop")),
    ] {
        let (value, at_once) = both_ways(&installation, custom, &plain, args.clone()).await;
        assert_eq!(value, expected, "{args:?}");
        assert!(at_once, "{args:?} : read at once");
    }

    // An installed bundle of APIs reads the keys of its version first, then the ones of its bundle.
    let installed = request(doc! { "apiBundleName": "shop", "apiVersionName": "v1" }, Document::new());
    for (path, expected) in [("token", "of the version"), ("db.url", "of the bundle")] {
        let (value, at_once) = both_ways(&installation, custom, &installed, vec![bson!(path)]).await;
        assert_eq!(value, bson!(expected), "{path}");
        assert!(at_once, "{path}");
    }
    // The code of an API of a table and of a scheduler reads at once too : their calls are no steps of a cycle.
    for category in ["INSTANCES", "SCHEDULERS"] {
        let (value, at_once) = both_ways(&installation, category, &plain, vec![bson!("db.user")]).await;
        assert_eq!((value, at_once), (bson!("shop"), true), "{category}");
    }
    // An origin the account allows.
    let allowed = request(Document::new(), doc! { "origin": "https://shop.test" });
    assert_eq!(both_ways(&installation, custom, &allowed, vec![bson!("db.user")]).await, (bson!("shop"), true));

    // What goes the whole way : the same answer, the same errors.
    let whole_way: Vec<(Document, &str, Vec<Bson>)> = vec![
        // The whole answer.
        (plain.clone(), custom, vec![bson!("db.url"), bson!(true)]),
        (plain.clone(), custom, vec![bson!("db.url"), bson!("other"), bson!(true)]),
        // What the validation of the API refuses, or what it takes otherwise.
        (plain.clone(), custom, vec![bson!(5)]),
        (plain.clone(), custom, vec![bson!({ "a": 1 })]),
        (plain.clone(), custom, vec![bson!([5])]),
        (plain.clone(), custom, vec![bson!([[1]])]),
        (plain.clone(), custom, vec![]),
        (plain.clone(), custom, vec![Bson::Null]),
        // A secret which is not there, which is not in use, which can not be read.
        (plain.clone(), custom, vec![bson!("db.url"), bson!("missing")]),
        (plain.clone(), custom, vec![bson!("db.url"), bson!("gone")]),
        (plain.clone(), custom, vec![bson!("db.url"), bson!("broken")]),
        // The hooks of the API run for the call.
        (request(doc! { "skipHookRunning": false }, Document::new()), custom, vec![bson!("db.url")]),
        // A step of a cycle.
        (plain.clone(), "AM_EVENTS", vec![bson!("db.url")]),
        // A request of the admin panel, a run of the panel.
        (request(Document::new(), doc! { "authorization": "not a token" }), custom, vec![bson!("db.url")]),
        (request(Document::new(), doc! { "x-am-code-exec-id": "run-1" }), custom, vec![bson!("db.url")]),
        // An origin the account refuses.
        (request(Document::new(), doc! { "origin": "https://other.test" }), custom, vec![bson!("db.url")]),
        // An account which is not there.
        (request(doc! { "apiPath": "nobody" }, Document::new()), custom, vec![bson!("db.url")]),
    ];
    for (req, category, args) in whole_way {
        let (_, at_once) = both_ways(&installation, category, &req, args.clone()).await;
        assert!(!at_once, "{category} {req} {args:?} : went the whole way");
    }

    // Tokens of API users : one of an API user of the account reads at once ; a refresh token, a token the admin panel
    // made for testing, a token of an API user which is not there go the whole way.
    let secret = crate::instance::access::jwt_secret(&installation.app).await.ok().flatten();
    assert!(secret.is_some(), "the settings of the root user sign the tokens of API users");
    if let Some(secret) = secret {
        let guid = "api-user-of-the-test";
        let api_user = doc! {
            "_id": ObjectId::new(), "user": installation.user_id, "guid": guid, "username": "reader", "active": true,
            "apiUserPasswordChangedAt": bson::DateTime::from_millis(1_791_080_503_959),
        };
        let users = installation.app.meta.database().collection::<Document>(collection::API_USERS);
        users.insert_one(&api_user).await.expect("the API user");
        installation.app.meta.cache().invalidate(collection::API_USERS);
        let sign = |claims: serde_json::Value| {
            let serde_json::Value::Object(claims) = claims else { panic!("claims") };
            let now = bson::DateTime::now().timestamp_millis() / 1000;
            let options = crate::sites::users::sign_options(&installation.app, 3600.0);
            am_crypto::jwt::sign(&claims, secret.as_bytes(), &options, now).expect("signed")
        };
        let of_user = serde_json::json!({
            "guid": guid, "username": "reader", "user": installation.user_id.to_hex(),
            "apiUserPasswordChangedAt": "2026-10-04T02:21:43.959Z",
        });
        let with_token = |token: String| request(Document::new(), doc! { "x-am-authorization": token });
        let (value, at_once) =
            both_ways(&installation, custom, &with_token(sign(of_user.clone())), vec![bson!("db.user")]).await;
        assert_eq!((value, at_once), (bson!("shop"), true), "the token of an API user of the account");
        let mut refresh = of_user.clone();
        refresh["__isRefreshToken"] = serde_json::json!(true);
        let mut private = of_user.clone();
        private["isPrvTknReq"] = serde_json::json!(true);
        let mut nobody = of_user.clone();
        nobody["guid"] = serde_json::json!("nobody");
        nobody["username"] = serde_json::json!("nobody");
        for claims in [refresh, private, nobody] {
            let (_, at_once) =
                both_ways(&installation, custom, &with_token(sign(claims.clone())), vec![bson!("db.user")]).await;
            assert!(!at_once, "{claims} : went the whole way");
        }
        // A text which is no token of this installation : nobody is checked, the call reads at once.
        let (value, at_once) =
            both_ways(&installation, custom, &with_token("not.a.token".to_owned()), vec![bson!("db.user")]).await;
        assert_eq!((value, at_once), (bson!("shop"), true));
    }

    // Settings of the API, in use or not : the whole way.
    let settings = doc! { "user": installation.user_id, "apiId": "GET_SECRET", "active": false, "enableCaching": true };
    let collection = installation.app.meta.database().collection::<Document>(collection::SYSTEM_API_SETTINGS);
    collection.insert_one(settings).await.expect("the settings");
    installation.app.meta.cache().invalidate(collection::SYSTEM_API_SETTINGS);
    let (value, at_once) = both_ways(&installation, custom, &plain, vec![bson!("db.user")]).await;
    assert_eq!((value, at_once), (bson!("shop"), false), "settings of the API");
    collection.delete_many(doc! { "user": installation.user_id }).await.expect("the settings go");
    installation.app.meta.cache().invalidate(collection::SYSTEM_API_SETTINGS);

    // A secret saved anew is what is read at once from then on.
    let mut changed = default_keys();
    changed.insert("db", doc! { "url": "postgres://u:p@new.shop:5432/shop", "user": "shop" });
    installation
        .app
        .meta
        .database()
        .collection::<Document>(collection::SECRETS)
        .update_one(doc! { "_id": installation.default_id }, doc! { "$set": { "keys": encrypted(&changed) } })
        .await
        .expect("saved");
    crate::sites::hooks::common::flush_all_caches(&installation.app).await;
    let (value, at_once) = both_ways(&installation, custom, &plain, vec![bson!("db.url")]).await;
    assert_eq!((value, at_once), (bson!("postgres://u:p@new.shop:5432/shop"), true), "the secret saved anew");
    crate::testing::drop_database(&installation.app).await;
}

/// A name the default secret has no value for is read from the variables of the environment the server lists
/// (`secretsFromEnvironment`) : the same both ways, the secret first, never a variable the server does not list, and
/// never for another secret named by the call.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_name_the_secret_lacks_is_read_from_the_environment_the_server_lists() {
    let Some(installation) = installation_named_with(
        "sys_secret_environment",
        "secretenv",
        &[
            ("am__secretsFromEnvironment", "STRIPE_*, x.y"),
            ("STRIPE_KEY", "sk_test_from_the_environment"),
            ("x.y", "never : the secret has it"),
            ("NOT_LISTED", "never : the server does not list it"),
        ],
    )
    .await
    else {
        return;
    };
    let plain = request(Document::new(), Document::new());
    let custom = "CUSTOM_APIS";
    let asked = |args: Vec<Bson>| both_ways(&installation, custom, &plain, args);
    assert_eq!(asked(vec![bson!("STRIPE_KEY")]).await.0, bson!("sk_test_from_the_environment"));
    assert_eq!(asked(vec![bson!("x.y")]).await.0, bson!("a key with a dot"), "the secret first");
    assert_eq!(asked(vec![bson!("NOT_LISTED")]).await.0, Bson::Null, "what code gets for undefined");
    assert_eq!(asked(vec![bson!("db.url")]).await.0, bson!("mysql://u:p@db.shop:3306/shop"));
    assert_eq!(
        asked(vec![bson!(["db.port", "STRIPE_KEY", "NOT_LISTED"])]).await.0,
        Bson::Array(vec![bson!(3306), bson!("sk_test_from_the_environment"), Bson::Undefined])
    );
    assert_eq!(asked(vec![bson!("STRIPE_KEY"), bson!("other")]).await.0, Bson::Null, "another secret : no environment");
}

/// A server which lists nothing answers as before : a name the secret lacks is undefined, whatever the environment has.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_server_which_lists_nothing_answers_as_before() {
    let Some(installation) =
        installation_named_with("sys_secret_no_environment", "secretnoenv", &[("STRIPE_KEY", "sk_never")]).await
    else {
        return;
    };
    let plain = request(Document::new(), Document::new());
    let (value, _) = both_ways(&installation, "CUSTOM_APIS", &plain, vec![bson!("STRIPE_KEY")]).await;
    assert_eq!(value, Bson::Null, "what code gets for undefined");
}
