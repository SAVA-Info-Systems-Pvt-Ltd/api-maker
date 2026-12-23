//! Kept answers and what an account defines : whoever saves a schema, a hook, a setting, a group, a class, an event, a secret,
//! a custom API or an instance, as the panel saves it, is answered with the new one from then on
//! ([`crate::sites::definitions`]).
//!
//! The tests need a MongoDB and a Redis (`AM_TEST_MONGODB`, `AM_TEST_REDIS`), and Node.js where code of an account runs.

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use bson::oid::ObjectId;
use bson::{Bson, Document, bson, doc};

use super::kept_deep_tests::{Keeping, Shop, plain, schema};
use crate::app::collection;
use crate::cache::ONCE_MORE_AFTER;
use crate::consts::{InstanceApi, InstanceApiKind as K, header, path, text};
use crate::request::ApiRequest;
use crate::sites::generic::{self, Call, Operation};
use crate::sites::models::Model;
use crate::system::SystemApi;

/// What a save changes for whoever asks the same again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shows {
    /// The answer is made with it.
    ItsWords,
    /// Nothing of the answer : the rows are other ones since, which nobody told API Maker.
    OtherRows,
    /// Nothing : the answer is given again.
    Nothing,
}

/// TypeScript of an account which exports a value.
fn exports(value: Document) -> String {
    format!("module.exports = {};\n", am_value::json::to_string(&Bson::Document(value)))
}

/// The code of a hook, as somebody writes it.
fn hook(statements: &str) -> Bson {
    let code = format!(
        "import * as T from 'types';\n\nasync function main(g: T.IAMGlobal) {{\n    {statements}\n}}\nmodule.exports = main;\n"
    );
    bson!({ "_id": ObjectId::new().to_hex(), "name": "of the test", "hookCode": code, "isActive": true })
}

/// A hook after which every row says a word.
fn says(word: &str) -> Bson {
    hook(&format!("for (const row of g.res.output as any[]) row.said = '{word}';"))
}

impl Shop {
    /// Saves a document of the account the way the panel does, and gives its id.
    async fn save(&self, model: Model, operation: Operation, id: Option<&str>, body: Document) -> String {
        let mut call = Call::new(model, operation);
        call.id = id.map(str::to_owned);
        // (The channel of the panel is encrypted as a whole.)
        call.secure = true;
        if operation != Operation::Remove {
            let mut body = body;
            if model != Model::Users {
                body.insert("user", self.account.to_hex());
            }
            call.body = Bson::Document(body);
        }
        let answer = generic::run(&self.app, &mut call).await;
        assert_eq!(answer.get("success"), Some(&Bson::Boolean(true)), "{model:?} {operation:?} : {answer}");
        let made = answer.get_document("data").ok().and_then(|made| made.get("_id")).map(am_value::js::value::to_text);
        made.or_else(|| id.map(str::to_owned)).unwrap_or_default()
    }

    /// The id of the one document of a collection which is so.
    async fn id_in(&self, collection: &str, mut filter: Document) -> String {
        filter.insert("user", self.account);
        let stored = self.app.meta.database().collection::<Document>(collection);
        let found = stored.find_one(filter.clone()).await.expect("read").unwrap_or_else(|| panic!("{filter}"));
        found.get_object_id("_id").expect("an id").to_hex()
    }

    fn of_table(&self, table: &str) -> Document {
        doc! { "instanceName": "mongo", "databaseName": self.rows.name(), "collectionName": table }
    }

    /// The orders with the names of their customers, and the cities of these when they are asked for.
    async fn orders_with(&self, deep: Bson, headers: Document) -> String {
        let body = bson!({ "deep": [deep], "sort": { "_id": 1 } });
        let names = ("mongo", self.rows.name(), "orders");
        self.call_of(names, schema(K::Query), Document::new(), body, headers).await
    }

    async fn orders_and_customers(&self) -> String {
        self.orders_with("customer_id".into(), Document::new()).await
    }

    pub(crate) async fn orders_to_cities(&self) -> String {
        self.orders_with(bson!({ "s_key": "customer_id", "deep": ["city_id"] }), Document::new()).await
    }

