//! Whose panel it is. The admin panel of an account may do with the APIs of the account what nobody from outside may : it calls
//! the closed ones, and is told what their code logged. A person of the panel of another account of the installation is a caller
//! like any here, and so is a developer, who has an account of its own.
//!
//! And whose APIs code calls : the ones of its own account, whatever it, or a hook before it, wrote into `g.req.params`.
//!
//! The tests need a MongoDB, a Redis and Node.js (`AM_TEST_MONGODB`, `AM_TEST_REDIS`).

use bson::oid::ObjectId;
use bson::{Bson, Document, bson, doc};

use super::Handled;
use super::kept_callers_tests::{close, shop_with};
use super::kept_deep_tests::{Shop, plain, schema};
use crate::app::collection;
use crate::consts::{InstanceApi, InstanceApiKind as K, header, path, text};
use crate::request::ApiRequest;
use crate::response::Answer;
use crate::system::SystemApi;

const OF_THE_PROCESS: &str = "abcd_6666666666";

/// Who calls the APIs of the shop.
#[derive(Debug, Clone)]
struct Caller {
    says: &'static str,
    /// What it sends in the header `authorization`. Empty : nothing.
    authorization: String,
    /// Whether it is the panel of the shop.
    is_panel: bool,
}

/// An API of the shop.
#[derive(Debug, Clone, Copy)]
enum Api {
    Table(&'static str, InstanceApi),
    System(SystemApi),
    /// By its path.
    Custom(&'static str),
}

/// What a call sends besides who it is.
#[derive(Debug, Clone, Default)]
struct Sends {
    headers: Document,
    /// It came inside the encrypted channel of the panel.
    secure: bool,
}

impl Shop {
    /// The people of the installation, and who else calls.
    async fn callers(&self) -> Vec<Caller> {
        let person = |api_path: &str, kind: &str| {
            doc! { "apiPath": api_path, "email": format!("{api_path}@kept.test"), "userType": kind, "active": true }
        };
        let mut developer = person("developer", "DEVELOPER");
        developer.insert("user", self.account);
        self.store(collection::USERS, vec![person("other", "ADMIN"), developer, person("root", "ROOT")]).await;
        let all = [
            ("anybody", String::new(), false),
            ("the panel of another account", self.token_of("other").await, false),
            ("the panel of a developer", self.token_of("developer").await, false),
            ("the panel of the account", self.token_of("shop").await, true),
            ("the panel of the root user", self.token_of("root").await, true),
            ("the token of the process", OF_THE_PROCESS.to_owned(), true),
        ];
        all.into_iter().map(|(says, authorization, is_panel)| Caller { says, authorization, is_panel }).collect()
    }

    /// Calls an API. Gives its answer, and the id of the request.
    async fn asked_by(&self, caller: &Caller, api: Api, sends: &Sends) -> (Answer, String) {
        let mut request = match api {
            Api::Table(table, api) => {
                let body = bson!({ "sort": { "_id": 1 } });
                Self::request(("mongo", self.rows.name(), table), api, Document::new(), body)
            }
            Api::System(api) => ApiRequest {
                method: "POST".to_owned(),
                url: format!("/api/system-api/shop{}", api.path()),
                params: doc! { "apiPath": "shop" },
                body: bson!({ "keys": ["nothing"] }),
                request_id: uuid::Uuid::new_v4().to_string(),
                ..ApiRequest::default()
            },
            Api::Custom(tail) => ApiRequest {
                method: "GET".to_owned(),
                url: format!("{}/shop{tail}", path::CUSTOM_API),
                params: doc! { "apiPath": "shop", "tail": tail },
                request_id: uuid::Uuid::new_v4().to_string(),
                ..ApiRequest::default()
            },
        };
        request.headers = sends.headers.clone();
        if !caller.authorization.is_empty() {
            request.headers.insert(header::AUTHORIZATION, &caller.authorization);
        }
        request.secure = sends.secure;
        let id = request.request_id.clone();
        let handled = match api {
            Api::Table(_, api) => Box::pin(super::handle(&self.app, request, api)).await,
            Api::System(api) => Box::pin(crate::system::handle(&self.app, request, api)).await,
            Api::Custom(_) => Box::pin(crate::custom::handle(&self.app, request)).await,
        };
        self.app.background.wait_for_all().await;
        match handled {
            Handled::Answer(answer) => (answer, id),
            other => panic!("{} {api:?} : {other:?}", caller.says),
        }
    }

    /// The settings of a table, of a system API and of a custom API of the shop : the same for all three. Gives the APIs.
    async fn with_settings(&self, name: &'static str, tail: &'static str, more: Document) -> [Api; 4] {
        let mut settings = doc! {
            "user": self.account, "active": true, "instanceName": "mongo", "databaseName": self.rows.name(),
            "collectionName": name, "apiId": text::COLLECTION_SETTINGS,
        };
        settings.extend(more.clone());
        let of_tables = self.app.meta.database().collection::<Document>(collection::INSTANCE_API_SETTINGS);
        of_tables.delete_many(doc! { "user": self.account, "collectionName": name }).await.expect("removed");
        self.store(collection::INSTANCE_API_SETTINGS, vec![settings]).await;

        let of_system = self.app.meta.database().collection::<Document>(collection::SYSTEM_API_SETTINGS);
        of_system.delete_many(doc! { "user": self.account }).await.expect("removed");
        let mut settings = doc! { "user": self.account, "active": true, "apiId": SystemApi::GetRedisKey.id() };
        settings.extend(more.clone());
        self.store(collection::SYSTEM_API_SETTINGS, vec![settings]).await;

        let source =
            "async function main(g) { g.logger.log('its code ran'); return 'of the shop'; }\nmodule.exports = main;\n";
        let mut custom_api = doc! {
            "user": self.account, "active": true, "name": tail, "path": tail, "requestMethod": "GET",
            "functionCode": source, "functionCodeJS": source,
        };
        custom_api.extend(more);
        self.store(collection::CUSTOM_APIS, vec![custom_api]).await;
        [
            Api::Table(name, schema(K::Query)),
            Api::Table(name, plain(K::Query)),
            Api::System(SystemApi::GetRedisKey),
            Api::Custom(tail),
        ]
    }

    /// Hooks which log something, before an API of the table and before the system API.
    async fn with_hooks(&self, table: &str) {
        let source = "async function main(g) { g.logger.log('its code ran'); }\nmodule.exports = main;\n";
        let hooks = |more: Document| {
            let mut hooks = doc! {
                "user": self.account, "active": true, "postHooks": [],
                "preHooks": [{ "name": "says", "isActive": true, "hookCode": source, "hookCodeJS": source }],
            };
            hooks.extend(more);
            hooks
        };
        let of_the_table = doc! { "instanceName": "mongo", "databaseName": self.rows.name(), "collectionName": table };
        self.store(collection::COLLECTION_HOOKS, vec![hooks(of_the_table)]).await;
        self.store(collection::SYSTEM_API_HOOKS, vec![hooks(doc! { "apiId": SystemApi::GetRedisKey.id() })]).await;
    }
}

fn text_of(answer: &Answer) -> String {
    String::from_utf8_lossy(&answer.body).into_owned()
}

/// Nobody from outside calls an API which is closed (`NO_ACCESS`), nor a system API nobody gave access to. The panel of the
/// account does.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_api_which_is_closed_is_open_to_the_panel_of_its_account_only() {
    const PORT: &str = "47995";
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Some(shop) = shop_with("panel_closed", PORT, &[("--ACCESS_TOKEN", OF_THE_PROCESS)]).await else { return };
    let closed = shop.with_settings("orders", "/closed", doc! { "apiAccessType": "NO_ACCESS" }).await;
    // An API which reads the header `authorization` itself : what it is sent there is no token of the panel.
    let own = doc! { "apiAccessType": "NO_ACCESS", "ownAuthorizationHeader": true };
    let reads_it = shop.with_settings("customers", "/own", own).await[3];
    let mut wrong = Vec::new();
    let mut callers = shop.callers().await;
    callers.push(Caller {
        says: "a header which is no token",
        authorization: "Bearer of-its-own".to_owned(),
        is_panel: false,
    });
    // The system API as it is without settings.
    let nobody_said = shop.app.meta.database().collection::<Document>(collection::SYSTEM_API_SETTINGS);
    nobody_said.delete_many(doc! { "user": shop.account }).await.expect("removed");
    shop.app.meta.cache().invalidate(collection::SYSTEM_API_SETTINGS);
    for caller in &callers {
        for api in closed.into_iter().chain([reads_it]) {
            let (answer, _) = shop.asked_by(caller, api, &Sends::default()).await;
            if answer.status != if caller.is_panel { 200 } else { 401 } {
                wrong.push(format!("{}, {api:?} : {} {}", caller.says, answer.status, text_of(&answer)));
            }
        }
    }
    // The rows of a closed table which are asked for together with the ones of an open table (`deep`).
    for caller in callers.iter().filter(|caller| caller.says != "a header which is no token") {
        for api in [schema(K::Query), plain(K::Query)] {
            let of_customers = bson!({
                "s_key": "_id", "t_instance": "mongo", "t_db": shop.rows.name(), "t_col": "customers", "t_key": "_id",
            });
            let body = bson!({ "sort": { "_id": 1 }, "deep": [of_customers] });
            let mut request = Shop::request(("mongo", shop.rows.name(), "cities"), api, Document::new(), body);
            if !caller.authorization.is_empty() {
                request.headers.insert(header::AUTHORIZATION, &caller.authorization);
            }
            let handled = Box::pin(super::handle(&shop.app, request, api)).await;
            let Handled::Answer(answer) = handled else { panic!("{} : {handled:?}", caller.says) };
            if text_of(&answer).contains("city_id") != caller.is_panel {
                wrong.push(format!("{}, rows with it, {api:?} : {}", caller.says, text_of(&answer)));
            }
        }
    }
    close(shop, PORT).await;
    assert!(wrong.is_empty(), "{} : {wrong:#?}", wrong.len());
}

/// An answer with rows of a closed table which was made for the panel is kept for the panel : nobody else is given it, and the panel is
/// not given what others were refused. What the panel wants to be made anew is made anew for everybody.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_the_panel_reads_of_a_closed_table_is_kept_for_nobody_else() {
    const PORT: &str = "48003";
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Some(shop) = shop_with("panel_kept", PORT, &[("--ACCESS_TOKEN", OF_THE_PROCESS)]).await else { return };
    shop.with_settings("customers", "/closed", doc! { "apiAccessType": "NO_ACCESS" }).await;
    let callers = shop.callers().await;
    let [anybody, panel] = ["anybody", "the panel of the account"]
        .map(|says| callers.iter().find(|caller| caller.says == says).expect("one who calls"));
    let of_customers = bson!({
        "s_key": "_id", "t_instance": "mongo", "t_db": shop.rows.name(), "t_col": "customers", "t_key": "_id",
    });
    let asks = async |caller: &Caller, api: InstanceApi, body: &Bson, anew: bool| {
        let mut request = Shop::request(("mongo", shop.rows.name(), "cities"), api, Document::new(), body.clone());
        if !caller.authorization.is_empty() {
            request.headers.insert(header::AUTHORIZATION, &caller.authorization);
        }
        if anew {
            request.headers.insert(header::CACHE_CONTROL, "reset_cache");
        }
        let handled = Box::pin(super::handle(&shop.app, request, api)).await;
        shop.app.background.wait_for_all().await;
        let Handled::Answer(answer) = handled else { panic!("{} : {handled:?}", caller.says) };
        text_of(&answer)
    };
    let mut wrong = Vec::new();
    for api in [schema(K::Query), plain(K::Query)] {
        for (at, callers) in [[panel, anybody], [anybody, panel]].into_iter().enumerate() {
            let body = bson!({ "sort": { "_id": 1 }, "deep": [of_customers.clone()], "limit": i32::try_from(at).expect("small") + 5 });
            for caller in callers.into_iter().chain(callers) {
                let said = asks(caller, api, &body, false).await;
                if said.contains("city_id") != caller.is_panel {
                    wrong.push(format!("{at}, {}, {api:?} : {said}", caller.says));
                }
            }
        }
        // (A row which changes behind the back of API Maker is not seen until somebody wants the answer made anew.)
        let body = bson!({ "sort": { "_id": 1 }, "deep": [of_customers.clone()], "limit": 9 });
        shop.rename_unseen("cities", 2, "second").await;
        for caller in [anybody, panel] {
            asks(caller, api, &body, false).await;
        }
        shop.rename_unseen("cities", 2, "renamed").await;
        for (caller, anew, is_new) in
            [(anybody, false, false), (panel, true, true), (anybody, false, true), (panel, false, true)]
        {
            let said = asks(caller, api, &body, anew).await;
            if said.contains("renamed") != is_new {
                wrong.push(format!("made anew {anew}, {}, {api:?} : {said}", caller.says));
            }
        }
    }
    close(shop, PORT).await;
    assert!(wrong.is_empty(), "{} : {wrong:#?}", wrong.len());
}

