//! For whom an answer is kept : nobody is given the one which was made for somebody else, or by code which is only tried.
//!
//! The tests need a MongoDB, a Redis and Node.js (`AM_TEST_MONGODB`, `AM_TEST_REDIS`).

use bson::{Document, bson, doc};

use super::Handled;
use super::kept_deep_tests::{Keeping, Shop};
use crate::app::collection;
use crate::consts::{header, path};
use crate::request::{ApiRequest, Internals};
use crate::response::Answer;

/// What a caller was answered, and whether the answer was a kept one.
#[derive(Debug, PartialEq, Eq)]
struct Said {
    status: u16,
    text: String,
    is_kept: bool,
}

impl Said {
    fn of(answer: &Answer) -> Self {
        let from =
            answer.headers.iter().find(|(name, _)| *name == header::DATA_SOURCE).map(|(_, value)| value.as_str());
        Self {
            status: answer.status,
            text: String::from_utf8_lossy(&answer.body).into_owned(),
            is_kept: from == Some("cache"),
        }
    }
}

impl Shop {
    /// What a custom API of the shop answers a caller from outside with these headers, once the answer is kept.
    async fn asked_with(&self, path: &str, headers: Document) -> Said {
        let request = ApiRequest {
            method: "GET".to_owned(),
            url: format!("{}/shop{path}", path::CUSTOM_API),
            params: doc! { "apiPath": "shop", "tail": path },
            headers,
            request_id: uuid::Uuid::new_v4().to_string(),
            ..ApiRequest::default()
        };
        let handled = Box::pin(crate::custom::handle(&self.app, request)).await;
        self.app.background.wait_for_all().await;
        match handled {
            Handled::Answer(answer) => Said::of(&answer),
            other => panic!("{path} : {other:?}"),
        }
    }

    /// A custom API everybody may call, whose answers are kept.
    async fn open_api(&self, name: &str, statements: &str, more: Document) {
        // (Its code names `process`, so it runs in a sandbox.)
        let source = format!("async function main(g) {{ void process.pid; {statements} }}\nmodule.exports = main;\n");
        let mut custom_api = doc! {
            "user": self.account, "active": true, "name": name, "path": format!("/{name}"), "requestMethod": "GET",
            "enableCaching": true, "apiAccessType": "IS_PUBLIC", "functionCode": &source, "functionCodeJS": source,
        };
        custom_api.extend(more);
        self.store(collection::CUSTOM_APIS, vec![custom_api]).await;
    }

    /// The token a person of the admin panel has once it signed in : the person of this account (`apiPath`).
    pub(super) async fn token_of(&self, api_path: &str) -> String {
        let person = self.app.find_one(collection::USERS, doc! { "apiPath": api_path }).await;
        let person = person.expect("read").expect("a person");
        crate::sites::users::person_token(&self.app, &person).await.expect("a token")
    }
}

/// The shop of a test, when there is all it needs.
async fn shop(name: &str, port: &str) -> Option<Shop> {
    shop_with(name, port, &[]).await
}

/// [`shop`] with more settings of the server.
pub(super) async fn shop_with(name: &str, port: &str, more: &[(&str, &str)]) -> Option<Shop> {
    if !crate::testing::has_node() {
        return None;
    }
    let settings: Vec<_> =
        [("AM_SANDBOX_HOST", "local"), ("am__port", port)].into_iter().chain(more.iter().copied()).collect();
    Shop::open_with(name, Keeping::EachTable, &settings).await
}

/// An API which checks tokens of its own reads them in the `Authorization` header (`ownAuthorizationHeader`) : that header
/// says who asks.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn who_an_authorization_header_of_its_own_names_is_given_no_answer_of_another() {
    const PORT: &str = "47970";
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Some(shop) = shop("kept_own_header", PORT).await else { return };
    let says = "return 'for ' + (g.req.headers.authorization || 'nobody');";
    shop.open_api("mine", says, doc! { "ownAuthorizationHeader": true }).await;
    let of = |token: &str| {
        if token.is_empty() {
            Document::new()
        } else {
            doc! { header::AUTHORIZATION: token }
        }
    };
    for is_kept in [false, true] {
        for (token, wanted) in [("Bearer ann", "for Bearer ann"), ("Bearer bob", "for Bearer bob"), ("", "for nobody")]
        {
            let said = shop.asked_with("/mine", of(token)).await;
            assert!(said.text.contains(wanted), "{token} : {said:?}");
            assert_eq!((said.status, said.is_kept), (200, is_kept), "{token} : {said:?}");
        }
    }
    close(shop, PORT).await;
}