    /// Asks a question whose answer is kept, saves something, and asks again. What was wrong of it. (The answer names the
    /// first order.)
    async fn wrong_after(
        &self,
        what: &str,
        shows: Shows,
        ask: impl AsyncFn() -> String,
        save: impl AsyncFnOnce(),
    ) -> Vec<String> {
        let mut wrong = Vec::new();
        self.fill("orders").await;
        self.forget().await;
        let first = ask().await;
        // What nobody tells API Maker is not seen.
        self.rename_unseen("orders", 1, "unseen").await;
        if ask().await != first {
            wrong.push(format!("{what} : not kept"));
        }
        if shows == Shows::ItsWords {
            self.fill("orders").await;
        }
        save().await;
        let next = ask().await;
        self.forget().await;
        let truth = ask().await;
        if truth == first {
            wrong.push(format!("{what} : shows nowhere : {first}"));
        }
        if next != *(if shows == Shows::Nothing { &first } else { &truth }) {
            wrong.push(format!("{what} : {next}, not {truth}, first {first}"));
        }
        self.fill("orders").await;
        wrong
    }

    /// The schema of a table is saved with a column which refers to another table, or to none.
    async fn refer(&self, table: &str, column: &str, to: &str) {
        let id = self.id_in(collection::SCHEMAS, doc! { "collectionName": table }).await;
        let mut schema = doc! { "_id": { "__type": "number", "isPrimaryKey": true }, "name": { "__type": "string" } };
        schema.insert(column, doc! { "__type": "number", "collection": to });
        let mut body = self.of_table(table);
        body.insert("propertiesCode", exports(doc! { "name": format!("db_{table}"), "schema": schema }));
        self.save(Model::Schemas, Operation::Change, Some(&id), body).await;
    }

    /// Calls a custom API of the account, by its path.
    async fn custom(&self, path: &str) -> String {
        let request = ApiRequest {
            method: "GET".to_owned(),
            url: format!("{}/shop{path}", path::CUSTOM_API),
            params: doc! { "apiPath": "shop", "tail": path },
            request_id: uuid::Uuid::new_v4().to_string(),
            ..ApiRequest::default()
        };
        match Box::pin(crate::custom::call(&self.app, request)).await.expect("an answer") {
            crate::instance::Given::Envelope(envelope) => {
                assert_eq!(envelope.get("success"), Some(&Bson::Boolean(true)), "{envelope}");
                am_value::json::to_string(envelope.get("data").unwrap_or(&Bson::Null))
            }
            other => panic!("{other:?}"),
        }
    }
}

/// A custom API whose answers are kept, as the panel saves one. It answers the names of the orders, and what its statements
/// say.
fn custom_api(name: &str, of: &[String], database: &str, statements: &str) -> Document {
    let info = doc! {
        "name": name, "path": format!("/{name}"), "requestMethod": "GET", "enableCaching": true, "apiAccessType": "IS_PUBLIC",
        "resetCacheOnModificationOf": of,
    };
    let code = format!(
        "async function main(g) {{\n    const orders = await g.sys.db.gen.queryGen({{ instance: 'mongo', database: '{database}', collection: 'orders', find: {{}}, sort: {{ _id: 1 }}, skipHookRunning: false }});\n    {statements}\n}}\nmodule.exports = main;\n"
    );
    // (Without versions its code is the one it was made with.)
    doc! { "name": name, "active": true, "functionBasicInfo": exports(info), "functionCode": code, "versions": [] }
}

/// A shop whose orders are kept, and no other table, on a machine which runs code in processes. `None` without what the tests
/// need.
async fn shop_of(name: &str, port: &str) -> Option<Shop> {
    if !crate::testing::has_node() {
        return None;
    }
    let settings = [("AM_SANDBOX_HOST", "local"), ("am__port", port)];
    Shop::open_with(name, Keeping::OnlyThe("orders"), &settings).await
}

