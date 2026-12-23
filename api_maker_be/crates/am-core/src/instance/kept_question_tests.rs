//! Which question a kept answer is of, as callers from outside ask it : the one of the same question however it is written, and
//! of no other one. What is no answer to keep : a failure of the moment. And what is kept with an answer : the headers its
//! code gave it.
//!
//! The tests need a MongoDB and a Redis (`AM_TEST_MONGODB`, `AM_TEST_REDIS`), some of them Node.js.

use bson::{Bson, Document, bson, doc};

use super::Handled;
use super::kept_deep_tests::{Keeping, Shop, plain, schema};
use crate::app::collection;
use crate::consts::{InstanceApi, InstanceApiKind as K, header, path};
use crate::request::ApiRequest;
use crate::response::Answer;

impl Shop {
    /// What a caller from outside is answered, once it is kept.
    async fn answered(&self, api: InstanceApi, query: Document, body: Bson, headers: Document) -> Answer {
        let names = ("mongo", self.rows.name(), "orders");
        let request = ApiRequest { headers, ..Self::request(names, api, query, body) };
        let handled = crate::instance::handle(&self.app, request, api).await;
        self.app.background.wait_for_all().await;
        match handled {
            Handled::Answer(answer) => answer,
            other => panic!("{api:?} : {other:?}"),
        }
    }

    async fn custom_answered(&self, path: &str) -> Answer {
        let request = ApiRequest {
            method: "GET".to_owned(),
            url: format!("{}/shop{path}", path::CUSTOM_API),
            params: doc! { "apiPath": "shop", "tail": path },
            request_id: uuid::Uuid::new_v4().to_string(),
            ..ApiRequest::default()
        };
        let handled = Box::pin(crate::custom::handle(&self.app, request)).await;
        self.app.background.wait_for_all().await;
        match handled {
            Handled::Answer(answer) => answer,
            other => panic!("{path} : {other:?}"),
        }
    }

    /// A custom API whose answers are kept until the orders are written.
    async fn custom_api(&self, name: &str, statements: &str) {
        let custom_api = doc! {
            "user": self.account, "active": true, "name": name, "path": format!("/{name}"), "requestMethod": "GET",
            "enableCaching": true, "apiAccessType": "IS_PUBLIC",
            "functionCodeJS": format!("async function main(g) {{ void process.pid; {statements} }}\nmodule.exports = main;\n"),
            "resetCacheOnModificationOf": [format!("DB:mongo:{}:orders", self.rows.name())],
        };
        self.store(collection::CUSTOM_APIS, vec![custom_api]).await;
    }
}

fn text_of(answer: &Answer) -> String {
    String::from_utf8_lossy(&answer.body).into_owned()
}

