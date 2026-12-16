//! The test cases of an account, run by the server as the Test Cases page and `npm run test` run them : a test case
//! whose mocks answer the calls of a custom API which the test runs. A mock fails the first call it answers with an
//! error, then answers with a value ; a mock decides with a function of the test and answers with another one, while
//! the API runs in a sandbox of its own ; the mocks of the document answer a number of calls, then fail the call.
//!
//! ```sh
//! AM_TEST_MONGODB='mongodb://127.0.0.1:27119/am_test?replicaSet=rs0' AM_TEST_REDIS=127.0.0.1:6397 AM_TEST_SANDBOX_DOCKER=1 \
//!     cargo test -p am-server --test test_cases -- --nocapture
//! ```

#![allow(clippy::expect_used, reason = "a test states what it expects")]

mod common;

use common::{Installation, short};
use http::Method;
use serde_json::{Value, json};

/// The images of the sandboxes of this test are its own : the removal of the images no account of its database asks for
/// leaves the images of the other servers of the machine alone.
const IMAGES: (&str, &str) = ("am__sandbox__imageName__sandboxNode", "am/sandbox-test-cases-test-node");

/// The custom API the tests run : it counts the orders and reads one by its id, the one of its body.
const ORDER_TOTAL: &str = "async function main(g) {\n    const count = await g.sys.db.count({ instance: 'mongodb', database: 'shop', collection: 'orders' });\n    const order = await g.sys.db.getById({ instance: 'mongodb', database: 'shop', collection: 'orders', id: g.req.body.id });\n    return { count, total: order.total };\n}\nmodule.exports = main;\n";

const ORDER_TOTAL_SETTINGS: &str = "import * as T from 'types';\nlet customApi: T.ICustomApiSettingsTypes = {\n    name: 'orderTotal',\n    label: 'orderTotal',\n    path: '/order-total',\n    enableCaching: false,\n    requestMethod: T.ERequestMethod.POST,\n    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,\n};\nmodule.exports = customApi;";

/// The test case : two tests, which pass.
const TEST_CASE: &str = r"import * as T from 'types';
import * as assert from 'node:assert';

module.exports = [{
    name: 'a custom API is answered by functions of the test',
    mocks: [
        { method: 'db.count', error: { message: 'busy', code: 503 }, times: 1 },
        { method: 'db.count', return: 3 },
        { method: 'db.getById', when: [(query: any) => query.id > 3], return: (query: any) => ({ id: query.id, total: query.id * 10 }) },
    ],
    code: async (g: T.IAMGlobal) => {
        await assert.rejects(g.sys.test.runCustomApi({ name: 'orderTotal', body: { id: 4 } }), (errors: any) => errors[0].code === 503);
        assert.deepStrictEqual(await g.sys.test.runCustomApi({ name: 'orderTotal', body: { id: 4 } }), { count: 3, total: 40 });
        assert.strictEqual(g.sys.test.calls('db.getById').length, 1);
    },
}, {
    name: 'the mocks of the document answer a number of calls, then fail',
    code: async (g: T.IAMGlobal) => {
        assert.strictEqual(await g.sys.db.count(<any>{ instance: 'mongodb', database: 'shop', collection: 'orders' }), 5);
        await assert.rejects(g.sys.db.count(<any>{ instance: 'mongodb', database: 'shop', collection: 'orders' }), (errors: any) => errors[0].code === 429);
    },
}];
";

/// The mocks of the document of the test case : a count of 5 for one call, then an error.
fn mocks_of_the_document() -> Value {
    json!([
        { "method": "SCHEMA_POST_COUNT", "conditionArr": [], "mockReturnType": "number", "mockReturnValue": "5", "times": 1 },
        { "method": "SCHEMA_POST_COUNT", "conditionArr": [], "mockReturnType": "error", "mockReturnValue": "{ \"message\": \"Too many\", \"code\": 429 }" },
    ])
}

/// A test case runs a custom API whose calls its mocks answer : with errors, values and functions of the test, as many
/// times as they say ; every test of the file passes.
#[tokio::test]
async fn the_mocks_of_a_test_case_answer_the_calls_of_a_custom_api() {
    let Some(mut installation) = Installation::start("test_cases", &[IMAGES]).await else { return };
    let admin = installation.first_admin().await;
    let user = admin["_id"].as_str().expect("the id of the administrator").to_owned();
    let api_path = admin["apiPath"].as_str().expect("the path of the administrator").to_owned();
    let panel = &installation.panel;

    let api =
        json!({ "user": user, "apiDocs": "", "functionBasicInfo": ORDER_TOTAL_SETTINGS, "functionCode": ORDER_TOTAL });
    panel.data(Method::POST, "/api/sites/functions", Some(&api)).await;
    let test_case = json!({
        "user": user, "name": "MOCKS_typescript", "testCaseType": "CUSTOM_APIS", "customApiName": "orderTotal",
        "testCaseDescription": "", "codeLanguage": "typescript", "testCaseCode": TEST_CASE, "mocks": mocks_of_the_document(),
    });
    let saved = panel.data(Method::POST, "/api/sites/am-test-cases", Some(&test_case)).await;
    assert_eq!(saved["mocks"][0]["times"], json!(1), "the count of the mock is kept");

    let run = json!({ "filter": "MOCKS_", "coverage": false, "timeoutMS": 600_000 });
    let (status, answer) =
        panel.ask(Method::POST, &format!("/api/sites/am-test-cases/{api_path}/run"), Some(&run)).await;
    assert_eq!(status, 200, "{}", short(&answer));
    let run = &answer["data"];
    let names: Vec<&str> = run["plan"]
        .as_array()
        .map(|plan| plan.iter().filter_map(|item| item["name"].as_str()).collect())
        .unwrap_or_default();
    assert_eq!(names.len(), 1, "{}", short(run));
    let mut failed = Vec::new();
    for result in run["results"].as_array().cloned().unwrap_or_default() {
        let name = result["name"].as_str().unwrap_or_default().to_owned();
        if let Some(message) = result["message"].as_str() {
            failed.push(format!("{name} : {message}"));
        }
        for test in result["smallTestCases"].as_array().cloned().unwrap_or_default() {
            if test["testCasePass"] != json!(true) {
                failed.push(format!("{name} > {} : {}", test["name"], test["message"]));
            }
        }
    }
    assert_eq!(failed, Vec::<String>::new());
    assert_eq!(run["summary"]["total"], json!(2), "{}", short(&run["summary"]));
    assert_eq!(run["status"], json!("PASSED"));
    installation.end().await;
}