async fn close(shop: Shop, port: &str) {
    shop.app.sandboxes.shutdown().await;
    shop.close().await;
    for folder in [format!("sandboxes-{port}"), format!("server-{port}")] {
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join("api-maker").join(folder));
    }
}

/// The schema of a table and the one of a table its rows refer to, and the hooks which can be put before and after an API of a
/// table : made, changed and removed.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_answer_is_made_anew_once_a_schema_or_a_hook_it_is_made_with_changes() {
    const PORT: &str = "47951";
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Some(shop) = shop_of("kept_definitions", PORT).await else { return };
    let mut wrong = Vec::new();

    let of_orders = async || shop.refer("orders", "customer_id", "cities").await;
    wrong.extend(
        shop.wrong_after(
            "the schema of a table",
            Shows::ItsWords,
            async || shop.orders_and_customers().await,
            of_orders,
        )
        .await,
    );
    shop.refer("orders", "customer_id", "customers").await;
    let of_customers = async || shop.refer("customers", "city_id", "countries").await;
    wrong.extend(
        shop.wrong_after(
            "the schema of a table its rows refer to",
            Shows::ItsWords,
            async || shop.orders_to_cities().await,
            of_customers,
        )
        .await,
    );
    shop.refer("customers", "city_id", "cities").await;
    let of_notes = async || shop.refer("notes", "name", "").await;
    wrong.extend(
        shop.wrong_after(
            "the schema of another table",
            Shows::Nothing,
            async || shop.orders_to_cities().await,
            of_notes,
        )
        .await,
    );

    let of = |table: &str, api: Option<InstanceApi>| {
        let mut of = shop.of_table(table);
        if let Some(api) = api {
            of.insert("apiId", api.id());
        }
        of
    };
    let database = || doc! { "instanceName": "mongo", "databaseName": shop.rows.name() };
    let levels = [
        ("the hooks of a table", Model::CollectionHooks, of("orders", None), Shows::ItsWords),
        ("the hooks of a database", Model::DatabaseHooks, database(), Shows::ItsWords),
        ("the hooks of an instance", Model::InstanceHooks, doc! { "instanceName": "mongo" }, Shows::ItsWords),
        ("the hooks of an API", Model::InstanceApiHooks, of("orders", Some(schema(K::Query))), Shows::ItsWords),
        ("the hooks of another table", Model::CollectionHooks, of("notes", None), Shows::Nothing),
        ("the hooks of another API", Model::InstanceApiHooks, of("notes", Some(schema(K::Query))), Shows::Nothing),
    ];
    for (level, model, place, shows) in levels {
        let with = |word: &str| {
            let mut body = place.clone();
            body.extend(doc! { "active": true, "preHooks": [], "postHooks": [says(word)] });
            body
        };
        let ask = async || shop.orders_and_customers().await;
        let made = std::cell::RefCell::new(String::new());
        let make = async || {
            let id = shop.save(model, Operation::Create, None, with("one")).await;
            made.replace(id);
        };
        wrong.extend(shop.wrong_after(&format!("{level}, made"), shows, ask, make).await);
        let id = made.take();
        let change = async || drop(shop.save(model, Operation::Change, Some(&id), with("two")).await);
        wrong.extend(shop.wrong_after(&format!("{level}, changed"), shows, ask, change).await);
        let remove = async || drop(shop.save(model, Operation::Remove, Some(&id), Document::new()).await);
        wrong.extend(shop.wrong_after(&format!("{level}, removed"), shows, ask, remove).await);
    }
    close(shop, PORT).await;
    assert!(wrong.is_empty(), "{} : {wrong:#?}", wrong.len());
}