/// What the panel may do more than others with an API everybody may call : it may send what is not encrypted, and it is told of the
/// meta data and of the logs.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_panel_of_another_account_is_a_caller_like_any() {
    const PORT: &str = "47996";
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Some(shop) = shop_with("panel_like_any", PORT, &[("--ACCESS_TOKEN", OF_THE_PROCESS)]).await else { return };
    let callers = shop.callers().await;
    shop.with_hooks("orders").await;
    let mut wrong = Vec::new();
    let mut expect = |caller: &Caller, api: Api, what: &str, is: bool, should_be: bool| {
        if is != should_be {
            wrong.push(format!("{}, {api:?}, {what} : {is}", caller.says));
        }
    };

    // What is encrypted only.
    let encrypted = doc! { "apiAccessType": "IS_PUBLIC", "acceptOnlyEncryptedData": true };
    for api in shop.with_settings("orders", "/encrypted", encrypted).await {
        for caller in &callers {
            let (answer, _) = shop.asked_by(caller, api, &Sends::default()).await;
            expect(caller, api, "may send what is not encrypted", answer.status == 200, caller.is_panel);
        }
    }

    // What it is told.
    let open = doc! { "apiAccessType": "IS_PUBLIC" };
    for api in shop.with_settings("orders", "/open", open).await {
        for caller in &callers {
            let asks = Sends { headers: doc! { header::META: "true" }, secure: true };
            let (answer, id) = shop.asked_by(caller, api, &asks).await;
            let said = text_of(&answer);
            expect(caller, api, "is answered", answer.status == 200, true);
            let envelope: serde_json::Value = serde_json::from_str(&said).expect("JSON");
            expect(caller, api, "is told of the meta data", envelope.get("meta").is_some(), caller.is_panel);
            let logs = crate::kv::get(&shop.app, &crate::logs::key(&id)).await;
            let has_logs = logs.is_some_and(|logs| logs.contains("its code ran"));
            expect(caller, api, "is told of the logs", has_logs, caller.is_panel);
        }
    }
    close(shop, PORT).await;
    assert!(wrong.is_empty(), "{} : {wrong:#?}", wrong.len());
}