/// Two requests, one after the other. A name is written between them, and nobody is told : who asks the same is answered as
/// before, who asks something else is not.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn one_question_has_one_answer_and_two_questions_have_two() {
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Some(shop) = Shop::open_with("kept_question", Keeping::EachTable, &[]).await else { return };
    let query = |body: Bson| (plain(K::Query), Document::new(), body, Document::new());
    let all = |query: Document| (plain(K::GetAll), query, Bson::Undefined, Document::new());
    let with = |headers: Document| (plain(K::Query), Document::new(), bson!({ "sort": { "_id": 1 } }), headers);
    let same = [
        (
            "the parts of a body, and the conditions of a search, in another order",
            query(bson!({ "find": { "name": { "$ne": "x" }, "_id": { "$gt": 0 } }, "sort": { "_id": 1 }, "limit": 3 })),
            query(bson!({ "limit": 3, "sort": { "_id": 1 }, "find": { "_id": { "$gt": 0 }, "name": { "$ne": "x" } } })),
        ),
        (
            "the parameters of an address in another order",
            all(doc! { "sort": "_id", "limit": "3" }),
            all(doc! { "limit": "3", "sort": "_id" }),
        ),
        (
            "headers which change nothing of the answer",
            with(doc! { "user-agent": "one", "x-am-user-timezone": "Asia/Kolkata" }),
            with(doc! { "user-agent": "other", "accept-language": "de" }),
        ),
    ];
    let other = [
        (
            "the columns of a sort in another order",
            query(bson!({ "sort": { "customer_id": 1, "_id": -1 } })),
            query(bson!({ "sort": { "_id": -1, "customer_id": 1 } })),
        ),
        ("another limit", query(bson!({ "sort": { "_id": 1 } })), query(bson!({ "sort": { "_id": 1 }, "limit": 3 }))),
        (
            "a value of another type",
            query(bson!({ "find": { "_id": { "$in": [1, 2] } }, "sort": { "_id": 1 } })),
            query(bson!({ "find": { "_id": { "$in": [1, 2, "1"] } }, "sort": { "_id": 1 } })),
        ),
        (
            "the schema of the table",
            query(bson!({ "sort": { "_id": 1 } })),
            (schema(K::Query), Document::new(), bson!({ "sort": { "_id": 1 } }), Document::new()),
        ),
        ("names in other letters", with(Document::new()), with(doc! { header::RESPONSE_CASE: "constantCase" })),
        ("another shape", with(Document::new()), with(doc! { header::RESPONSE_OBJECT_TYPE: "make_flat" })),
    ];
    let mut wrong = Vec::new();
    for (is_one, (says, first, second)) in
        same.into_iter().map(|case| (true, case)).chain(other.into_iter().map(|case| (false, case)))
    {
        shop.fill("orders").await;
        shop.forget().await;
        let (api, query, body, headers) = first;
        let first = shop.answered(api, query, body, headers).await;
        assert_eq!(first.status, 200, "{says} : {}", text_of(&first));
        shop.rename_unseen("orders", 1, "unseen").await;
        let (api, query, body, headers) = second;
        let second = shop.answered(api, query, body, headers).await;
        assert_eq!(second.status, 200, "{says} : {}", text_of(&second));
        if text_of(&second).contains("unseen") == is_one {
            wrong.push(format!("{says} : {}", text_of(&second)));
        }
    }
    shop.close().await;
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Code reads rows as they are stored, without the hooks of their table. Who asks the same from outside is answered with what
/// the hooks leave, and the code is not.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_code_read_without_the_hooks_of_a_table_is_given_to_no_caller() {
    const PORT: &str = "47958";
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    if !crate::testing::has_node() {
        return;
    }
    let settings = [("AM_SANDBOX_HOST", "local"), ("am__port", PORT)];
    let Some(shop) = Shop::open_with("kept_for_code", Keeping::EachTable, &settings).await else { return };
    let hides =
        "async function main(g) { for (const row of g.res.output) row.name = 'hidden'; }\nmodule.exports = main;\n";
    let hooks = doc! {
        "user": shop.account, "active": true, "instanceName": "mongo", "databaseName": shop.rows.name(),
        "collectionName": "orders", "preHooks": [], "postHooks": [{ "name": "hides", "isActive": true, "hookCodeJS": hides }],
    };
    shop.store(collection::COLLECTION_HOOKS, vec![hooks]).await;
    let database = shop.rows.name().to_owned();
    let asks = format!(
        "return await g.sys.db.gen.queryGen({{ instance: 'mongo', database: '{database}', collection: 'orders', find: {{}}, sort: {{ _id: 1 }} }});"
    );
    shop.custom_api("names", &asks).await;
    let from_outside = async || {
        let body = bson!({ "find": {}, "sort": { "_id": 1 } });
        text_of(&shop.answered(plain(K::Query), Document::new(), body, Document::new()).await)
    };
    let of_code = async || text_of(&shop.custom_answered("/names").await);
    for code_first in [true, false] {
        shop.forget().await;
        // (Each is asked twice : the second time it is the kept answer.)
        for asks_code in [code_first, !code_first, code_first, !code_first] {
            let said = if asks_code { of_code().await } else { from_outside().await };
            assert_eq!(said.contains("hidden"), !asks_code, "code {asks_code}, code first {code_first} : {said}");
            assert_eq!(said.contains("first"), asks_code, "code {asks_code}, code first {code_first} : {said}");
        }
    }
    close(shop, PORT).await;
}