/// What the code of a hook or of a custom API is made of which nobody reads before it runs : a class, the listeners of an
/// event. And the ones of a custom API itself and of the tables its settings name.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_answer_is_made_anew_once_what_its_code_shares_changes() {
    const PORT: &str = "47952";
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Some(shop) = shop_of("kept_shared_code", PORT).await else { return };
    let mut wrong = Vec::new();
    let database = shop.rows.name().to_owned();
    let class = |word: &str| {
        doc! {
            "name": "Words", "folderPath": "utils/", "active": true, "versions": [],
            "utilityClassCode": format!("class Words {{\n    word() {{\n        return '{word}';\n    }}\n}}\nexport = new Words();\n"),
        }
    };
    let event = |word: &str| {
        let code = format!("async function main(g) {{ return '{word}'; }}\nmodule.exports = main;\n");
        let listener = doc! { "_id": ObjectId::new().to_hex(), "name": "says", "apiCodeStr": code, "isActive": true };
        doc! { "name": "noted", "active": true, "eventListeners": [listener] }
    };
    let class_id = shop.save(Model::UtilityClasses, Operation::Create, None, class("one")).await;
    let event_id = shop.save(Model::AmEvents, Operation::Create, None, event("one")).await;

    let sources = [
        ("a class", "require('utils/Words').word()"),
        ("an event", "(await g.sys.system.emitEvent('noted', {})).outputArr[0].output"),
    ];
    let mut hooks = String::new();
    for (n, (says, found)) in sources.into_iter().enumerate() {
        // The hook of a table, and a custom API which names no table.
        let mut body = shop.of_table("orders");
        let statements = format!("const word = {found}; for (const row of g.res.output as any[]) row.said = word;");
        body.extend(doc! { "active": true, "preHooks": [], "postHooks": [hook(&statements)] });
        let operation = if hooks.is_empty() { Operation::Create } else { Operation::Change };
        hooks = shop.save(Model::CollectionHooks, operation, Some(&*hooks).filter(|id| !id.is_empty()), body).await;
        let name = format!("says-{n}");
        let api = custom_api(&name, &[], &database, &format!("return [orders[0].name, {found}];"));
        shop.save(Model::CustomApis, Operation::Create, None, api).await;
        for (of, word) in [("a hook", "two"), ("a custom API", "three")] {
            let ask = async || match of {
                "a hook" => shop.orders_and_customers().await,
                _ => shop.custom(&format!("/{name}")).await,
            };
            let save = async || {
                let (model, id, body) = match n {
                    0 => (Model::UtilityClasses, &class_id, class(word)),
                    _ => (Model::AmEvents, &event_id, event(word)),
                };
                shop.save(model, Operation::Change, Some(id), body).await;
            };
            wrong.extend(shop.wrong_after(&format!("{says} the code of {of} uses"), Shows::ItsWords, ask, save).await);
        }
    }
    shop.save(Model::CollectionHooks, Operation::Remove, Some(&hooks), Document::new()).await;

    // A custom API, and the tables it names.
    let of_orders = [format!("DB:mongo:{database}:orders")];
    let report = |word: &str| custom_api("report", &of_orders, &database, &format!("return [orders, '{word}'];"));
    let id = shop.save(Model::CustomApis, Operation::Create, None, report("one")).await;
    let ask = async || shop.custom("/report").await;
    let change = async || drop(shop.save(Model::CustomApis, Operation::Change, Some(&id), report("two")).await);
    wrong.extend(shop.wrong_after("a custom API", Shows::ItsWords, ask, change).await);
    let hooked = async || {
        let mut body = shop.of_table("orders");
        body.extend(doc! { "active": true, "preHooks": [], "postHooks": [says("one")] });
        shop.save(Model::CollectionHooks, Operation::Create, None, body).await;
    };
    wrong.extend(shop.wrong_after("the hooks of a table it names", Shows::ItsWords, ask, hooked).await);
    // A hook for the callers of a group is one for everybody once there is no such group.
    let guests = shop.save(Model::Groups, Operation::Create, None, doc! { "name": "guests", "active": true }).await;
    let hooks = shop.id_in(collection::COLLECTION_HOOKS, doc! { "collectionName": "orders" }).await;
    let Bson::Document(mut of_guests) = says("guest") else { panic!("a hook") };
    of_guests.insert("groupNames", vec!["guests"]);
    let mut body = shop.of_table("orders");
    body.extend(doc! { "active": true, "preHooks": [], "postHooks": [of_guests] });
    shop.save(Model::CollectionHooks, Operation::Change, Some(&hooks), body).await;
    let removed = async || drop(shop.save(Model::Groups, Operation::Remove, Some(&guests), Document::new()).await);
    let what = "the group the hooks of a table it names run for";
    wrong.extend(shop.wrong_after(what, Shows::ItsWords, ask, removed).await);
    let other = custom_api("other", &[], &database, "return [orders[0].name, 'other'];");
    let another = async || drop(shop.save(Model::CustomApis, Operation::Create, None, other).await);
    wrong.extend(shop.wrong_after("another custom API", Shows::Nothing, ask, another).await);
    close(shop, PORT).await;
    assert!(wrong.is_empty(), "{} : {wrong:#?}", wrong.len());
}

