//! The code of a custom API and of its hooks is read once, whatever its length : a call after it finds what was made of
//! it. So a call costs the same for short code and for long code, and an API which changed has its new code at once.

use std::sync::Arc;
use std::time::{Duration, Instant};

use bson::oid::ObjectId;
use bson::{Bson, Document, doc};

use crate::app::{App, collection};
use crate::consts::path;
use crate::instance::Handled;
use crate::request::ApiRequest;

/// An account with custom APIs, whose code runs in a runner of the Node.js of this machine.
struct Place {
    app: Arc<App>,
    account: ObjectId,
    _root: tempfile::TempDir,
}

impl Place {
    /// `None` on a machine without Node.js. `port` : one no other test has.
    async fn open(name: &str, port: &str) -> Option<Self> {
        if !crate::testing::has_node() {
            return None;
        }
        // Every piece of code goes to its sandbox, as on a server which hosts many accounts.
        let settings = [("AM_SANDBOX_HOST", "local"), ("am__port", port), ("am__sandbox__codeInServer", "false")];
        let (app, root) = crate::testing::app_on_store_with(name, &settings).await?;
        let place = Self { app, account: ObjectId::new(), _root: root };
        let user = doc! {
            "_id": place.account, "name": name, "apiPath": "shop", "email": format!("{name}@long.test"),
            "userType": "ADMIN", "active": true,
        };
        place.store(collection::USERS, user).await;
        Some(place)
    }

    async fn store(&self, collection: &str, document: Document) {
        let stored = self.app.meta.database().collection::<Document>(collection);
        stored.insert_one(document).await.expect("stored");
        self.app.meta.cache().invalidate(collection);
    }

    /// A custom API with this code, and versions with their hooks.
    async fn custom_api(&self, name: &str, code: &str, versions: Vec<Document>) {
        let api = doc! {
            "user": self.account, "active": true, "name": name, "path": format!("/{name}"), "requestMethod": "GET",
            "apiAccessType": "IS_PUBLIC", "functionCode": code, "functionCodeJS": code, "functionCodeMap": map_of(code),
            "versions": versions,
        };
        self.store(collection::CUSTOM_APIS, api).await;
    }

    /// The API is saved with another code, or with other hooks.
    async fn change(&self, name: &str, set: Document) {
        let stored = self.app.meta.database().collection::<Document>(collection::CUSTOM_APIS);
        let changed = stored.update_one(doc! { "name": name }, doc! { "$set": set }).await.expect("changed");
        assert_eq!(changed.matched_count, 1, "{name}");
        self.app.meta.cache().invalidate(collection::CUSTOM_APIS);
    }

    async fn called(&self, name: &str) -> String {
        self.called_with(name, Document::new()).await
    }

    async fn called_with(&self, name: &str, headers: Document) -> String {
        let request = ApiRequest {
            method: "GET".to_owned(),
            url: format!("{}/shop/{name}", path::CUSTOM_API),
            params: doc! { "apiPath": "shop", "tail": format!("/{name}") },
            headers,
            request_id: uuid::Uuid::new_v4().to_string(),
            ..ApiRequest::default()
        };
        match Box::pin(crate::custom::handle(&self.app, request)).await {
            Handled::Answer(answer) => String::from_utf8_lossy(&answer.body).into_owned(),
            other => panic!("{name} : {other:?}"),
        }
    }

    async fn close(self) {
        self.app.sandboxes.shutdown().await;
    }
}

/// Code which answers `says`, about `length` bytes long.
fn code_of(says: &str, length: usize) -> String {
    use std::fmt::Write as _;

    let mut code = String::from("\"use strict\";\n");
    let mut number = 0;
    while code.len() < length {
        number += 1;
        let _ = write!(
            code,
            "function step_{number}(value) {{\n    if (value === undefined) return null;\n    return {{ number: {number}, value: String(value).trim(), kept: true }};\n}}\n"
        );
    }
    let _ = write!(code, "async function main(g) {{\n    {says}\n}}\nmodule.exports = main;\n");
    code
}

/// A text as long as the source map of the code would be.
fn map_of(code: &str) -> String {
    format!(
        r#"{{"version":3,"sources":["MainSandbox.ts"],"names":[],"mappings":"{}"}}"#,
        "AACA;".repeat(code.len() / 5)
    )
}

fn hook(name: &str, code: &str) -> Document {
    doc! {
        "_id": ObjectId::new(), "name": name, "isActive": true, "hookCode": code, "hookCodeJS": code,
        "hookCodeMap": map_of(code),
    }
}

/// The `data` of an answer.
fn data_of(answer: &str) -> Bson {
    match am_value::json::parse(answer) {
        Ok(Bson::Document(answer)) if answer.get("success") == Some(&Bson::Boolean(true)) => {
            answer.get("data").cloned().unwrap_or(Bson::Undefined)
        }
        other => panic!("{other:?}"),
    }
}