/// The page of API testing sends the code of its editor, which is kept for some seconds, and calls an API with what the page was
/// given for it. The code runs in the account whose panel sent it, and in no other : it would read what the other account has.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn code_which_is_only_tried_runs_in_the_account_whose_panel_sent_it() {
    const PORT: &str = "47998";
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Some(shop) = shop_with("panel_tries", PORT, &[("--ACCESS_TOKEN", OF_THE_PROCESS)]).await else { return };
    shop.callers().await;
    shop.with_settings("orders", "/open", doc! { "apiAccessType": "IS_PUBLIC" }).await;
    // What the page of an account does first : its answer is the hash of the code.
    let keeps = async |api_path: &str, source: &str| {
        let request = ApiRequest {
            method: "POST".to_owned(),
            params: doc! { "apiPath": api_path },
            body: bson!({ "code": source, "a": "CUSTOM_APIS", "n": "false" }),
            secure: true,
            ..ApiRequest::default()
        };
        let name = crate::sites::test_tokens::Name::CodeHash;
        let given = crate::sites::test_tokens::handle(&shop.app, &request, name, None).await.expect("a hash");
        given.as_document().and_then(|given| given.get_str("data").ok()).expect("a hash").to_owned()
    };
    let tries = async |api_path: &str, tail: &str, hash: &str, authorization: &str| {
        let named = doc! { "hash": hash, "apiId": "any", "apiCategory": "CUSTOM_APIS" };
        let request = ApiRequest {
            method: "GET".to_owned(),
            url: format!("{}/{api_path}{tail}", path::CUSTOM_API),
            params: doc! { "apiPath": api_path, "tail": tail },
            headers: doc! {
                header::CODE_HASH: am_value::json::document_to_string(&named), header::AUTHORIZATION: authorization,
            },
            request_id: uuid::Uuid::new_v4().to_string(),
            ..ApiRequest::default()
        };
        match Box::pin(crate::custom::handle(&shop.app, request)).await {
            Handled::Answer(answer) => text_of(&answer),
            other => panic!("{api_path}{tail} : {other:?}"),
        }
    };
    let (own, other) = (shop.token_of("shop").await, shop.token_of("other").await);
    for tail in [text::TEST_HOOK_PATH, "/open"] {
        let says = format!("return 'tried by ' + g.req.params.apiPath + ' {tail}';");
        let source = &format!("async function main(g) {{ {says} }}\nmodule.exports = main;\n");
        // The panel of another account sent it.
        let hash = keeps("other", source).await;
        for authorization in ["", &other, &own] {
            let said = tries("shop", tail, &hash, authorization).await;
            assert!(!said.contains("tried by"), "{tail} : {said}");
            assert!(said.contains("Unable to find code to execute."), "{tail} : {said}");
        }
        // The panels of both send the same code at the same time : each account runs it.
        assert_eq!(keeps("shop", source).await, hash);
        assert_eq!(keeps("other", source).await, hash);
        let said = tries("shop", tail, &hash, &own).await;
        assert!(said.contains("tried by shop"), "{tail} : {said}");
        let said = tries("other", text::TEST_HOOK_PATH, &hash, &other).await;
        assert!(said.contains("tried by other"), "{tail} : {said}");
    }
    close(shop, PORT).await;
}

