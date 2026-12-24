//! The system APIs which answer code at once besides its secret ([`super::Sys::at_once`] ; the secret in
//! `sys_secret_tests.rs`) : encryption, decryption, hashes, and the keys of the cache of code. Every call is made both
//! ways, at once where it can be and the whole way (a request whose parameters carry headers, which change nothing of the
//! call, goes the whole way), and both ways answer the same : the same value or the same errors, and the id of a
//! request in the logs of the code. What an encryption gives differs from one call to the next (its vector is drawn
//! anew) : it is compared decrypted.
//!
//! What sends a call the whole way is counted : the whole answer, what an API refuses, settings of the API in any state,
//! an event it triggers, a web socket event, a log profile which writes its calls, hooks which run, a step of a cycle, a token of the admin panel, a run of the panel, an origin the account refuses, an
//! account which is not there, a visitor of a website, a refresh token. Each of them changes nothing for another API.
//!
//! Needs `AM_TEST_MONGODB` and `AM_TEST_REDIS` (the keys of code are kept in the Redis of the test, the logs have a
//! database of the test).

use std::sync::Arc;

use am_sandbox::{Called, Calls as _, There, Wrong};
use bson::oid::ObjectId;
use bson::{Bson, Document, bson, doc};
use futures_util::future::BoxFuture;

use super::{AT_ONCE, REQUEST_ID_PREFIX, Sys};
use crate::app::{App, collection};
use crate::system::SystemApi;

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

/// The account which has no secret : the account of a test is named after the test (its calls are counted by its name).
const WITHOUT_SECRET: &str = "atoncebare";
/// What the default secret names for hashes.
const NONCE: &str = "the nonce of the hashes";

/// The keys of the default secret : what encrypts and hashes when a call names nothing (an algorithm in small letters
/// is taken in capitals).
fn default_keys() -> Document {
    doc! {
        "common": {
            "encryptionAlgorithmFETransfer": "aes", "secretFETransfer": "the secret of the frontends",
            "hashingAlgorithm": "sha256", "nonce": NONCE,
        },
    }
}

struct Installation {
    app: Arc<App>,
    _root: tempfile::TempDir,
    user_id: ObjectId,
    /// The path of the account.
    path: &'static str,
    logs: String,
}