/// The database of a table can not be used, and code answers that something it needs is not there : who asks once it can be is
/// answered with the rows. A mistake of the caller is kept.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_failure_of_the_moment_is_no_answer_for_the_next_one_who_asks() {
    const PORT: &str = "47959";
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Ok(server) = std::env::var("AM_TEST_MONGODB") else { return };
    let settings = [("AM_SANDBOX_HOST", "local"), ("am__port", PORT)];
    let Some(shop) = Shop::open_with("kept_failure", Keeping::EachTable, &settings).await else { return };
    let ask = async || {
        let answer = shop.answered(plain(K::GetAll), doc! { "sort": "_id" }, Bson::Undefined, Document::new()).await;
        (answer.status, text_of(&answer))
    };
    // (Its database does not let the account in.)
    shop.reach_by(&server.replacen("mongodb://", "mongodb://nobody:wrong@", 1)).await;
    let (status, said) = ask().await;
    assert!(status >= 500, "{status} {said}");
    shop.reach_by(&server).await;
    let (status, said) = ask().await;
    assert_eq!(status, 200, "{said}");
    assert!(said.contains("first"), "{said}");

    if crate::testing::has_node() {
        // The first order names the status.
        let names = format!(
            "const rows = await g.sys.db.gen.getAllGen({{ instance: 'mongo', database: '{}', collection: 'orders' }}); g.res.statusCode = Number(rows.find((row) => row._id === 1).name); return process.hrtime.bigint().toString();",
            shop.rows.name()
        );
        shop.custom_api("status", &names).await;
        for (status, is_kept) in [(503, false), (500, false), (429, false), (408, false), (200, true), (404, true)] {
            shop.forget().await;
            shop.rename_unseen("orders", 1, &status.to_string()).await;
            let first = shop.custom_answered("/status").await;
            assert_eq!(first.status, status, "{}", text_of(&first));
            let second = shop.custom_answered("/status").await;
            assert_eq!(text_of(&first) == text_of(&second), is_kept, "{status} : {}", text_of(&second));
        }
    }
    close(shop, PORT).await;
}

/// An answer which is given again has the status and the headers its code gave it. A cookie was for the one who asked first.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_kept_answer_has_the_headers_its_code_gave_it() {
    const PORT: &str = "47960";
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    if !crate::testing::has_node() {
        return;
    }
    let settings = [("AM_SANDBOX_HOST", "local"), ("am__port", PORT)];
    let Some(shop) = Shop::open_with("kept_headers", Keeping::EachTable, &settings).await else { return };
    let sets = "g.res.statusCode = 203; g.res.headers = { 'content-type': 'text/csv', 'X-Rows': '3', 'cache-control': 'max-age=5', 'Set-Cookie': 'who=first' }; return `made,${process.hrtime.bigint()}`;";
    shop.custom_api("report", sets).await;
    let first = shop.custom_answered("/report").await;
    let second = shop.custom_answered("/report").await;
    assert_eq!(text_of(&second), text_of(&first), "it is kept");
    assert_eq!((first.status, second.status), (203, 203));
    let named = |answer: &Answer, name: &str| {
        let more = answer.more.iter().map(|(name, value)| (name.as_str(), value.as_str()));
        let mut all = answer.headers.iter().map(|(name, value)| (*name, value.as_str())).chain(more);
        all.find(|(is, _)| is.eq_ignore_ascii_case(name)).map(|(_, value)| value.to_owned())
    };
    for name in ["content-type", "x-rows", "cache-control"] {
        assert!(named(&first, name).is_some(), "{name} : {first:?}");
        assert_eq!(named(&second, name), named(&first, name), "{name}");
    }
    assert_eq!(named(&first, "set-cookie").as_deref(), Some("who=first"));
    assert_eq!(named(&second, "set-cookie"), None, "{second:?}");
    close(shop, PORT).await;
}

async fn close(shop: Shop, port: &str) {
    shop.app.sandboxes.shutdown().await;
    shop.close().await;
    for folder in [format!("sandboxes-{port}"), format!("server-{port}")] {
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join("api-maker").join(folder));
    }
}