/// The page of API testing calls an API as an API user of the account, with a token which says that it was made for a test. It is
/// taken from the panel of that account only.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_token_which_was_made_to_test_an_api_is_taken_from_the_panel_of_its_account_only() {
    const PORT: &str = "47997";
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Some(shop) = shop_with("panel_tokens", PORT, &[("--ACCESS_TOKEN", OF_THE_PROCESS)]).await else { return };
    let group = doc! {
        "user": shop.account, "active": true, "name": "all",
        "apisRegex": { "allInstances": true, "allSystemApis": true, "allCustomApis": true },
    };
    shop.store(collection::GROUPS, vec![group]).await;
    let id = bson::oid::ObjectId::new();
    let api_user = doc! {
        "_id": id, "user": shop.account, "active": true, "name": "ann", "username": "ann", "groupNames": ["all"],
    };
    shop.store(collection::API_USERS, vec![api_user]).await;
    let (id, account) = (Bson::ObjectId(id), shop.account.to_hex());
    let secret = crate::instance::access::jwt_secret(&shop.app).await.expect("a secret");
    let token =
        crate::sites::test_tokens::signed(&shop.app, secret.as_deref(), 300.0, &id, Some(&account)).expect("a token");

    let guarded = shop.with_settings("orders", "/guarded", doc! { "apiAccessType": "TOKEN_ACCESS" }).await;
    let own = doc! { "apiAccessType": "TOKEN_ACCESS", "ownAuthorizationHeader": true };
    let reads_it = shop.with_settings("customers", "/own", own).await[3];
    let mut callers = shop.callers().await;
    callers.push(Caller {
        says: "a header which is no token",
        authorization: "Bearer of-its-own".to_owned(),
        is_panel: false,
    });
    let mut wrong = Vec::new();
    for caller in &callers {
        for api in guarded.into_iter().chain([reads_it]) {
            for has_token in [false, true] {
                let headers = if has_token {
                    doc! { header::AUTHORIZATION_AM: &token }
                } else {
                    Document::new()
                };
                let (answer, _) = shop.asked_by(caller, api, &Sends { headers, secure: false }).await;
                if (answer.status == 200) != (caller.is_panel && has_token) {
                    let said = text_of(&answer);
                    wrong.push(format!("{}, {api:?}, a token {has_token} : {} {said}", caller.says, answer.status));
                }
            }
        }
    }
    close(shop, PORT).await;
    assert!(wrong.is_empty(), "{} : {wrong:#?}", wrong.len());
}