/// An installation of its own, whose account has the path `path`.
async fn installation(path: &'static str) -> Option<Installation> {
    let mongodb = std::env::var("AM_TEST_MONGODB").ok()?;
    let (host, port) =
        std::env::var("AM_TEST_REDIS").ok()?.split_once(':').map(|(host, port)| (host.to_owned(), port.to_owned()))?;
    // The keys of code are kept in the Redis of the answers : the one of the test. The logs have a database : the log
    // profile of the account says which calls leave an entry there.
    let nodes = format!(r#"{{nodes: [{{port: {port}, host: "{host}", pass: ""}}]}}"#);
    let logs = crate::testing::scratch_database(&mongodb, &format!("{path}_logs"));
    let settings = [("am__redisExternal", nodes.as_str()), ("am__logs__mongo_db_connection_logs", logs.as_str())];
    let (app, root) = crate::testing::installation_with(path, &settings).await?;
    assert!(app.logs.is_wanted(&app).await, "the logs have a database");
    let user_id = ObjectId::new();
    let database = app.meta.database();
    let users = [
        doc! {
            "_id": user_id, "name": path, "apiPath": path, "email": "at-once@shop.test", "userType": "ADMIN", "active": true,
            "settings": { "allowedOrigins": ["https://shop.test"] },
        },
        doc! {
            "_id": ObjectId::new(), "name": WITHOUT_SECRET, "apiPath": WITHOUT_SECRET, "email": "bare@shop.test",
            "userType": "ADMIN", "active": true,
        },
    ];
    database.collection::<Document>(collection::USERS).insert_many(users).await.expect("the accounts");
    let text = am_value::json::to_string(&Bson::Document(default_keys()));
    let keys = am_crypto::fixed_iv::encrypt(&text, crate::testing::DB_KEY).expect("a key of the right length");
    let secret = doc! { "user": user_id, "name": "Default", "isDefault": true, "active": true, "keys": keys };
    database.collection::<Document>(collection::SECRETS).insert_one(secret).await.expect("the secret");
    app.meta.cache().invalidate_all();
    Some(Installation { app, _root: root, user_id, path, logs })
}

impl Installation {
    /// The path of the account whose code runs : the one the request names, else the one of the installation.
    fn path_of<'a>(&'a self, req: &'a Document) -> &'a str {
        req.get_document("params").ok().and_then(|params| params.get_str("apiPath").ok()).unwrap_or(self.path)
    }

    fn sys(&self, category: &str, req: &Document) -> Sys {
        Sys::new(Arc::clone(&self.app), category, self.path_of(req), req)
    }

    /// How many calls of the API `id` of the account were answered at once.
    fn at_once(&self, id: &'static str) -> u64 {
        Self::at_once_of(self.path, id)
    }

    fn at_once_of(path: &str, id: &'static str) -> u64 {
        AT_ONCE.lock().get(&(path.to_owned(), id)).copied().unwrap_or_default()
    }

    /// Saves a document of API Maker's own : every server reads it from now on.
    async fn put(&self, collection: &str, document: Document) {
        self.app.meta.database().collection::<Document>(collection).insert_one(document).await.expect("saved");
        self.app.meta.cache().invalidate(collection);
    }

    /// Removes the documents of the account from a collection of API Maker's own.
    async fn clear(&self, collection: &str) {
        let of_account = doc! { "user": self.user_id };
        self.app.meta.database().collection::<Document>(collection).delete_many(of_account).await.expect("removed");
        self.app.meta.cache().invalidate(collection);
    }
}

fn request(params: Document, headers: Document) -> Document {
    doc! { "params": params, "headers": headers, "requestId": "a-request" }
}

/// The same request, with headers among its parameters : its calls go the whole way.
fn whole(req: &Document) -> Document {
    let mut whole = req.clone();
    let mut params = whole.get_document("params").cloned().unwrap_or_default();
    params.insert("headers", Document::new());
    whole.insert("params", params);
    whole
}

/// What a call answered, and whether the logs of the code got the id of its request.
type Answered = (Result<Bson, Vec<Bson>>, bool);

fn answered(called: Called) -> Answered {
    let marked = called.logs.len() == 1 && called.logs[0].starts_with(REQUEST_ID_PREFIX);
    (called.outcome, marked)
}

/// A whole answer without what differs from one call to the next : the time it took.
fn without_time(outcome: Result<Bson, Vec<Bson>>) -> Result<Bson, Vec<Bson>> {
    match outcome {
        Ok(Bson::Document(mut envelope)) if envelope.contains_key("statusCode") => {
            envelope.remove("meta");
            Ok(Bson::Document(envelope))
        }
        other => other,
    }
}

/// What an encryption answered, decrypted with the algorithm and the secret of its call (`args`) : what it was given
/// back, in place of a text which differs from one call to the next. A whole answer is decrypted where its data is.
async fn opened(installation: &Installation, args: &[Bson], answered: Answered) -> Answered {
    let (outcome, marked) = answered;
    let open = async |sealed: &str| {
        let mut asked = vec![Bson::String(sealed.to_owned())];
        if let Some(Bson::String(_)) = args.get(1) {
            asked.extend(args.iter().skip(1).take(2).cloned());
        }
        let sys = installation.sys("CUSTOM_APIS", &whole(&request(Document::new(), Document::new())));
        let (opened, _) = self::answered(sys.call("system.decrypt", asked, Arc::new(Runner)).await);
        bson!({ "opened": opened.unwrap_or_else(|errors| bson!({ "errors": errors })) })
    };
    let outcome = match outcome {
        Ok(Bson::String(sealed)) => Ok(open(&sealed).await),
        Ok(Bson::Document(mut envelope)) => {
            if let Some(Bson::String(sealed)) = envelope.get("data").cloned() {
                envelope.insert("data", open(&sealed).await);
            }
            Ok(Bson::Document(envelope))
        }
        other => other,
    };
    (outcome, marked)
}

/// A call both ways : at once where it can be, and the whole way. Gives what was answered, and whether the call was
/// answered at once.
async fn both_ways(
    installation: &Installation,
    category: &str,
    req: &Document,
    api: &str,
    args: Vec<Bson>,
) -> (Result<Bson, Vec<Bson>>, bool) {
    let id = SystemApi::of_call(api).expect("a system API").id();
    let at_once_until_now = || Installation::at_once_of(installation.path_of(req), id);
    let before = at_once_until_now();
    let sys = installation.sys(category, req);
    let mut first = answered(sys.call(api, args.clone(), Arc::new(Runner)).await);
    let at_once = at_once_until_now() > before;
    let sys = installation.sys(category, &whole(req));
    let mut second = answered(sys.call(api, args.clone(), Arc::new(Runner)).await);
    assert_eq!(at_once_until_now(), before + u64::from(at_once), "{api} : the whole way is never at once");
    if api == "system.encrypt" {
        first = opened(installation, &args, first).await;
        second = opened(installation, &args, second).await;
    }
    let (first, second) = ((without_time(first.0), first.1), (without_time(second.0), second.1));
    assert_eq!(first, second, "{category} {req} {api} {args:?} : at once and the whole way");
    (first.0, at_once)
}

/// [`both_ways`] for code of a custom API on a plain request.
async fn plain(installation: &Installation, api: &str, args: Vec<Bson>) -> (Result<Bson, Vec<Bson>>, bool) {
    both_ways(installation, "CUSTOM_APIS", &request(Document::new(), Document::new()), api, args).await
}

fn hash_of(text: &str) -> Bson {
    Bson::String(am_crypto::hash::hmac_sha256_hex(NONCE.as_bytes(), text.as_bytes()))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn encryption_hashes_and_the_keys_of_code_are_answered_at_once_as_the_whole_way_answers_them() {
    let Some(installation) = installation("atonce").await else { return };

    // Hashes : of a text as it is, of anything else as its JSON ; of nothing as of `{}`, which is what the API gets.
    for (args, expected) in [
        (vec![bson!("password")], hash_of("password")),
        (vec![bson!("")], hash_of("")),
        (vec![bson!({ "a": 1, "b": [true, Bson::Null] })], hash_of(r#"{"a":1,"b":[true,null]}"#)),
        (vec![bson!(7)], hash_of("7")),
        (vec![bson!([])], hash_of("[]")),
        (vec![Bson::Null], hash_of("{}")),
        (vec![Bson::Undefined], hash_of("{}")),
        (vec![], hash_of("{}")),
        (vec![bson!("password"), bson!(false)], hash_of("password")),
    ] {
        let (value, at_once) = plain(&installation, "system.hash", args.clone()).await;
        assert_eq!((value, at_once), (Ok(expected), true), "hash {args:?}");
    }

    // Encryption, with the keys of the secret or with what the call names : what is decrypted is what was sent.
    for (args, expected) in [
        (vec![bson!({ "card": "4111", "n": 2 })], bson!({ "card": "4111", "n": 2 })),
        (vec![bson!("text")], bson!("text")),
        (vec![bson!("text"), bson!("RC4"), bson!("pass-1")], bson!("text")),
        (vec![bson!("text"), bson!("TRIPLEDES"), bson!("pass-1")], bson!("text")),
        (vec![bson!([1, "two"]), bson!("AES"), bson!("pass-1")], bson!([1, "two"])),
        (vec![bson!("text"), bson!(false)], bson!("text")),
    ] {
        let (value, at_once) = plain(&installation, "system.encrypt", args.clone()).await;
        assert_eq!((value, at_once), (Ok(bson!({ "opened": expected })), true), "encrypt {args:?}");
    }

    // Decryption of what was encrypted : with the keys of the secret, and with what the call names. (What was not
    // encrypted, or with another secret, decrypts to noise : a salt is drawn for a text without one, as CryptoJS does.)
    let sys = installation.sys("CUSTOM_APIS", &whole(&request(Document::new(), Document::new())));
    let sealed = |args: Vec<Bson>| {
        let sys = &sys;
        async move { sys.call("system.encrypt", args, Arc::new(Runner)).await.outcome.expect("encrypted") }
    };
    let by_default = sealed(vec![bson!({ "card": "4111" })]).await;
    let by_rc4 = sealed(vec![bson!({ "card": "4111" }), bson!("RC4"), bson!("pass-1")]).await;
    for (args, expected) in [
        (vec![by_default.clone()], bson!({ "card": "4111" })),
        (vec![by_rc4.clone(), bson!("RC4"), bson!("pass-1")], bson!({ "card": "4111" })),
        (vec![by_rc4.clone(), bson!("RC4"), bson!("pass-1"), bson!(false)], bson!({ "card": "4111" })),
    ] {
        let (value, at_once) = plain(&installation, "system.decrypt", args.clone()).await;
        assert_eq!((value, at_once), (Ok(expected), true), "decrypt {args:?}");
    }

    // The keys of code : kept, read back, read with a key which is not there, removed. They stay while they are read
    // back : no save of a secret of another test flushes them meanwhile.
    let keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let key = |name: &str| bson!(format!("at-once:{}:{name}", std::process::id()));
    // What the cache said to each step : the keys kept for good in one step first (`MSET`), then each key by itself.
    let ok = || bson!([Bson::Null, "OK"]);
    for (api, args, expected) in [
        ("cache.setKey", vec![key("a"), bson!("v1")], bson!([ok(), ok()])),
        ("cache.setKey", vec![key("b"), bson!("v2"), bson!(60)], bson!([ok()])),
        (
            "cache.setKey",
            vec![bson!([{ "key": key("c"), "value": "v3" }, { "key": key("d"), "value": "v4", "ttl": 60 }])],
            bson!([ok(), ok(), ok()]),
        ),
        ("cache.getKey", vec![key("a")], bson!("v1")),
        ("cache.getKey", vec![key("gone")], Bson::Null),
        ("cache.getKey", vec![bson!([key("a"), key("gone"), key("d")])], bson!(["v1", Bson::Null, "v4"])),
        ("cache.getKey", vec![bson!([])], bson!([])),
        ("cache.removeKey", vec![key("a")], bson!(true)),
        ("cache.removeKey", vec![bson!([key("b"), key("c"), key("d")])], bson!(true)),
        ("cache.getKey", vec![bson!([key("a"), key("b"), key("c"), key("d")])], bson!([null, null, null, null])),
    ] {
        let (value, at_once) = plain(&installation, api, args.clone()).await;
        assert_eq!((value, at_once), (Ok(expected), true), "{api} {args:?}");
    }
    drop(keys_stay);

    // What goes the whole way : the same answer, the same errors.
    let some = Document::new;
    let whole_way: Vec<(Document, &str, &str, Vec<Bson>)> = vec![
        // The whole answer.
        (request(some(), some()), "CUSTOM_APIS", "system.hash", vec![bson!("password"), bson!(true)]),
        (request(some(), some()), "CUSTOM_APIS", "system.encrypt", vec![bson!("text"), bson!(true)]),
        (request(some(), some()), "CUSTOM_APIS", "system.decrypt", vec![by_default.clone(), bson!(true)]),
        (request(some(), some()), "CUSTOM_APIS", "cache.getKey", vec![key("a"), bson!(true)]),
        (
            request(some(), some()),
            "CUSTOM_APIS",
            "cache.setKey",
            vec![key("e"), bson!("v"), Bson::Undefined, bson!(true)],
        ),
        // What the APIs refuse : nothing to encrypt, an algorithm which is not known, one without its secret, an algorithm
        // which does not decrypt, nothing to decrypt, an account without a secret to encrypt with.
        (request(some(), some()), "CUSTOM_APIS", "system.encrypt", vec![Bson::Null]),
        (request(some(), some()), "CUSTOM_APIS", "system.encrypt", vec![Bson::Undefined]),
        (request(some(), some()), "CUSTOM_APIS", "system.encrypt", vec![]),
        (request(some(), some()), "CUSTOM_APIS", "system.encrypt", vec![bson!("text"), bson!("NOPE"), bson!("p")]),
        (request(some(), some()), "CUSTOM_APIS", "system.encrypt", vec![bson!("text"), bson!("AES")]),
        (
            request(some(), some()),
            "CUSTOM_APIS",
            "system.decrypt",
            vec![bson!("plain text"), bson!("SHA256"), bson!("x")],
        ),
        (request(some(), some()), "CUSTOM_APIS", "system.decrypt", vec![Bson::Null]),
        (request(some(), some()), "CUSTOM_APIS", "system.decrypt", vec![Bson::Undefined]),
        (request(doc! { "apiPath": WITHOUT_SECRET }, some()), "CUSTOM_APIS", "system.hash", vec![bson!("password")]),
        (request(doc! { "apiPath": WITHOUT_SECRET }, some()), "CUSTOM_APIS", "system.encrypt", vec![bson!("text")]),
        // The hooks of the API run for the call.
        (request(doc! { "skipHookRunning": false }, some()), "CUSTOM_APIS", "system.hash", vec![bson!("password")]),
        (request(doc! { "skipHookRunning": false }, some()), "CUSTOM_APIS", "cache.getKey", vec![key("a")]),
        // A step of a cycle.
        (request(some(), some()), "AM_EVENTS", "system.hash", vec![bson!("password")]),
        // A request of the admin panel, a run of the panel.
        (
            request(some(), doc! { "authorization": "not a token" }),
            "CUSTOM_APIS",
            "system.hash",
            vec![bson!("password")],
        ),
        (request(some(), doc! { "x-am-code-exec-id": "run-1" }), "CUSTOM_APIS", "system.hash", vec![bson!("password")]),
        // An origin the account refuses, an account which is not there.
        (
            request(some(), doc! { "origin": "https://other.test" }),
            "CUSTOM_APIS",
            "system.hash",
            vec![bson!("password")],
        ),
        (request(doc! { "apiPath": "nobody" }, some()), "CUSTOM_APIS", "cache.getKey", vec![key("a")]),
    ];
    for (req, category, api, args) in whole_way {
        let (_, at_once) = both_ways(&installation, category, &req, api, args.clone()).await;
        assert!(!at_once, "{category} {req} {api} {args:?} : went the whole way");
    }
    // What the validation of the cache refuses, and what it takes : the same answer both ways, whichever way it went.
    for (api, args) in [
        ("cache.getKey", vec![bson!({ "a": 1 })]),
        ("cache.setKey", vec![bson!(5)]),
        ("cache.setKey", vec![bson!([5])]),
        ("cache.removeKey", vec![bson!(5)]),
        ("cache.removeKey", vec![]),
    ] {
        let _answered_both_ways_alike = plain(&installation, api, args).await;
    }
    // A step of a cycle which is asked not to be one, the code of an API of a table and of a scheduler : at once.
    for (req, category) in [
        (request(doc! { "noCycle": true }, Document::new()), "AM_EVENTS"),
        (request(Document::new(), Document::new()), "INSTANCES"),
        (request(Document::new(), Document::new()), "SCHEDULERS"),
        (request(Document::new(), doc! { "origin": "https://shop.test" }), "CUSTOM_APIS"),
    ] {
        let answered = both_ways(&installation, category, &req, "system.hash", vec![bson!("password")]).await;
        assert_eq!(answered, (Ok(hash_of("password")), true), "{category} {req}");
    }
    // A visitor of a website : its calls ask who calls, and run the hooks.
    let before = installation.at_once("HASH_DATA");
    let visitor = installation.sys("SSR", &request(Document::new(), Document::new())).for_visitor();
    visitor.call("system.hash", vec![bson!("password")], Arc::new(Runner)).await;
    assert_eq!(installation.at_once("HASH_DATA"), before, "a visitor goes the whole way");

    crate::testing::drop_database(&installation.app).await;
    drop_logs(&installation).await;
}

/// What the account sets for an API sends the calls of that API the whole way, and only of that API : settings in any
/// state, an event the API triggers, a web socket event, a log profile which writes its calls. Once it is gone, the calls
/// are answered at once again.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_the_account_sets_for_an_api_sends_its_calls_the_whole_way() {
    let Some(installation) = installation("atonceset").await else { return };
    let user = installation.user_id;
    let hash = || plain(&installation, "system.hash", vec![bson!("password")]);
    let key = format!("at-once:{}:set", std::process::id());
    let get = || plain(&installation, "cache.getKey", vec![bson!(key.as_str())]);
    assert_eq!(hash().await, (Ok(hash_of("password")), true));

    // Each of them sends the calls of `HASH_DATA` the whole way. What is set for one API is not set for another one : a
    // log profile which writes every system API is set for the keys of the cache too.
    let set: Vec<(&str, Document, bool)> = vec![
        (collection::SYSTEM_API_SETTINGS, doc! { "user": user, "apiId": "HASH_DATA", "active": false }, true),
        (
            collection::SYSTEM_API_SETTINGS,
            doc! { "user": user, "apiId": "HASH_DATA", "active": true, "enableCaching": false },
            true,
        ),
        (
            collection::EVENTS,
            doc! {
                "user": user, "name": "hashed", "active": true, "isAutomaticallyTriggerOnApiHit": true,
                "triggerOnApis": [{ "apiCategory": "SYSTEM_APIS", "systemApiName": "HASH_DATA" }],
            },
            true,
        ),
        (
            collection::WEB_SOCKET_EVENTS,
            doc! { "user": user, "name": "hashes", "active": true, "apiCategory": "SYSTEM_APIS", "systemApiName": "HASH_DATA" },
            true,
        ),
        (
            collection::LOG_PROFILES,
            doc! { "user": user, "name": "all", "isDefault": true, "active": true, "apisRegex": { "allSystemApis": true } },
            false,
        ),
        (
            collection::LOG_PROFILES,
            doc! {
                "user": user, "name": "hashes", "isDefault": true, "active": true,
                "queryParams": { "systemApiNames": ["HASH_DATA"] },
            },
            true,
        ),
    ];
    for (named, document, keys_at_once) in set {
        installation.put(named, document.clone()).await;
        let (value, at_once) = hash().await;
        assert_eq!((value, at_once), (Ok(hash_of("password")), false), "{named} {document} : the whole way");
        let (_, key_at_once) = get().await;
        assert_eq!(key_at_once, keys_at_once, "{named} {document} : the keys of the cache");
        installation.clear(named).await;
        assert_eq!(hash().await, (Ok(hash_of("password")), true), "{named} {document} : gone");
    }

    // What changes nothing for the call : an event which is not in use, or triggered by another API, a log profile
    // which is not the default one or writes other APIs.
    let unset: Vec<(&str, Document)> = vec![
        (
            collection::EVENTS,
            doc! {
                "user": user, "name": "off", "active": false, "isAutomaticallyTriggerOnApiHit": true,
                "triggerOnApis": [{ "apiCategory": "SYSTEM_APIS", "systemApiName": "HASH_DATA" }],
            },
        ),
        (
            collection::EVENTS,
            doc! {
                "user": user, "name": "encrypted", "active": true, "isAutomaticallyTriggerOnApiHit": true,
                "triggerOnApis": [{ "apiCategory": "SYSTEM_APIS", "systemApiName": "ENCRYPT_DATA" }],
            },
        ),
        (
            collection::LOG_PROFILES,
            doc! { "user": user, "name": "other", "isDefault": false, "active": true, "apisRegex": { "allSystemApis": true } },
        ),
        (
            collection::LOG_PROFILES,
            doc! {
                "user": user, "name": "encryption", "isDefault": true, "active": true,
                "queryParams": { "systemApiNames": ["ENCRYPT_DATA"] }, "apisRegex": { "allCustomApis": true },
            },
        ),
    ];
    for (named, document) in unset {
        installation.put(named, document.clone()).await;
        assert_eq!(hash().await, (Ok(hash_of("password")), true), "{named} {document} : at once");
        installation.clear(named).await;
    }

    // A token of an API user of the account : at once. A refresh token goes the whole way, which refuses it.
    let secret = crate::instance::access::jwt_secret(&installation.app).await.ok().flatten();
    let secret = secret.expect("the settings of the root user sign the tokens of API users");
    let guid = "api-user-of-at-once";
    let api_user = doc! {
        "_id": ObjectId::new(), "user": user, "guid": guid, "username": "hasher", "active": true,
        "apiUserPasswordChangedAt": bson::DateTime::from_millis(1_791_080_503_959),
    };
    installation.put(collection::API_USERS, api_user).await;
    let sign = |claims: serde_json::Value| {
        let serde_json::Value::Object(claims) = claims else { panic!("claims") };
        let now = bson::DateTime::now().timestamp_millis() / 1000;
        let options = crate::sites::users::sign_options(&installation.app, 3600.0);
        am_crypto::jwt::sign(&claims, secret.as_bytes(), &options, now).expect("signed")
    };
    let of_user = serde_json::json!({
        "guid": guid, "username": "hasher", "user": user.to_hex(), "apiUserPasswordChangedAt": "2026-10-04T02:21:43.959Z",
    });
    let mut refresh = of_user.clone();
    refresh["__isRefreshToken"] = serde_json::json!(true);
    for (claims, at_once) in [(of_user, true), (refresh, false)] {
        let req = request(Document::new(), doc! { "x-am-authorization": sign(claims.clone()) });
        let (_, answered_at_once) =
            both_ways(&installation, "CUSTOM_APIS", &req, "system.hash", vec![bson!("password")]).await;
        assert_eq!(answered_at_once, at_once, "{claims}");
    }

    crate::testing::drop_database(&installation.app).await;
    drop_logs(&installation).await;
}

/// The database of the logs of the test goes with it.
async fn drop_logs(installation: &Installation) {
    if let Ok(client) = mongodb::Client::with_uri_str(&installation.logs).await
        && let Some(database) = client.default_database()
    {
        let _ = database.drop().await;
    }
}

// ───────────────────────────────────────── how fast ─────────────────────────────────────────

/// Microseconds per call of `calls` calls made one after the other, after a first round which warms what is kept.
async fn timed<F: std::future::Future<Output = ()>>(calls: u32, call: impl Fn() -> F) -> f64 {
    for _ in 0..(calls / 10).max(1) {
        call().await;
    }
    let started = std::time::Instant::now();
    for _ in 0..calls {
        call().await;
    }
    started.elapsed().as_secs_f64() * 1e6 / f64::from(calls)
}

/// How long code waits for each API which answers at once, at once and the whole way, with `AM_TEST_BENCH=1` : the
/// two ways in turn, three rounds, the best of each printed. And what the agent of a runner no longer does for every
/// call : copy its arguments (a save of 2,000 rows).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_call_answered_at_once_takes_microseconds() {
    if std::env::var("AM_TEST_BENCH").is_err() {
        return;
    }
    let Some(installation) = installation("atoncebench").await else { return };
    let plain = request(Document::new(), Document::new());
    let ways = [installation.sys("CUSTOM_APIS", &plain), installation.sys("CUSTOM_APIS", &whole(&plain))];
    let runner: Arc<dyn There> = Arc::new(Runner);
    let call = |way: usize, api: &'static str, args: Vec<Bson>| {
        let (sys, runner) = (&ways[way], Arc::clone(&runner));
        async move {
            let called = sys.call(api, args, runner).await;
            assert!(called.outcome.is_ok(), "{api} : {:?}", called.outcome);
        }
    };
    let sealed = ways[1].call("system.encrypt", vec![bson!({ "card": "4111" })], Arc::clone(&runner)).await;
    let sealed = sealed.outcome.expect("encrypted");
    let key = bson!(format!("at-once:bench:{}", std::process::id()));
    call(1, "cache.setKey", vec![key.clone(), bson!("v1")]).await;
    let cases: Vec<(&'static str, Vec<Bson>)> = vec![
        ("system.getSecret", vec![bson!("common.nonce")]),
        ("system.hash", vec![bson!("password")]),
        ("system.encrypt", vec![bson!({ "card": "4111" })]),
        ("system.decrypt", vec![sealed]),
        ("cache.getKey", vec![key.clone()]),
        ("cache.setKey", vec![key.clone(), bson!("v1"), bson!(60)]),
    ];
    let calls = 10_000;
    for (api, args) in &cases {
        let mut best = [f64::MAX, f64::MAX];
        for _ in 0..3 {
            for (way, kept) in best.iter_mut().enumerate() {
                let took = timed(calls, || call(way, api, args.clone())).await;
                *kept = kept.min(took);
            }
        }
        eprintln!("BENCH {api} : at once {:.2} µs ; the whole way {:.2} µs", best[0], best[1]);
    }
    call(1, "cache.removeKey", vec![key]).await;
    // The copy an agent made of every call before it was made, for a save of 2,000 rows.
    let rows: Vec<Bson> = (0..2000)
        .map(|n| Bson::Document(doc! { "n": n, "title": format!("bulk {n}"), "tags": ["a", "b"], "at": { "x": n } }))
        .collect();
    let args =
        vec![Bson::Document(doc! { "instance": "db", "database": "shop", "collection": "bulk", "saveData": rows })];
    let copied = timed(200, || async {
        std::hint::black_box(args.clone());
    })
    .await;
    eprintln!("BENCH the copy of the arguments of a save of 2,000 rows : {copied:.0} µs");
    crate::testing::drop_database(&installation.app).await;
    drop_logs(&installation).await;
}