/// An API which is saved runs its new code with the next call : the code of the API, and of the hooks before and after it.
/// So does one whose code went back to what it was.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_changed_api_runs_its_new_code_at_once() {
    let Some(place) = Place::open("long_code_changed", "47982").await else { return };
    let api = |says: &str| code_of(&format!("return [g.res.shared.before, '{says}'];"), 20_000);
    let before = |says: &str| hook("before", &code_of(&format!("g.res.shared.before = '{says}';"), 20_000));
    let after =
        |says: &str| hook("after", &code_of(&format!("g.res.output.push('{says}', g.req.postHooks.length);"), 20_000));
    let versions = |pre: &str, post: &str| {
        vec![
            doc! { "name": "v1", "version": "1", "isActive": true, "preHooks": [before(pre)], "postHooks": [after(post)] },
        ]
    };
    let changed = |code: &str| doc! { "functionCode": code, "functionCodeJS": code, "functionCodeMap": map_of(code) };
    place.custom_api("orders", &api("one"), versions("a", "b")).await;
    let mut wrong = Vec::new();
    for (set, expected) in [
        (Document::new(), bson::bson!(["a", "one", "b", 1])),
        (changed(&api("two")), bson::bson!(["a", "two", "b", 1])),
        (doc! { "versions": versions("c", "b") }, bson::bson!(["c", "two", "b", 1])),
        (doc! { "versions": versions("c", "d") }, bson::bson!(["c", "two", "d", 1])),
        (changed(&api("one")), bson::bson!(["c", "one", "d", 1])),
    ] {
        if !set.is_empty() {
            place.change("orders", set).await;
        }
        for _ in 0..3 {
            let answer = data_of(&place.called("orders").await);
            if answer != expected {
                wrong.push((expected.clone(), answer));
            }
        }
    }
    place.close().await;
    assert!(wrong.is_empty(), "expected, answered : {wrong:#?}");
}

/// A hook finds the hooks which follow it (`g.req.postHooks`), and the ones it leaves there run : for its request, and for
/// no other one.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_hook_changes_the_hooks_which_follow_it_for_its_own_request() {
    let Some(place) = Place::open("long_code_following", "47983").await else { return };
    let says = |text: &str| format!("async function main(g) {{ {text} }}\nmodule.exports = main;\n");
    let before = says(
        "const [first] = g.req.postHooks; g.res.shared.found = [first.name, first.hookCodeJS.length > 5000]; \
         if (g.req.headers['x-change']) g.req.postHooks = [{ ...first, hookCodeJS: first.hookCodeJS.replace(`'stored'`, `'changed'`) }];",
    );
    let after = code_of("g.res.output.push('stored');", 6000);
    let versions = vec![doc! {
        "name": "v1", "version": "1", "isActive": true, "preHooks": [hook("before", &before)],
        "postHooks": [hook("after", &after)],
    }];
    place.custom_api("orders", &says("return [...g.res.shared.found];"), versions).await;
    let mut answers = Vec::new();
    for headers in [Document::new(), doc! { "x-change": "1" }, Document::new()] {
        answers.push(data_of(&place.called_with("orders", headers).await));
    }
    place.close().await;
    let expected = ["stored", "changed", "stored"].map(|ran| bson::bson!(["after", true, ran]));
    assert_eq!(answers, expected);
}

/// What a call of a custom API takes, by how long its code and the one of its hooks is : a measurement, not a check.
/// `cargo test --profile quick -p am-core --lib long_code_tests::measured -- --ignored --nocapture`
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a measurement"]
async fn measured() {
    let Some(place) = Place::open("long_code_measured", "47981").await else { return };
    let (short, long) = (code_of("return { ok: true };", 0), code_of("return { ok: true };", 113 * 1024));
    let version = |pre: Vec<Document>, post: Vec<Document>| doc! { "name": "v1", "version": "1", "isActive": true, "preHooks": pre, "postHooks": post };
    let says = |length: usize| code_of("g.res.shared.seen = true;", length);
    place.custom_api("short", &short, Vec::new()).await;
    place.custom_api("long", &long, Vec::new()).await;
    for (name, length) in [("short_pre", 0), ("long_pre", 113 * 1024)] {
        place.custom_api(name, &short, vec![version(vec![hook("before", &says(length))], Vec::new())]).await;
    }
    for (name, length) in [("short_post", 0), ("long_post", 113 * 1024)] {
        place.custom_api(name, &short, vec![version(Vec::new(), vec![hook("after", &says(length))])]).await;
    }
    println!(
        "code {} and {} bytes, map {} and {} bytes",
        short.len(),
        long.len(),
        map_of(&short).len(),
        map_of(&long).len()
    );
    let names = ["short", "long", "short_pre", "long_pre", "short_post", "long_post"];
    // `AM_TEST_LONG_CODE='long 500'` : that API alone, so many times. (For a tool which counts what a process does.)
    if let Ok(asked) = std::env::var("AM_TEST_LONG_CODE") {
        let (name, count) = asked.split_once(' ').expect("an API and how often");
        for _ in 0..count.parse::<u32>().expect("how often") {
            place.called(name).await;
        }
        return place.close().await;
    }
    for name in names {
        for _ in 0..300 {
            let answer = place.called(name).await;
            assert!(answer.contains(r#""data":{"ok":true}"#), "{name} : {answer}");
        }
    }
    let mut best = vec![Duration::MAX; names.len()];
    for _ in 0..3 {
        for (name, best) in names.iter().zip(&mut best) {
            let (count, started) = (1500_u32, Instant::now());
            for _ in 0..count {
                place.called(name).await;
            }
            *best = (*best).min(started.elapsed() / count);
        }
    }
    for (name, took) in names.iter().zip(best) {
        println!("{name:<11} {took:?} a call");
    }
    place.close().await;
}