/// A secret code reads. (Its save drops every answer there is, of every test : nothing here counts on one which stays.)
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_answer_is_made_anew_once_a_secret_its_code_reads_changes() {
    const PORT: &str = "47956";
    let Some(shop) = shop_of("kept_secret", PORT).await else { return };
    let secret = |word: &str, is_default: bool| {
        let name = if is_default { "Default" } else { "Other" };
        let keys = exports(doc! { "app": { "word": word } });
        doc! { "name": name, "isDefault": is_default, "active": true, "keysCode": keys }
    };
    let id = shop.save(Model::Secrets, Operation::Create, None, secret("one", true)).await;
    let other = shop.save(Model::Secrets, Operation::Create, None, secret("one", false)).await;
    let mut body = shop.of_table("orders");
    let reads = "const { getSecret } = g.sys.system; const words = [await getSecret('app.word'), await getSecret('app.word', 'Other')];";
    let statements = format!("{reads} for (const row of g.res.output as any[]) row.said = words.join(' ');");
    body.extend(doc! { "active": true, "preHooks": [], "postHooks": [hook(&statements)] });
    shop.save(Model::CollectionHooks, Operation::Create, None, body).await;
    let api = custom_api("says", &[], shop.rows.name(), &format!("{reads} return [orders[0].name, words.join(' ')];"));
    shop.save(Model::CustomApis, Operation::Create, None, api).await;
    for (id, is_default, word, expected) in [(&id, true, "two", "two one"), (&other, false, "three", "two three")] {
        shop.orders_and_customers().await;
        shop.custom("/says").await;
        shop.save(Model::Secrets, Operation::Change, Some(id), secret(word, is_default)).await;
        for answer in [shop.orders_and_customers().await, shop.custom("/says").await] {
            assert!(answer.contains(expected), "{expected} : {answer}");
        }
    }
    close(shop, PORT).await;
}