/// The code of an account calls the APIs of this account, also when it, or a hook before it, wrote another account into the
/// parameters of its request (`g.req.params.apiPath`).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn code_calls_the_apis_of_its_own_account_only() {
    const PORT: &str = "47999";
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Some(shop) = shop_with("panel_code", PORT, &[]).await else { return };
    shop.callers().await;
    let other = shop.app.find_one(collection::USERS, doc! { "apiPath": "other" }).await.expect("read").expect("other");
    let other = other.get_object_id("_id").expect("an id");
    let names = "g.req.params.apiPath = 'shop';";
    let reads = format!(
        "const read = async (what) => {{ try {{ return JSON.stringify(await what()); }} catch (error) {{ return 'refused ' + JSON.stringify(error.message || error); }} }};
         return [
            await read(() => g.sys.db.query({{ instance: 'mongo', database: '{0}', collection: 'orders', find: {{}} }})),
            await read(() => g.sys.schema.query({{ instance: 'mongo', database: '{0}', collection: 'orders', find: {{}} }})),
            await read(() => g.sys.system.getTableMeta({{ instance: 'mongo', database: '{0}', collection: 'orders' }})),
            await read(() => g.sys.system.executeQuery({{ instance: 'mongo', database: '{0}', collection: 'orders', query: {{ find: 'orders' }} }})),
         ];",
        shop.rows.name(),
    );
    let mut wrong = Vec::new();
    for (place, sandboxed) in [("the server", ""), ("a sandbox", "void process.pid;")] {
        for (who, before, inside) in [("a hook before it", names, ""), ("the code", "", names), ("nobody", "", "")] {
            let tail = format!("/{}", uuid::Uuid::new_v4().simple());
            let source = |statements: &str| {
                format!("async function main(g) {{ {sandboxed} {statements} }}\nmodule.exports = main;\n")
            };
            let (hook, code) = (source(before), source(&format!("{inside} {reads}")));
            let version = doc! {
                "name": "Original", "version": "-1", "isActive": true, "postHooks": [],
                "preHooks": [{ "name": "before", "isActive": true, "hookCode": &hook, "hookCodeJS": &hook }],
            };
            let api = doc! {
                "user": other, "active": true, "name": &tail, "path": &tail, "requestMethod": "GET",
                "apiAccessType": "IS_PUBLIC", "functionCode": &code, "functionCodeJS": &code, "versions": [version],
            };
            shop.store(collection::CUSTOM_APIS, vec![api]).await;
            let request = ApiRequest {
                method: "GET".to_owned(),
                url: format!("{}/other{tail}", path::CUSTOM_API),
                params: doc! { "apiPath": "other", "tail": &tail },
                request_id: uuid::Uuid::new_v4().to_string(),
                ..ApiRequest::default()
            };
            let Handled::Answer(answer) = Box::pin(crate::custom::handle(&shop.app, request)).await else {
                panic!("{place}, {who}")
            };
            let said = text_of(&answer);
            if said.contains("first") || said.matches("refused").count() != 4 {
                wrong.push(format!("{place}, {who} : {said}"));
            }
        }
    }
    close(shop, PORT).await;
    assert!(wrong.is_empty(), "{} : {wrong:#?}", wrong.len());
}