/// The page of API testing tries a hook of a version alone : the code of the API runs without the hooks of its versions, and the
/// header `x-am-test-hook` says so. Anybody can send a header, and a hook may be what refuses a caller, or what takes a secret
/// out of the answer : only who may change the hooks of an API is answered without them.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn only_the_panel_of_its_account_is_answered_by_an_api_without_its_hooks() {
    const PORT: &str = "47973";
    const OF_THE_PROCESS: &str = "abcd_6666666666";
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let of_the_process = [("--ACCESS_TOKEN", OF_THE_PROCESS)];
    let Some(shop) = shop_with("kept_only_panel", PORT, &of_the_process).await else { return };
    let hook = |name: &str, statements: &str| {
        let source = format!("async function main(g) {{ void process.pid; {statements} }}\nmodule.exports = main;\n");
        doc! { "name": name, "isActive": true, "hookCodeJS": source }
    };
    let refuses = hook("refuses", "if (!g.req.headers['x-pass']) throw new Error('no pass');");
    let hides = hook("hides", "g.res.output = { who: g.res.output.who };");
    let hooked = |before: Vec<Document>| {
        let version =
            doc! { "name": "Original", "version": "-1", "isActive": true, "preHooks": before, "postHooks": [&hides] };
        doc! { "versions": [version] }
    };
    let says = "return { who: 'the code', secret: 'of the shop' };";
    let mut guarded = hooked(vec![refuses]);
    guarded.insert("enableCaching", false);
    shop.open_api("guarded", says, guarded.clone()).await;
    guarded.insert("ownAuthorizationHeader", true);
    shop.open_api("own", says, guarded).await;
    shop.open_api("open", says, hooked(Vec::new())).await;
    let person = |api_path: &str, kind: &str| {
        doc! { "apiPath": api_path, "email": format!("{api_path}@kept.test"), "userType": kind, "active": true }
    };
    let mut developer = person("developer", "DEVELOPER");
    developer.insert("user", shop.account);
    shop.store(collection::USERS, vec![person("other", "ADMIN"), developer, person("root", "ROOT")]).await;

    let asks = async |path: &str, authorization: &str, has_pass: bool| {
        let mut headers = doc! { header::TEST_HOOK: "true" };
        for (name, value) in [(header::AUTHORIZATION, authorization), ("x-pass", if has_pass { "yes" } else { "" })] {
            if !value.is_empty() {
                headers.insert(name, value);
            }
        }
        shop.asked_with(path, headers).await
    };
    let of_the_account = shop.token_of("shop").await;
    let callers = [
        ("anybody", String::new(), false),
        ("the panel of another account", shop.token_of("other").await, false),
        ("the panel of a developer, who has an account of its own", shop.token_of("developer").await, false),
        ("the panel of the account", of_the_account.clone(), true),
        ("the panel of the root user", shop.token_of("root").await, true),
        ("the token of the process", OF_THE_PROCESS.to_owned(), true),
    ];
    for path in ["/guarded", "/own"] {
        for (who, authorization, is_without) in &callers {
            for has_pass in [false, true] {
                let said = asks(path, authorization, has_pass).await;
                let what = format!("{path}, {who}, a pass {has_pass} : {said:?}");
                assert_eq!(said.status == 200, *is_without || has_pass, "{what}");
                assert_eq!(said.text.contains("no pass"), !is_without && !has_pass, "{what}");
                assert_eq!(said.text.contains("of the shop"), *is_without, "{what}");
            }
        }
    }
    // The header of an API which checks tokens of its own is its caller's.
    let said = asks("/own", "Bearer of-its-own", false).await;
    assert!(said.status != 200 && said.text.contains("no pass"), "{said:?}");
    // The panel which does not try a hook calls the API as everybody does.
    let said = shop.asked_with("/guarded", doc! { header::AUTHORIZATION: &of_the_account }).await;
    assert!(said.status != 200 && said.text.contains("no pass"), "{said:?}");
    // Code which hands the headers of its caller on is no panel either.
    let request = ApiRequest {
        method: "GET".to_owned(),
        url: format!("{}/shop/open", path::CUSTOM_API),
        params: doc! { "apiPath": "shop", "tail": "/open" },
        headers: doc! { header::TEST_HOOK: "true" },
        internals: Internals {
            is_api_request_from_user: Some(false),
            skip_api_access_check: true,
            ..Internals::default()
        },
        request_id: uuid::Uuid::new_v4().to_string(),
        ..ApiRequest::default()
    };
    let given = Box::pin(crate::custom::call(&shop.app, request)).await.expect("answered");
    let given = crate::sys::data_json(given).expect("its data");
    assert!(given.contains("the code") && !given.contains("of the shop"), "{given}");
    shop.app.background.wait_for_all().await;

    // What such a caller is answered is the answer of the API : it is kept for everybody, and given to everybody.
    for (authorization, is_kept, hides_it) in
        [("", true, true), (of_the_account.as_str(), false, false), ("", true, true), (OF_THE_PROCESS, false, false)]
    {
        let said = asks("/open", authorization, false).await;
        assert_eq!((said.status, said.is_kept), (200, is_kept), "{said:?}");
        assert_eq!(said.text.contains("of the shop"), !hides_it, "{said:?}");
    }
    close(shop, PORT).await;
}