/// Settings which say that answers are kept, saved without it and with it again : what was kept before is not given once
/// they say it again. An instance which is saved, and one which takes the name of another : it can have other rows. The hooks
/// of a system API and what data are checked with. The name a database has for the code of an account.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_answer_is_none_once_settings_or_an_instance_are_saved() {
    const PORT: &str = "47953";
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Some(shop) = shop_of("kept_settings", PORT).await else { return };
    let mut wrong = Vec::new();
    let ask = async || shop.orders_and_customers().await;
    let stored = shop.id_in(collection::INSTANCE_API_SETTINGS, doc! { "collectionName": "orders" }).await;
    let settings = |table: &str, keeps: bool| {
        let mut body = shop.of_table(table);
        let of = if table == text::DATABASE_SETTINGS { table } else { text::COLLECTION_SETTINGS };
        let code = exports(doc! { "name": table, "enableCaching": keeps, "apiAccessType": "IS_PUBLIC" });
        body.extend(doc! { "apiId": of, "active": true, "instanceApiSettingCode": code });
        body
    };
    let off_and_on = async || {
        shop.save(Model::InstanceApiSettings, Operation::Change, Some(&stored), settings("orders", false)).await;
        // (Nobody keeps an answer of the table now.)
        assert!(ask().await.contains("unseen"));
        shop.save(Model::InstanceApiSettings, Operation::Change, Some(&stored), settings("orders", true)).await;
    };
    wrong.extend(shop.wrong_after("the settings of a table", Shows::OtherRows, ask, off_and_on).await);
    shop.save(Model::InstanceApiSettings, Operation::Remove, Some(&stored), Document::new()).await;
    let of_database = settings(text::DATABASE_SETTINGS, true);
    let stored = shop.save(Model::InstanceApiSettings, Operation::Create, None, of_database.clone()).await;
    let removed_and_made = async || {
        shop.save(Model::InstanceApiSettings, Operation::Remove, Some(&stored), Document::new()).await;
        shop.save(Model::InstanceApiSettings, Operation::Create, None, of_database).await;
    };
    wrong.extend(shop.wrong_after("the settings of a database", Shows::OtherRows, ask, removed_and_made).await);

    // An instance.
    let instance = shop.id_in(collection::INSTANCES, doc! { "name": "mongo" }).await;
    let stored = shop.app.meta.database().collection::<Document>(collection::INSTANCES);
    let said = stored.find_one(doc! { "name": "mongo", "user": shop.account }).await.expect("read").expect("there");
    let like_it = |name: &str| {
        let mut other = said.clone();
        ["_id", "user", "guid", "createdAt", "updatedAt", "__v"]
            .into_iter()
            .for_each(|field| drop(other.remove(field)));
        let more = doc! { "name": name, "guid": ObjectId::new().to_hex(), "maxPoolConnections": 10, "connectionString": "mongo" };
        other.extend(more);
        other
    };
    let server = std::env::var("AM_TEST_MONGODB").expect("a shop has one");
    let keys = am_value::json::to_string(&Bson::Document(doc! { "mongo": server }));
    let keys = am_crypto::fixed_iv::encrypt(&keys, crate::testing::DB_KEY).expect("a key of the right length");
    let secret = doc! { "user": shop.account, "name": "Default", "isDefault": true, "active": true, "keys": keys };
    shop.store(collection::SECRETS, vec![secret]).await;
    let ask = async || shop.call("orders", plain(K::Query), Document::new(), bson!({ "sort": { "_id": 1 } })).await;
    let saved = async || drop(shop.save(Model::Instances, Operation::Change, Some(&instance), like_it("mongo")).await);
    wrong.extend(shop.wrong_after("an instance", Shows::OtherRows, ask, saved).await);
    let taken = async || {
        shop.save(Model::Instances, Operation::Change, Some(&instance), like_it("older")).await;
        shop.save(Model::Instances, Operation::Create, None, like_it("mongo")).await;
        // (The settings of the instance took its new name with it.)
        let body = settings(text::DATABASE_SETTINGS, true);
        shop.save(Model::InstanceApiSettings, Operation::Create, None, body).await;
    };
    wrong.extend(shop.wrong_after("an instance which took the name of another", Shows::OtherRows, ask, taken).await);

    // A system API : its hooks, and the schema it checks data with.
    let (query, valid) = (SystemApi::ExecutePlainQuery, SystemApi::IsValidDataForTable);
    shop.keep_system(&[query, valid]).await;
    let database = shop.rows.name();
    let question =
        || bson!({ "instance": "mongo", "database": database, "query": { "distinct": "orders", "key": "name" } });
    let ask = async || {
        let answer = shop.system(query, question()).await;
        // (When it was made is part of what MongoDB says.)
        answer.split("\"ok\"").next().unwrap_or_default().to_owned()
    };
    // (Until the server has read what the database does by itself, an answer of a statement goes with every write.)
    let begun = Instant::now();
    loop {
        let first = ask().await;
        shop.rename_unseen("orders", 1, "unseen").await;
        shop.write("notes", plain(K::UpdateById)).await;
        let next = ask().await;
        shop.fill("orders").await;
        shop.forget().await;
        if next == first {
            break;
        }
        assert!(begun.elapsed() < Duration::from_secs(20), "never kept");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let hooks = |word: &str| {
        let statements = format!("(g.res.output as any).values.push('{word}');");
        doc! { "apiId": query.id(), "active": true, "preHooks": [], "postHooks": [hook(&statements)] }
    };
    let made = std::cell::RefCell::new(String::new());
    let make = async || {
        made.replace(shop.save(Model::SystemApiHooks, Operation::Create, None, hooks("one")).await);
    };
    wrong.extend(shop.wrong_after("the hooks of a system API, made", Shows::ItsWords, ask, make).await);
    let id = made.take();
    let change = async || drop(shop.save(Model::SystemApiHooks, Operation::Change, Some(&id), hooks("two")).await);
    wrong.extend(shop.wrong_after("the hooks of a system API, changed", Shows::ItsWords, ask, change).await);

    close(shop, PORT).await;
    assert!(wrong.is_empty(), "{} : {wrong:#?}", wrong.len());
}