/// What a hook writes into the parameters of its request names no other account for what the API does itself after it : the tables a
/// query names (`deep`), and the tables a system API is asked about.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_a_hook_writes_into_the_parameters_names_no_other_account() {
    const PORT: &str = "48004";
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Some(shop) = shop_with("panel_hook", PORT, &[]).await else { return };
    shop.callers().await;
    let other = shop.app.find_one(collection::USERS, doc! { "apiPath": "other" }).await.expect("read").expect("other");
    let other = other.get_object_id("_id").expect("an id");
    let (database, instances) =
        (shop.rows.name(), shop.app.meta.database().collection::<Document>(collection::INSTANCES));
    let mut own = instances.find_one(doc! { "user": shop.account }).await.expect("read").expect("the instance");
    own.extend(doc! { "_id": ObjectId::new(), "user": other, "name": "own" });
    shop.store(collection::INSTANCES, vec![own]).await;
    let mut wrong = Vec::new();
    for (place, sandboxed) in [("the server", ""), ("a sandbox", "void process.pid;")] {
        let mut said = Vec::new();
        for names in ["", "g.req.params.apiPath = 'shop';"] {
            let source = format!("async function main(g) {{ {sandboxed} {names} }}\nmodule.exports = main;\n");
            let hooks = |more: Document| {
                let mut hooks = doc! {
                    "user": other, "active": true, "postHooks": [],
                    "preHooks": [{ "name": "before", "isActive": true, "hookCode": &source, "hookCodeJS": &source }],
                };
                hooks.extend(more);
                hooks
            };
            let of_the_table = doc! { "instanceName": "own", "databaseName": database, "collectionName": "orders" };
            let of_the_api = doc! { "apiId": SystemApi::IsValidDataForTable.id() };
            for (kept_in, hooks) in
                [(collection::COLLECTION_HOOKS, hooks(of_the_table)), (collection::SYSTEM_API_HOOKS, hooks(of_the_api))]
            {
                let before = shop.app.meta.database().collection::<Document>(kept_in);
                before.delete_many(doc! { "user": other }).await.expect("removed");
                shop.store(kept_in, vec![hooks]).await;
            }
            let customers = bson!({ "s_key": "customer_id", "t_instance": "mongo", "t_db": database, "t_col": "customers", "t_key": "_id" });
            let mut answers = Vec::new();
            for api in [plain(K::Query), schema(K::Query)] {
                let body = bson!({ "sort": { "_id": 1 }, "deep": [customers.clone()] });
                let mut request = Shop::request(("own", database, "orders"), api, Document::new(), body);
                request.params.insert("apiPath", "other");
                request.internals.skip_api_access_check = true;
                match Box::pin(super::handle(&shop.app, request, api)).await {
                    Handled::Answer(answer) => answers.push(text_of(&answer)),
                    other => panic!("{place} : {other:?}"),
                }
            }
            let request = ApiRequest {
                method: "POST".to_owned(),
                url: format!("/api/system-api/other{}", SystemApi::IsValidDataForTable.path()),
                params: doc! { "apiPath": "other" },
                body: bson!({ "instance": "mongo", "database": database, "collection": "orders", "data": { "name": 5 } }),
                request_id: uuid::Uuid::new_v4().to_string(),
                internals: crate::request::Internals { skip_api_access_check: true, ..Default::default() },
                ..ApiRequest::default()
            };
            match Box::pin(crate::system::handle(&shop.app, request, SystemApi::IsValidDataForTable)).await {
                Handled::Answer(answer) => answers.push(text_of(&answer)),
                other => panic!("{place} : {other:?}"),
            }
            said.push(answers);
        }
        let (named, before) = (said.pop().expect("two"), said.pop().expect("one"));
        for (named, before) in named.into_iter().zip(before) {
            if named != before || named.contains("city_id") {
                wrong.push(format!("{place} : {named} , and before {before}"));
            }
        }
    }
    close(shop, PORT).await;
    assert!(wrong.is_empty(), "{} : {wrong:#?}", wrong.len());
}