/// The page of API testing runs the code of its editor in the place of the code of an API. Code which is not saved is no answer
/// of the API, and the one who tries it is not shown what the saved code answered before.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn code_which_is_only_tried_answers_the_one_who_tries_it() {
    const PORT: &str = "47972";
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Some(shop) = shop("kept_tried", PORT).await else { return };
    // (The hook of the version runs before the code, but not when a hook is tried.)
    let hook =
        "async function main(g) { void process.pid; g.req.query.said = 'after its hook'; }\nmodule.exports = main;\n";
    let versions = bson!([{
        "name": "Original", "version": "-1", "isActive": true, "postHooks": [],
        "preHooks": [{ "name": "says", "isActive": true, "hookCodeJS": hook }],
    }]);
    let saved = "return `saved ${g.req.query.said || 'alone'}`;";
    shop.open_api("tried", saved, doc! { "versions": versions }).await;
    let source = shop
        .app
        .find_one(collection::CUSTOM_APIS, doc! { "name": "tried" })
        .await
        .expect("read")
        .and_then(|api| api.get_str("functionCode").ok().map(str::to_owned))
        .expect("its code");
    // What the page sends first (`getCodeHash`) : the code of its editor, kept for some seconds.
    let try_code = async |code: String, more: Document| {
        let hash = crate::code::hash_code(&code);
        let mut kept = doc! { "code": code, "a": "CUSTOM_APIS", "n": false };
        kept.extend(more);
        let key = crate::sites::test_tokens::testing_code_key("shop", &hash);
        assert!(crate::kv::set(&shop.app, &key, &am_value::json::document_to_string(&kept), 60).await);
        let named = doc! { "hash": hash, "apiId": "any", "apiCategory": "CUSTOM_APIS" };
        shop.asked_with("/tried", doc! { header::CODE_HASH: am_value::json::document_to_string(&named) }).await
    };
    let unsaved = source.replace("saved", "unsaved");
    let call = async || shop.asked_with("/tried", Document::new()).await;
    let is = |said: &Said, text: &str, is_kept: bool, says: &str| {
        assert!(said.text.contains(&format!("\"{text}\"")), "{says} : {said:?}");
        assert_eq!(said.is_kept, is_kept, "{says} : {said:?}");
    };

    // Who tries first leaves nothing for the callers.
    is(&try_code(unsaved.clone(), doc! {}).await, "unsaved after its hook", false, "tried before anybody called");
    let of_the_panel = doc! { header::TEST_HOOK: "true", header::AUTHORIZATION: shop.token_of("shop").await };
    let of_hook = async || shop.asked_with("/tried", of_the_panel.clone()).await;
    is(&of_hook().await, "saved alone", false, "without the hooks of the version");
    is(&call().await, "saved after its hook", false, "the first call");
    // And who tries is not answered with what is kept for them.
    is(&try_code(unsaved.clone(), doc! {}).await, "unsaved after its hook", false, "tried after a call");
    is(&of_hook().await, "saved alone", false, "without the hooks, after a call");
    is(&call().await, "saved after its hook", true, "the call after it");
    // The code of the editor is the one which is saved : it is the API, and the page says that its answer was kept.
    is(&try_code(source.clone(), doc! {}).await, "saved after its hook", true, "the code as it is saved");
    is(&try_code(source.clone(), doc! { "l": "typescript" }).await, "saved after its hook", true, "its language named");
    close(shop, PORT).await;
}

pub(super) async fn close(shop: Shop, port: &str) {
    shop.app.sandboxes.shutdown().await;
    shop.close().await;
    for folder in [format!("sandboxes-{port}"), format!("server-{port}")] {
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join("api-maker").join(folder));
    }
}