/// What nobody is given any more leaves Redis with the save it ended by : the answers of a table, of every table of a database,
/// of an instance. The other ones stay.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn answers_nobody_is_given_any_more_leave_redis_with_the_save() {
    const TABLES: [&str; 2] = ["orders", "notes"];
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Some(shop) = Shop::open_with("kept_swept", Keeping::TheDatabase, &[]).await else { return };
    let account = shop.account.to_hex();
    let in_redis = async || {
        let keys = shop.app.answers.listed(&format!("AM:temp:user:{account}:*")).await.expect("Redis");
        TABLES.map(|table| keys.iter().any(|key| key.contains(&format!(":{table}:"))))
    };
    let of = |database: &str| doc! { "instanceName": "mongo", "databaseName": database };
    let real = shop.rows.name();
    let saves = [
        ("a table", real, Model::CollectionHooks, shop.of_table("notes"), [true, false]),
        ("a database", real, Model::DatabaseHooks, of(real), [false, false]),
        ("an instance", real, Model::InstanceHooks, doc! { "instanceName": "mongo" }, [false, false]),
        ("another database", real, Model::DatabaseHooks, of("another"), [true, true]),
    ];
    for (what, database, model, place, stays) in saves {
        for table in TABLES {
            let names = ("mongo", database, table);
            shop.call_of(names, plain(K::Query), Document::new(), bson!({ "find": {} }), Document::new()).await;
        }
        assert_eq!(in_redis().await, [true, true], "{what} : kept");
        let mut hooks = place;
        hooks.extend(doc! { "active": true, "preHooks": [], "postHooks": [] });
        shop.save(model, Operation::Create, None, hooks).await;
        assert_eq!(in_redis().await, stays, "{what} : what stays");
    }
    shop.close().await;
}