/// An API is called again by the same request once it answered, whatever its hook wrote into the parameters of its request : it is
/// no call of itself. (What is noted of a request goes as soon as none of its calls runs : here one runs all the time.)
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_api_whose_hook_changes_its_parameters_is_called_again_by_the_same_request() {
    const PORT: &str = "48005";
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Some(shop) = shop_with("panel_again", PORT, &[]).await else { return };
    let database = shop.rows.name();
    let changes =
        "g.req.params.collection = 'cities'; g.req.params.instanceName = 'any'; g.req.params.apiPath = 'any';";
    let calls = format!(
        "const read = async (collection) => {{ try {{ await g.sys.db.query({{ instance: 'mongo', database: '{database}', collection, find: {{}}, skipHookRunning: false }}); return 'read'; }} catch (error) {{ return 'refused ' + JSON.stringify(error); }} }};
         const long = read('cities');
         const said = [await read('orders'), await read('orders'), await read('orders'), await long];
         throw new Error(said.join(', '));"
    );
    let waits = "await new Promise((done) => setTimeout(done, 1500));";
    for (table, statements) in [("orders", changes), ("cities", waits), ("customers", calls.as_str())] {
        let source = format!("async function main(g) {{ {statements} }}\nmodule.exports = main;\n");
        let hooks = doc! {
            "user": shop.account, "active": true, "instanceName": "mongo", "databaseName": database, "collectionName": table,
            "preHooks": [{ "name": "before", "isActive": true, "hookCode": &source, "hookCodeJS": &source }], "postHooks": [],
        };
        shop.store(collection::COLLECTION_HOOKS, vec![hooks]).await;
    }
    let api = plain(K::Query);
    let mut request = Shop::request(("mongo", database, "customers"), api, Document::new(), bson!({}));
    // (As every request has it which came over HTTP.)
    request.headers.insert(header::REQUEST_ID, request.request_id.clone());
    let Handled::Answer(answer) = Box::pin(super::handle(&shop.app, request, api)).await else { panic!("an answer") };
    let said = text_of(&answer);
    let left = shop.app.cycles.len();
    close(shop, PORT).await;
    assert!(said.contains("read, read, read, read"), "{said}");
    assert_eq!(left, 0);
}