/// The rights a group gives an API user of the columns of a table, and whom its groups are.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_answer_is_made_anew_once_the_rights_of_who_asks_change() {
    const PORT: &str = "47954";
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Some(shop) = shop_of("kept_rights", PORT).await else { return };
    let mut wrong = Vec::new();
    let database = shop.rows.name();
    // The APIs of the table are the ones of its API users.
    let settings = shop.app.meta.database().collection::<Document>(collection::INSTANCE_API_SETTINGS);
    let to = doc! { "$set": { "apiAccessType": "TOKEN_ACCESS" } };
    settings.update_one(doc! { "user": shop.account, "collectionName": "orders" }, to).await.expect("saved");
    shop.app.meta.cache().invalidate(collection::INSTANCE_API_SETTINGS);
    let id = format!("mongo:{database}:orders");
    let group = |name: &str, columns: Option<Document>| {
        let mut group = doc! {
            "name": name, "active": true, "apisRegex": { "allInstanceApis": true },
            "queryParams": {
                "instanceNames": ["mongo"], "databaseNames": [format!("mongo:{database}")], "collectionNames": [&id],
            },
        };
        if let Some(columns) = columns {
            group.insert("fields", doc! { "mongo": { database: { "orders": columns } } });
        }
        group
    };
    let of_all = || doc! { "allowRead": true, "allowWrite": true };
    let reads = |name: bool| Some(doc! { "_id": of_all(), "name": { "allowRead": name, "allowWrite": true } });
    let staff = shop.save(Model::Groups, Operation::Create, None, group("staff", reads(true))).await;
    shop.save(Model::Groups, Operation::Create, None, group("others", reads(false))).await;
    let user = doc! {
        "_id": ObjectId::new(), "user": shop.account, "guid": "of-the-test", "username": "asha", "name": "Asha", "active": true,
        "groupNames": ["staff"], "apiUserPasswordChangedAt": bson::DateTime::from_millis(1_791_080_503_959),
    };
    let user_id = user.get_object_id("_id").expect("an id").to_hex();
    shop.store(collection::API_USERS, vec![user]).await;
    let signed = {
        let secret = crate::instance::access::jwt_secret(&shop.app).await.ok().flatten().expect("a secret");
        let claims = serde_json::json!({
            "guid": "of-the-test", "username": "asha", "user": shop.account.to_hex(),
            "apiUserPasswordChangedAt": "2026-10-04T02:21:43.959Z",
        });
        let serde_json::Value::Object(claims) = claims else { panic!("claims") };
        let now = bson::DateTime::now().timestamp_millis() / 1000;
        let options = crate::sites::users::sign_options(&shop.app, 3600.0);
        am_crypto::jwt::sign(&claims, secret.as_bytes(), &options, now).expect("signed")
    };
    let headers = || doc! { header::AUTHORIZATION_AM: &signed };
    let ask = async || shop.orders_with("customer_id".into(), headers()).await;
    let named = async || {
        shop.save(Model::ApiUsers, Operation::Change, Some(&user_id), doc! { "name": "Asha Rao" }).await;
    };
    wrong.extend(shop.wrong_after("the name of who asks, which no code sees", Shows::Nothing, ask, named).await);
    let hidden =
        async || drop(shop.save(Model::Groups, Operation::Change, Some(&staff), group("staff", reads(false))).await);
    wrong.extend(shop.wrong_after("a column taken from a group", Shows::ItsWords, ask, hidden).await);
    let shown =
        async || drop(shop.save(Model::Groups, Operation::Change, Some(&staff), group("staff", reads(true))).await);
    wrong.extend(shop.wrong_after("a column given to a group", Shows::ItsWords, ask, shown).await);
    let others = async || {
        let body = doc! { "groupNames": ["staff", "others"] };
        shop.save(Model::ApiUsers, Operation::Change, Some(&user_id), body).await;
    };
    wrong.extend(shop.wrong_after("a group more", Shows::ItsWords, ask, others).await);

    close(shop, PORT).await;
    assert!(wrong.is_empty(), "{} : {wrong:#?}", wrong.len());
}

/// Another server knows a changed definition a moment later : the answer it kept in between with the old one is not given for
/// long.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_another_server_kept_with_an_old_definition_goes_soon() {
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let settings = [("am__port", "47955")];
    let Some(shop) = Shop::open_with("kept_other_server", Keeping::OnlyThe("orders"), &settings).await else { return };
    let (other, _root) = crate::testing::another_server(&shop.app, &[("uniqueServerId", "other")]).await;
    other.answers.every_write_tells();
    let other = shop.on(other);
    let ask = async |shop: &Shop| shop.orders_to_cities().await;
    let first = ask(&other).await;
    assert_eq!(ask(&shop).await, first);
    shop.refer("customers", "city_id", "countries").await;
    // The other server reads the schemas it read before.
    let old = ask(&other).await;
    assert_eq!(old, first, "it knows nothing yet");
    assert_eq!(ask(&shop).await, old, "and what it kept is given");
    other.app.meta.cache().invalidate(collection::SCHEMAS);
    let begun = Instant::now();
    tokio::time::sleep(ONCE_MORE_AFTER).await;
    let mut answers = BTreeSet::from([old.clone()]);
    while begun.elapsed() < ONCE_MORE_AFTER * 2 && answers.contains(&old) {
        tokio::time::sleep(Duration::from_millis(50)).await;
        answers = BTreeSet::from([ask(&shop).await, ask(&other).await]);
    }
    shop.forget().await;
    assert_eq!(answers, BTreeSet::from([ask(&shop).await]), "after {:?}", begun.elapsed());
    drop(other);
    shop.close().await;
}
