//! Deep populate, virtual fields, find joins, answers kept in the cache and rows as they arrive, through a whole server
//! on MongoDB : the scenarios of each, on tables which refer to each other.
//!
//! - states ← cities ← customers ← orders → products → categories, and the lines of an order → products ;
//! - `orders` of a customer is a virtual field : the orders whose `customer_id` is the customer ;
//! - `events` : 2,500 rows which refer to customers, more than a bunch of rows as they arrive (1,000).
//!
//! Every call is made as the API user of the account, as an application makes it. The test needs what a server needs
//! (`tests/common`) : `AM_TEST_MONGODB` (the tables are in a database of their own on that server), `AM_TEST_REDIS`
//! (it keeps the cached answers too) and `AM_TEST_SANDBOX_DOCKER`.
//!
//! ```sh
//! AM_TEST_MONGODB='mongodb://127.0.0.1:27117/am_test?replicaSet=rs0' AM_TEST_REDIS=127.0.0.1:6391 AM_TEST_SANDBOX_DOCKER=1 \
//!   cargo test -p am-server --test deep_joins_cache_streams -- --nocapture
//! ```

#![allow(clippy::expect_used, reason = "a test says what it expects")]
#![allow(clippy::print_stderr, reason = "the test says what it tried")]

use bytes::Bytes;
use http::Method;
use http_body_util::{BodyExt as _, Full};
use hyper_util::client::legacy::Client;
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::rt::TokioExecutor;
use serde_json::{Value, json};

mod common;

use common::{COMMUNICATION, Installation, for_the_way, short};

/// The password of the API user every new account gets, through the settings of the test.
const API_USER_PASS: &str = "deep-joins-12345";
/// How many events there are : rows of three bunches.
const EVENTS: i64 = 2500;
/// What follows every row of an answer of objects only.
const SPLITTER: &str = "€•‣₹γ";

/// What came back of a request.
struct Got {
    status: u16,
    /// Where the answer comes from (`x-am-data-source`) : `api`, or `cache`.
    source: String,
    kind: String,
    body: Vec<u8>,
}

impl Got {
    fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or(Value::Null)
    }

    fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

/// The API user of the account, as an application calls the APIs.
struct Caller {
    base: String,
    token: String,
    client: Client<HttpConnector, Full<Bytes>>,
    api_path: String,
    database: String,
}

impl Caller {
    /// The path of an API of a table : below `/api/schema` (`family` `schema`) or `/api/gen`.
    fn api(&self, family: &str, table: &str, rest: &str) -> String {
        format!("/api/{family}/{}/mongodb/{}/{table}{rest}", self.api_path, self.database)
    }

    fn schema(&self, table: &str, rest: &str) -> String {
        self.api("schema", table, rest)
    }

    async fn send(&self, method: Method, path: &str, headers: &[(&str, &str)], body: Option<&Value>) -> Got {
        let bytes = body.map(|body| serde_json::to_vec(body).expect("JSON")).unwrap_or_default();
        let mut request = http::Request::builder()
            .method(method)
            .uri(format!("{}{path}", self.base))
            .header("content-type", "application/json")
            .header("x-am-authorization", &self.token);
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let request = request.body(Full::new(Bytes::from(bytes))).expect("a request");
        let response = self.client.request(request).await.expect("the server answers");
        let status = response.status().as_u16();
        let header = |name: &str| {
            response.headers().get(name).and_then(|value| value.to_str().ok()).unwrap_or_default().to_owned()
        };
        let (source, kind) = (header("x-am-data-source"), header("content-type"));
        let body = response.into_body().collect().await.expect("a body").to_bytes().to_vec();
        Got { status, source, kind, body }
    }

    /// A call answered from the cache. An answer is kept behind the one who asked : the call is made again until it
    /// is. (One which shows rows of a table whose own answers are not kept : from about 7 seconds after somebody first
    /// asked for that table, when every process knows that its writes are to be told.)
    async fn cached(&self, method: Method, path: &str, headers: &[(&str, &str)], body: Option<&Value>) -> Got {
        for _ in 0..300 {
            let got = self.send(method.clone(), path, headers, body).await;
            if got.source == "cache" {
                return got;
            }
            assert_eq!(got.status, 200, "{method} {path} : {}", got.text());
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        panic!("{method} {path} {body:?} : never answered from the cache");
    }

    /// The data of a call which has to work.
    async fn data(&self, method: Method, path: &str, body: Option<&Value>) -> Value {
        self.data_with(method, path, &[], body).await
    }

    async fn data_with(&self, method: Method, path: &str, headers: &[(&str, &str)], body: Option<&Value>) -> Value {
        let got = self.send(method.clone(), path, headers, body).await;
        let mut answer = got.json();
        assert!(
            got.status == 200 && answer["success"] == json!(true),
            "{method} {path} {body:?} : {} {}",
            got.status,
            short(&answer)
        );
        answer["data"].take()
    }

    /// The rows of a query of the API of a schema.
    async fn query(&self, table: &str, body: &Value) -> Vec<Value> {
        let rows = self.data(Method::POST, &self.schema(table, "/query"), Some(body)).await;
        rows.as_array().cloned().unwrap_or_default()
    }

    /// The ids of the rows of a query, in their order.
    async fn ids(&self, table: &str, body: &Value) -> Vec<i64> {
        ids_of(&self.query(table, body).await)
    }

    /// A call which has to be refused : its status and its first error.
    async fn refused(&self, path: &str, body: &Value) -> (u16, Value) {
        let got = self.send(Method::POST, path, &[], Some(body)).await;
        let answer = got.json();
        assert_eq!(answer["success"], json!(false), "{path} {body} : {}", short(&answer));
        (got.status, answer["errors"][0].clone())
    }
}

fn ids_of(rows: &[Value]) -> Vec<i64> {
    rows.iter().filter_map(|row| row["_id"].as_i64()).collect()
}

/// The row with an id.
fn row(rows: &[Value], id: i64) -> &Value {
    rows.iter().find(|row| row["_id"] == json!(id)).unwrap_or_else(|| panic!("no row {id} in {rows:?}"))
}

/// The rows of a stream written as JSON : the answer is one object once all of it arrived.
fn streamed(got: &Got) -> Value {
    assert_eq!(got.status, 200, "{}", got.text().chars().take(1500).collect::<String>());
    serde_json::from_slice(&got.body).unwrap_or_else(|error| panic!("one JSON object ({error}) : {}", got.text()))
}

/// The schema code of a table : its columns, the primary key `_id` first.
fn schema_code(columns: &str) -> String {
    format!(
        "import {{ EType, ISchemaType, ISchemaProperty }} from 'types';\nconst schema: ISchemaType = {{\n    _id: <ISchemaProperty>{{ __type: EType.number, isPrimaryKey: true }},\n{columns}}};\nmodule.exports = {{ schema }};\n"
    )
}

/// A column which refers to the rows of a table.
fn refers_to(name: &str, table: &str) -> String {
    format!("    {name}: <ISchemaProperty>{{ __type: EType.number, collection: '{table}' }},\n")
}

const NAME: &str = "    name: <ISchemaProperty>{ __type: EType.string },\n";

/// The tables, their schemas and their rows.
fn tables() -> Vec<(&'static str, String, Vec<Value>)> {
    let events = (0..EVENTS).map(|n| json!({ "_id": n, "customer_id": 100 + n % 3, "n": n })).collect();
    vec![
        (
            "states",
            schema_code(NAME),
            vec![json!({ "_id": 10, "name": "Maharashtra" }), json!({ "_id": 11, "name": "Delhi NCT" })],
        ),
        (
            "cities",
            schema_code(&format!("{NAME}{}", refers_to("state_id", "states"))),
            vec![
                json!({ "_id": 1, "name": "Pune", "state_id": 10 }),
                json!({ "_id": 2, "name": "Delhi", "state_id": 11 }),
            ],
        ),
        (
            "customers",
            schema_code(&format!(
                "{NAME}{}    orders: <ISchemaProperty>{{\n        __type: EType.number,\n        isVirtualField: true,\n        collection: 'orders',\n        s_columnVirtualLinker: '_id',\n        t_columnVirtualLinker: 'customer_id',\n    }},\n",
                refers_to("city_id", "cities")
            )),
            vec![
                json!({ "_id": 100, "name": "Asha", "city_id": 1 }),
                json!({ "_id": 101, "name": "Ravi", "city_id": 2 }),
                json!({ "_id": 102, "name": "Meera", "city_id": 1 }),
                json!({ "_id": 103, "name": "Nil" }),
            ],
        ),
        (
            "categories",
            schema_code(NAME),
            vec![json!({ "_id": 900, "name": "Stationery" }), json!({ "_id": 901, "name": "Furniture" })],
        ),
        (
            "products",
            schema_code(&format!("{NAME}{}", refers_to("category_id", "categories"))),
            vec![
                json!({ "_id": 500, "name": "Pen", "category_id": 900 }),
                json!({ "_id": 501, "name": "Ink", "category_id": 900 }),
                json!({ "_id": 502, "name": "Desk", "category_id": 901 }),
            ],
        ),
        (
            "orders",
            schema_code(&format!(
                "{}{}    qty: <ISchemaProperty>{{ __type: EType.number }},\n    status: <ISchemaProperty>{{ __type: EType.string }},\n    lines: [{{\n    {}        qty: <ISchemaProperty>{{ __type: EType.number }},\n    }}],\n",
                refers_to("customer_id", "customers"),
                refers_to("product_id", "products"),
                refers_to("product_id", "products"),
            )),
            vec![
                json!({ "_id": 1000, "customer_id": 100, "product_id": 500, "qty": 1, "status": "open",
                        "lines": [{ "product_id": 500, "qty": 1 }, { "product_id": 502, "qty": 2 }] }),
                json!({ "_id": 1001, "customer_id": 100, "product_id": 501, "qty": 3, "status": "closed",
                        "lines": [{ "product_id": 501, "qty": 3 }] }),
                json!({ "_id": 1002, "customer_id": 101, "product_id": 502, "qty": 1, "status": "open", "lines": [] }),
                json!({ "_id": 1003, "customer_id": 102, "product_id": 500, "qty": 5, "status": "open",
                        "lines": [{ "product_id": 999, "qty": 1 }] }),
                // A customer who is not there, and no customer at all.
                json!({ "_id": 1004, "customer_id": 999, "product_id": 500, "qty": 1, "status": "open" }),
                json!({ "_id": 1005, "qty": 2, "status": "closed" }),
            ],
        ),
        (
            "events",
            schema_code(&format!(
                "{}    n: <ISchemaProperty>{{ __type: EType.number }},\n",
                refers_to("customer_id", "customers")
            )),
            events,
        ),
    ]
}

#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn deep_populate_virtual_fields_find_joins_cached_answers_and_streams() {
    let Some(redis) = std::env::var("AM_TEST_REDIS").ok().filter(|redis| !redis.is_empty()) else {
        eprintln!("AM_TEST_REDIS is not set : skipped");
        return;
    };
    let (host, port) = redis.split_once(':').expect("host:port");
    // The Redis of the test keeps the cached answers too.
    let kept_in = format!(r#"{{nodes: [{{port: {port}, host: "{host}", pass: ""}}]}}"#);
    let more = [
        ("am__defaultCreation__apiUserPass", API_USER_PASS),
        ("am__redisExternal", kept_in.as_str()),
        // Sandbox images of its own : the server removes the images of its repository no account of its database asks
        // for, and the other servers of the machine use the default one.
        ("am__sandbox__imageName__sandboxNode", "am/sandbox-deep-test-node"),
    ];
    let Some(mut installation) = Installation::start("deep_joins", &more).await else { return };
    let admin = installation.first_admin().await;
    let panel = &installation.panel;
    let user = admin["_id"].as_str().expect("an id").to_owned();
    panel.mongodb_instance(&user).await;
    let api_path = admin["apiPath"].as_str().expect("a path").to_owned();
    let mongodb = std::env::var("AM_TEST_MONGODB").expect("a MongoDB");
    let database = format!("am_deep_{}", std::process::id());

    // The sample instance of MongoDB is the server of the test.
    let secret = panel
        .rows("secrets", &user)
        .await
        .into_iter()
        .find(|secret| secret["isDefault"] == json!(true))
        .expect("the default secret");
    let code = am_crypto::passphrase::decrypt(
        am_crypto::passphrase::Cipher::Aes,
        secret["keysCode"].as_str().expect("its code"),
        COMMUNICATION,
    )
    .expect("the code of the secret");
    let sample = "'mongodb://your_username:your_password@server_ip:server_port(27017)/?authSource=admin&replicaSet=rs0&directConnection=true'";
    assert!(code.contains(sample), "the secret holds {sample}");
    let code = code.replace(sample, &serde_json::to_string(&mongodb).expect("a text"));
    let id = secret["_id"].as_str().expect("an id");
    panel
        .data(Method::PUT, &format!("/api/sites/secrets/{id}"), Some(&json!({ "keysCode": for_the_way(&code) })))
        .await;

    // The tables : their rows written behind the back of the server, their schemas through the panel.
    let client = installation.mongodb().await;
    let tables_of_the_test = client.database(&database);
    tables_of_the_test.drop().await.expect("the database of the test starts empty");
    for (table, schema, rows) in tables() {
        let documents: Vec<bson::Document> = rows
            .iter()
            .filter_map(|row| match am_value::json::parse(&row.to_string()) {
                Ok(bson::Bson::Document(document)) => Some(document),
                _ => None,
            })
            .collect();
        assert_eq!(documents.len(), rows.len());
        tables_of_the_test.collection::<bson::Document>(table).insert_many(documents).await.expect("the rows");
        panel
            .data(
                Method::POST,
                "/api/sites/schemas",
                Some(&json!({
                    "instanceName": "mongodb", "databaseName": database, "collectionName": table,
                    "propertiesCode": schema, "user": user,
                })),
            )
            .await;
    }

    // The token of the API user of the account.
    let (status, got) = panel
        .ask(
            Method::POST,
            &format!("/api/system-api/{api_path}/token"),
            Some(&json!({ "u": "default", "p": API_USER_PASS })),
        )
        .await;
    assert_eq!(status, 200, "{}", short(&got));
    let caller = Caller {
        base: format!("http://127.0.0.1:{}", installation.port),
        token: got["data"]["token"].as_str().expect("a token").to_owned(),
        client: Client::builder(TokioExecutor::new()).build_http(),
        api_path: api_path.clone(),
        database: database.clone(),
    };

    deep_populate(&caller).await;
    eprintln!("deep populate : done");
    virtual_fields(&caller).await;
    eprintln!("virtual fields : done");
    find_joins(&caller).await;
    eprintln!("find joins : done");
    streams(&caller).await;
    eprintln!("rows as they arrive : done");
    cached_answers(&caller, panel, &user, &redis).await;
    eprintln!("cached answers : done");

    tables_of_the_test.drop().await.expect("the database of the test is removed");
    installation.end().await;
}

/// The rows of other tables in the place of the ids which refer to them.
async fn deep_populate(caller: &Caller) {
    let sorted = json!({ "_id": 1 });

    // One reference : the customer of each order. An id which finds no row, and no id, stay as they are.
    let rows = caller.query("orders", &json!({ "deep": ["customer_id"], "sort": sorted })).await;
    assert_eq!(ids_of(&rows), [1000, 1001, 1002, 1003, 1004, 1005]);
    assert_eq!(row(&rows, 1000)["customer_id"], json!({ "_id": 100, "name": "Asha", "city_id": 1 }));
    assert_eq!(row(&rows, 1002)["customer_id"]["name"], json!("Ravi"));
    assert_eq!(row(&rows, 1004)["customer_id"], json!(999));
    assert!(row(&rows, 1005).get("customer_id").is_none(), "{}", row(&rows, 1005));
    // The other columns of the rows are as they were.
    assert_eq!(row(&rows, 1000)["product_id"], json!(500));

    // Items named in a text, and three items which read other columns : their rows are asked for together.
    let rows =
        caller.query("orders", &json!({ "deep": "customer_id, product_id, lines.product_id", "sort": sorted })).await;
    let first = row(&rows, 1000);
    assert_eq!(first["customer_id"]["name"], json!("Asha"));
    assert_eq!(first["product_id"]["name"], json!("Pen"));
    assert_eq!(first["lines"][0]["product_id"]["name"], json!("Pen"));
    assert_eq!(first["lines"][1]["product_id"], json!({ "_id": 502, "name": "Desk", "category_id": 901 }));
    assert_eq!(first["lines"][1]["qty"], json!(2));
    assert_eq!(row(&rows, 1003)["lines"][0]["product_id"], json!(999));
    assert_eq!(row(&rows, 1002)["lines"], json!([]));
    assert_eq!(row(&rows, 1001)["product_id"]["name"], json!("Ink"));

    // A `deep` in a `deep` : three levels, each in the rows the one above it brought.
    let three_levels =
        json!([{ "s_key": "customer_id", "deep": [{ "s_key": "city_id", "deep": [{ "s_key": "state_id" }] }] }]);
    let rows = caller.query("orders", &json!({ "deep": three_levels, "sort": sorted })).await;
    assert_eq!(row(&rows, 1000)["customer_id"]["city_id"]["state_id"], json!({ "_id": 10, "name": "Maharashtra" }));
    assert_eq!(row(&rows, 1002)["customer_id"]["city_id"]["name"], json!("Delhi"));
    assert_eq!(row(&rows, 1002)["customer_id"]["city_id"]["state_id"]["name"], json!("Delhi NCT"));

    // Two references, each with a `deep` of its own : the levels below them are filled together.
    let branches = json!([
        { "s_key": "customer_id", "deep": [{ "s_key": "city_id", "deep": ["state_id"] }] },
        { "s_key": "product_id", "deep": ["category_id"] },
        "lines.product_id",
    ]);
    let rows = caller.query("orders", &json!({ "deep": branches, "sort": sorted })).await;
    assert_eq!(row(&rows, 1000)["customer_id"]["city_id"]["state_id"]["name"], json!("Maharashtra"));
    assert_eq!(row(&rows, 1000)["product_id"]["category_id"]["name"], json!("Stationery"));
    assert_eq!(row(&rows, 1002)["product_id"]["category_id"]["name"], json!("Furniture"));
    assert_eq!(row(&rows, 1000)["lines"][1]["product_id"]["name"], json!("Desk"));
    // An error below the first one is the error of the answer.
    let wrong =
        json!([{ "s_key": "customer_id", "deep": ["nope"] }, { "s_key": "product_id", "deep": ["category_id"] }]);
    let (status, error) = caller.refused(&caller.schema("orders", "/query"), &json!({ "deep": wrong })).await;
    assert_eq!(status, 400);
    assert!(error["message"].as_str().is_some_and(|said| said.contains("nope")), "{error}");

    // Two items of one level where the second goes through the first : done in their order.
    let rows = caller
        .query("orders", &json!({ "deep": ["customer_id", "customer_id.city_id", "product_id.category_id", "product_id"], "sort": sorted }))
        .await;
    assert_eq!(row(&rows, 1000)["customer_id"]["city_id"]["name"], json!("Pune"));
    assert_eq!(row(&rows, 1003)["customer_id"]["city_id"]["name"], json!("Pune"));
    // An item which goes through a column before that column is filled finds no rows there : it fills nothing.
    assert_eq!(row(&rows, 1000)["product_id"], json!({ "_id": 500, "name": "Pen", "category_id": 900 }));

    // What the query selects : the columns `deep` reads its ids from are read too.
    let rows =
        caller.query("orders", &json!({ "select": { "status": 1 }, "deep": ["customer_id"], "sort": sorted })).await;
    assert_eq!(row(&rows, 1001)["status"], json!("closed"));
    assert_eq!(row(&rows, 1001)["customer_id"]["name"], json!("Asha"));
    assert!(row(&rows, 1001).get("qty").is_none(), "{}", row(&rows, 1001));

    // What an item selects of its rows, and the rows it keeps.
    let rows = caller
        .query("orders", &json!({ "deep": [{ "s_key": "customer_id", "select": "name" }], "sort": sorted }))
        .await;
    assert_eq!(row(&rows, 1000)["customer_id"], json!({ "_id": 100, "name": "Asha" }));
    let rows = caller
        .query("orders", &json!({ "deep": [{ "s_key": "customer_id", "find": { "name": "Ravi" } }], "sort": sorted }))
        .await;
    assert_eq!(row(&rows, 1002)["customer_id"]["name"], json!("Ravi"));
    assert_eq!(row(&rows, 1000)["customer_id"], json!(100));

    // By its id, and the rows a query string asks for.
    let one =
        caller.data(Method::GET, &caller.schema("orders", "/get-by-id/1001?deep=customer_id,product_id"), None).await;
    assert_eq!((one["customer_id"]["name"].clone(), one["product_id"]["name"].clone()), (json!("Asha"), json!("Ink")));
    let all = caller.data(Method::GET, &caller.schema("orders", "?deep=customer_id&sort=_id&limit=2"), None).await;
    let all = all.as_array().cloned().unwrap_or_default();
    assert_eq!(ids_of(&all), [1000, 1001]);
    assert_eq!(all[1]["customer_id"]["name"], json!("Asha"));

    // Below `/api/gen` there is no schema : an item names the table it refers to.
    let generated = caller.api("gen", "orders", "/query");
    let rows = caller
        .data(
            Method::POST,
            &generated,
            Some(&json!({ "deep": [{ "s_key": "customer_id", "t_col": "customers" }], "sort": sorted })),
        )
        .await;
    assert_eq!(rows[0]["customer_id"]["name"], json!("Asha"));
    // All the rows of an id, from `skip` on, `limit` of them : here the orders of a customer, the other way round.
    let customers = caller.api("gen", "customers", "/query");
    let asha = caller
        .data(
            Method::POST,
            &customers,
            Some(&json!({
                "find": { "_id": 100 },
                "deep": [{ "s_key": "_id", "t_col": "orders", "t_key": "customer_id", "isMultiple": true, "sort": { "_id": 1 }, "skip": 1, "limit": 1 }],
            })),
        )
        .await;
    assert_eq!(ids_of(asha[0]["_id"].as_array().expect("the orders of the customer")), [1001]);

    // The answer in the case the caller asks for : the rows `deep` brought too.
    let rows = caller
        .data_with(
            Method::POST,
            &caller.schema("orders", "/query"),
            &[("x-am-response-case", "camelCase")],
            Some(&json!({ "find": { "_id": 1000 }, "deep": ["customer_id"] })),
        )
        .await;
    assert_eq!(rows[0]["customerId"], json!({ "id": 100, "name": "Asha", "cityId": 1 }));

    // Many rows of a few ids : each one is asked for once.
    let rows = caller.query("events", &json!({ "deep": ["customer_id"], "sort": sorted })).await;
    assert_eq!(rows.len(), usize::try_from(EVENTS).expect("a count"));
    let names = ["Asha", "Ravi", "Meera"];
    for (n, event) in rows.iter().enumerate() {
        assert_eq!(event["customer_id"]["name"], json!(names[n % 3]), "event {n}");
    }

    // The number of rows a query matches, counted while the rows are read : of a body, and of a query string.
    let of_first = (0..EVENTS).filter(|n| n % 3 == 0).count();
    let got = caller
        .send(
            Method::POST,
            &caller.schema("events", "/query"),
            &[],
            Some(&json!({ "find": { "customer_id": 100 }, "getTotalCount": true, "limit": 5, "sort": sorted })),
        )
        .await
        .json();
    assert_eq!((got["data"].as_array().map(Vec::len), got["totalCount"].clone()), (Some(5), json!(of_first)));
    let find = urlencoding(r#"{"customer_id":100}"#);
    let got = caller
        .send(Method::GET, &caller.schema("events", &format!("?find={find}&getTotalCount=true&limit=3")), &[], None)
        .await
        .json();
    assert_eq!((got["data"].as_array().map(Vec::len), got["totalCount"].clone()), (Some(3), json!(of_first)));
    let got = caller
        .send(
            Method::POST,
            &caller.schema("orders", "/query"),
            &[],
            Some(&json!({ "find": { "customer_id.name": "Asha" }, "getTotalCount": true, "deep": ["customer_id"] })),
        )
        .await
        .json();
    assert_eq!((got["data"][0]["customer_id"]["name"].clone(), got["totalCount"].clone()), (json!("Asha"), json!(2)));

    // Errors for the client.
    let (status, error) = caller.refused(&caller.schema("orders", "/query"), &json!({ "deep": ["nope"] })).await;
    assert_eq!(
        (status, error["type"].clone(), error["field"].clone()),
        (400, json!("schemaKeyNotFound"), json!("nope"))
    );
    let (status, _) = caller.refused(&generated, &json!({ "deep": ["customer_id"] })).await;
    assert_eq!(status, 400, "an item below /api/gen names its table");
    let (status, _) = caller
        .refused(&caller.schema("orders", "/query"), &json!({ "deep": [{ "s_key": "customer_id", "t_key": "nope" }] }))
        .await;
    assert_eq!(status, 400, "a column the table does not have");
}

/// The rows of another table which refer to the rows of the request.
async fn virtual_fields(caller: &Caller) {
    let sorted = json!({ "_id": 1 });
    let orders_of =
        |rows: &[Value], id: i64| ids_of(row(rows, id)["orders"].as_array().map(Vec::as_slice).unwrap_or_default());

    // All the orders of each customer. A customer nothing refers to keeps the field as it is : it has none.
    let all = json!({ "s_key": "orders", "isMultiple": true, "sort": sorted });
    let rows = caller.query("customers", &json!({ "deep": [all], "sort": sorted })).await;
    assert_eq!(orders_of(&rows, 100), [1000, 1001]);
    assert_eq!(orders_of(&rows, 101), [1002]);
    assert_eq!(orders_of(&rows, 102), [1003]);
    assert!(row(&rows, 103).get("orders").is_none(), "{}", row(&rows, 103));
    let expected = rows.clone();

    // One order each, without `isMultiple`.
    let rows = caller.query("customers", &json!({ "deep": ["orders"], "sort": sorted })).await;
    assert_eq!(row(&rows, 101)["orders"]["_id"], json!(1002));
    assert_eq!(row(&rows, 100)["orders"]["customer_id"], json!(100));

    // Parts of one customer each, asked for a few at a time : the same rows.
    let parts = json!({ "s_key": "orders", "isMultiple": true, "sort": sorted, "fetchingTechniqueSettings": { "chunkSize": 1 } });
    assert_eq!(caller.query("customers", &json!({ "deep": [parts], "sort": sorted })).await, expected);

    // One customer at a time : the database counts off the rows of each.
    let latest = json!({ "s_key": "orders", "isMultiple": true, "fetchingTechnique": "one_by_one", "sort": { "_id": -1 }, "limit": 1 });
    let rows = caller.query("customers", &json!({ "deep": [latest], "sort": sorted })).await;
    assert_eq!(orders_of(&rows, 100), [1001]);
    assert_eq!(orders_of(&rows, 101), [1002]);

    // A select which leaves out the column the rows are matched by still matches them.
    let selected = json!({ "s_key": "orders", "isMultiple": true, "sort": sorted, "select": { "qty": 1 } });
    let rows = caller.query("customers", &json!({ "deep": [selected], "sort": sorted })).await;
    let quantities: Vec<Value> =
        row(&rows, 100)["orders"].as_array().expect("orders").iter().map(|order| order["qty"].clone()).collect();
    assert_eq!(quantities, [json!(1), json!(3)]);

    // A `deep` in the rows of a virtual field, and a virtual field in the rows of a reference.
    let with_products =
        json!({ "s_key": "orders", "isMultiple": true, "sort": sorted, "deep": [{ "s_key": "product_id" }] });
    let rows = caller.query("customers", &json!({ "deep": [with_products], "sort": sorted })).await;
    assert_eq!(row(&rows, 100)["orders"][1]["product_id"]["name"], json!("Ink"));
    assert_eq!(row(&rows, 101)["orders"][0]["product_id"]["name"], json!("Desk"));
    let in_customers =
        json!([{ "s_key": "customer_id", "deep": [{ "s_key": "orders", "isMultiple": true, "sort": sorted }] }]);
    let rows = caller.query("orders", &json!({ "deep": in_customers, "sort": sorted })).await;
    assert_eq!(ids_of(row(&rows, 1002)["customer_id"]["orders"].as_array().expect("orders")), [1002]);
    assert_eq!(ids_of(row(&rows, 1000)["customer_id"]["orders"].as_array().expect("orders")), [1000, 1001]);

    // One row by its id, and the rows of a query string.
    let deep = r#"[{"s_key":"orders","isMultiple":true,"sort":{"_id":1}}]"#;
    let path = format!("/get-by-id/100?deep={}", urlencoding(deep));
    let asha = caller.data(Method::GET, &caller.schema("customers", &path), None).await;
    assert_eq!(ids_of(asha["orders"].as_array().expect("orders")), [1000, 1001]);
    let all = caller
        .data(Method::GET, &caller.schema("customers", &format!("?sort=_id&deep={}", urlencoding(deep))), None)
        .await;
    assert_eq!(ids_of(all[2]["orders"].as_array().expect("orders")), [1003]);

    // A virtual field is no column : it can not be searched.
    let (status, error) =
        caller.refused(&caller.schema("customers", "/query"), &json!({ "find": { "orders.qty": 1 } })).await;
    assert_eq!((status, error["type"].clone()), (400, json!("virtualFieldUsedInFind")));
}

/// `%` escapes of a value of a query string.
fn urlencoding(text: &str) -> String {
    text.bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (byte as char).to_string(),
            other => format!("%{other:02X}"),
        })
        .collect()
}

/// Queries on the columns of the tables a row refers to.
async fn find_joins(caller: &Caller) {
    let ids = |find: Value| async move { caller.ids("orders", &json!({ "find": find, "sort": { "_id": 1 } })).await };

    // One table further, two, three.
    assert_eq!(ids(json!({ "customer_id.name": "Asha" })).await, [1000, 1001]);
    assert_eq!(ids(json!({ "customer_id.city_id.name": "Pune" })).await, [1000, 1001, 1003]);
    assert_eq!(ids(json!({ "customer_id.city_id.state_id.name": "Delhi NCT" })).await, [1002]);
    // Written as nested objects.
    assert_eq!(ids(json!({ "customer_id": { "name": "Ravi" } })).await, [1002]);
    // With an operator, with the columns of the row, through a list.
    assert_eq!(ids(json!({ "customer_id.name": { "$in": ["Asha", "Ravi"] } })).await, [1000, 1001, 1002]);
    assert_eq!(ids(json!({ "customer_id.name": "Asha", "status": "open" })).await, [1000]);
    assert_eq!(ids(json!({ "lines.product_id.name": "Desk" })).await, [1000]);
    assert_eq!(ids(json!({ "product_id.category_id.name": "Stationery" })).await, [1000, 1001, 1003, 1004]);
    // Two references, each asked by a query of its own : the queries go together.
    assert_eq!(ids(json!({ "customer_id.name": "Asha", "product_id.name": "Pen" })).await, [1000]);
    assert_eq!(
        ids(json!({ "customer_id.city_id.name": "Pune", "product_id.category_id.name": "Stationery" })).await,
        [1000, 1001, 1003]
    );
    // Two ways to the same column : a row has to match both.
    assert_eq!(ids(json!({ "customer_id.name": "Asha", "customer_id.city_id.name": "Pune" })).await, [1000, 1001]);
    assert!(ids(json!({ "customer_id.name": "Ravi", "customer_id.city_id.name": "Pune" })).await.is_empty());
    // In the queries of `$or` and `$and`, where one can match nothing.
    assert_eq!(
        ids(json!({ "$or": [{ "customer_id.name": "Ravi" }, { "product_id.name": "Ink" }] })).await,
        [1001, 1002]
    );
    assert_eq!(ids(json!({ "$or": [{ "customer_id.name": "Nobody" }, { "status": "closed" }] })).await, [1001, 1005]);
    assert!(ids(json!({ "$and": [{ "customer_id.name": "Nobody" }, { "status": "open" }] })).await.is_empty());
    assert!(ids(json!({ "customer_id.name": "Nobody" })).await.is_empty());

    // With `deep`, counted, and from a query string.
    let rows = caller
        .query("orders", &json!({ "find": { "customer_id.city_id.name": "Delhi" }, "deep": ["customer_id"] }))
        .await;
    assert_eq!(rows[0]["customer_id"]["name"], json!("Ravi"));
    let counted = caller
        .data(
            Method::POST,
            &caller.schema("orders", "/count"),
            Some(&json!({ "find": { "customer_id.name": "Asha" } })),
        )
        .await;
    assert_eq!(counted, json!(2));
    let find = urlencoding(r#"{"customer_id.name":"Meera"}"#);
    let all = caller.data(Method::GET, &caller.schema("orders", &format!("?find={find}")), None).await;
    assert_eq!(ids_of(all.as_array().map(Vec::as_slice).unwrap_or_default()), [1003]);

    // Errors for the client : a column no table has.
    let (status, error) =
        caller.refused(&caller.schema("orders", "/query"), &json!({ "find": { "customer_id.nope": 1 } })).await;
    assert_eq!((status, error["type"].clone()), (400, json!("schemaKeyNotFound")));
}

/// Rows as they arrive : the answer is written a bunch of rows at a time.
async fn streams(caller: &Caller) {
    let sorted = json!({ "_id": 1 });
    let stream = caller.schema("events", "/query-stream");
    let count = usize::try_from(EVENTS).expect("a count");

    // Every row, in three bunches, one list.
    let got = caller.send(Method::POST, &stream, &[], Some(&json!({ "sort": sorted, "getTotalCount": true }))).await;
    let answer = streamed(&got);
    assert_eq!(got.kind, "application/json");
    assert_eq!((answer["success"].clone(), answer["statusCode"].clone()), (json!(true), json!(200)));
    let rows = answer["data"].as_array().expect("the rows");
    assert_eq!(rows.len(), count);
    assert!(rows.iter().enumerate().all(|(n, row)| row["n"] == json!(n)), "in their order");
    assert_eq!(answer["totalCount"], json!(EVENTS));

    // Rows nothing changes go out as the database sends them : the very rows a query of them answers.
    let asked = json!({ "sort": { "n": -1 }, "select": { "n": 1, "customer_id": 1 }, "skip": 10 });
    let queried = caller.data(Method::POST, &caller.schema("events", "/query"), Some(&asked)).await;
    let answer = streamed(&caller.send(Method::POST, &stream, &[], Some(&asked)).await);
    assert_eq!(answer["data"], queried);
    assert_eq!(answer["data"].as_array().map(Vec::len), Some(count - 10));
    let got = caller.send(Method::POST, &stream, &[("x-am-send-only-objects-in-stream", "true")], Some(&asked)).await;
    let rows: Vec<Value> = got
        .text()
        .split(SPLITTER)
        .filter(|row| !row.is_empty())
        .map(|row| serde_json::from_str(row).expect("a row"))
        .collect();
    assert_eq!(Value::Array(rows), queried);

    // With `deep` : every bunch gets its references.
    let got = caller.send(Method::POST, &stream, &[], Some(&json!({ "sort": sorted, "deep": ["customer_id"] }))).await;
    let answer = streamed(&got);
    let names = ["Asha", "Ravi", "Meera"];
    for (n, row) in answer["data"].as_array().expect("the rows").iter().enumerate() {
        assert_eq!(row["customer_id"]["name"], json!(names[n % 3]), "event {n}");
    }
    // A `deep` in a `deep`, in the case asked for.
    let deep = json!([{ "s_key": "customer_id", "deep": [{ "s_key": "city_id" }] }]);
    let got = caller
        .send(
            Method::POST,
            &stream,
            &[("x-am-response-case", "camelCase")],
            Some(&json!({ "sort": sorted, "deep": deep, "limit": 4 })),
        )
        .await;
    let answer = streamed(&got);
    assert_eq!(answer["data"][1]["customerId"]["cityId"]["name"], json!("Delhi"));
    assert_eq!(answer["data"].as_array().map(Vec::len), Some(4));

    // With a virtual field, and a select.
    let all = json!({ "s_key": "orders", "isMultiple": true, "sort": sorted });
    let got = caller
        .send(
            Method::POST,
            &caller.schema("customers", "/query-stream"),
            &[],
            Some(&json!({ "deep": [all], "sort": sorted, "select": { "name": 1 } })),
        )
        .await;
    let answer = streamed(&got);
    let customers = answer["data"].as_array().expect("the rows");
    assert_eq!(ids_of(customers[0]["orders"].as_array().expect("orders")), [1000, 1001]);
    assert!(customers[0].get("city_id").is_none(), "{}", customers[0]);

    // With a find join.
    let got = caller.send(Method::POST, &stream, &[], Some(&json!({ "find": { "customer_id.name": "Ravi" } }))).await;
    let answer = streamed(&got);
    let rows = answer["data"].as_array().expect("the rows");
    assert_eq!(rows.len(), (0..EVENTS).filter(|n| n % 3 == 1).count());
    assert!(rows.iter().all(|row| row["customer_id"] == json!(101)));
    // A join which finds nothing : an empty list, at once.
    let got = caller.send(Method::POST, &stream, &[], Some(&json!({ "find": { "customer_id.name": "Nobody" } }))).await;
    assert_eq!(streamed(&got)["data"], json!([]));

    // The rows of a query string.
    let got = caller
        .send(Method::GET, &caller.schema("events", "/stream?sort=_id&limit=1500&deep=customer_id"), &[], None)
        .await;
    let answer = streamed(&got);
    let rows = answer["data"].as_array().expect("the rows");
    assert_eq!(rows.len(), 1500);
    assert_eq!(rows[1499]["customer_id"]["name"], json!(names[1499 % 3]));

    // Objects only, each followed by a splitter.
    let got = caller
        .send(
            Method::POST,
            &stream,
            &[("x-am-send-only-objects-in-stream", "true")],
            Some(&json!({ "sort": sorted, "deep": ["customer_id"] })),
        )
        .await;
    assert_eq!((got.status, got.kind.as_str()), (200, "text/plain"));
    let text = got.text();
    let pieces: Vec<&str> = text.split(SPLITTER).collect();
    assert_eq!(pieces.len(), count + 1, "a splitter after every row");
    assert_eq!(pieces[count], "");
    let last: Value = serde_json::from_str(pieces[count - 1]).expect("a row");
    assert_eq!(last["n"], json!(EVENTS - 1));
    assert_eq!(last["customer_id"]["name"], json!(names[(count - 1) % 3]));

    // What goes wrong before the first row is the answer, with its status.
    let got = caller.send(Method::POST, &stream, &[], Some(&json!({ "deep": ["nope"] }))).await;
    assert_eq!(got.status, 400, "{}", got.text());
    assert_eq!(got.json()["errors"][0]["type"], json!("schemaKeyNotFound"));
}

/// What the Redis of the test answers a command.
async fn redis_command<T: redis::FromRedisValue>(redis: &str, command: &redis::Cmd) -> T {
    let client = redis::Client::open(format!("redis://{redis}")).expect("a Redis");
    let mut connection = client.get_multiplexed_async_connection().await.expect("a connection to Redis");
    command.query_async(&mut connection).await.expect("Redis answers")
}

/// Answers kept in the cache, and dropped when what they hold changes.
async fn cached_answers(caller: &Caller, panel: &common::Panel, user: &str, redis: &str) {
    // The APIs of the customers and of the orders keep their answers.
    let settings = "import * as T from 'types';\nlet settings: T.IInstanceApiSettingsTypes = {\n    enableCaching: true,\n    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,\n};\nmodule.exports = settings;";
    for table in ["customers", "orders"] {
        panel
            .data(
                Method::POST,
                "/api/sites/instance-api-settings",
                Some(&json!({
                    "user": user, "instanceName": "mongodb", "databaseName": caller.database, "collectionName": table,
                    "apiId": "__COLLECTION_SETTINGS__", "instanceApiSettingCode": settings,
                })),
            )
            .await;
    }
    let customers = caller.schema("customers", "/query");
    let asked = json!({ "find": { "_id": { "$in": [100, 101] } }, "sort": { "_id": 1 } });
    let first = caller.send(Method::POST, &customers, &[], Some(&asked)).await;
    assert_eq!((first.status, first.source.as_str()), (200, "api"));
    let again = caller.cached(Method::POST, &customers, &[], Some(&asked)).await;
    assert_eq!(first.json()["data"], again.json()["data"]);
    assert_eq!(again.kind, first.kind);
    // The same question written another way is the same question.
    let reordered = json!({ "sort": { "_id": 1 }, "find": { "_id": { "$in": [101, 100] } } });
    assert_eq!(caller.send(Method::POST, &customers, &[], Some(&reordered)).await.source, "cache");
    // Another question, and a caller who wants the answer made anew.
    assert_eq!(
        caller.send(Method::POST, &customers, &[], Some(&json!({ "find": { "_id": 102 } }))).await.source,
        "api"
    );
    let reset = [("x-am-cache-control", "reset_cache")];
    assert_eq!(caller.send(Method::POST, &customers, &reset, Some(&asked)).await.source, "api");
    caller.cached(Method::POST, &customers, &[], Some(&asked)).await;
    // The rows of a query string, and an answer written as XML : kept as they were written.
    let all = caller.schema("customers", "?sort=_id");
    assert_eq!(caller.send(Method::GET, &all, &[], None).await.source, "api");
    caller.cached(Method::GET, &all, &[], None).await;
    let xml = [("x-am-content-type-response", "text/xml")];
    let written = caller.send(Method::POST, &customers, &xml, Some(&asked)).await;
    let kept = caller.cached(Method::POST, &customers, &xml, Some(&asked)).await;
    assert_eq!(written.source, "api");
    assert_eq!((kept.kind.clone(), kept.body.clone()), (written.kind.clone(), written.body.clone()));
    assert!(kept.kind.contains("xml"), "{}", kept.kind);

    // A count asks what a query asks : it is answered with its own number, not with the rows kept for the query.
    let counted = caller.send(Method::POST, &caller.schema("customers", "/count"), &[], Some(&asked)).await;
    assert_eq!((counted.source.as_str(), counted.json()["data"].clone()), ("api", json!(2)));
    let counted = caller.cached(Method::POST, &caller.schema("customers", "/count"), &[], Some(&asked)).await;
    assert_eq!(counted.json()["data"], json!(2));
    assert_eq!(caller.send(Method::POST, &customers, &[], Some(&asked)).await.json()["data"], first.json()["data"]);
    // Rows as they arrive are never kept, nor answered with what a query of the same rows kept.
    let stream = caller.schema("customers", "/query-stream");
    for _ in 0..2 {
        let got =
            caller.send(Method::POST, &stream, &[("x-am-send-only-objects-in-stream", "true")], Some(&asked)).await;
        assert_eq!((got.source.as_str(), got.kind.as_str()), ("api", "text/plain"));
        assert_eq!(got.text().matches(SPLITTER).count(), 2, "{}", got.text());
    }
    let got = caller.send(Method::GET, &caller.schema("customers", "/stream?sort=_id"), &[], None).await;
    assert_eq!(got.source, "api");
    assert_eq!(streamed(&got)["data"].as_array().map(Vec::len), Some(4));
    // What was kept behind the answers above is in place before the tables change.
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;

    // A write which changes nothing keeps what was kept : one refused before it went to the database, one which
    // matches no row, a removal of a row which is not there.
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    caller.cached(Method::POST, &customers, &[], Some(&asked)).await;
    let refused = caller
        .send(
            Method::PUT,
            &caller.schema("customers", "/update-by-id/not-a-number"),
            &[],
            Some(&json!({ "name": "X" })),
        )
        .await;
    assert_eq!((refused.status, refused.json()["success"].clone()), (400, json!(false)), "{}", refused.text());
    assert_eq!(caller.send(Method::POST, &customers, &[], Some(&asked)).await.source, "cache", "a refused write");
    let none = caller
        .data(
            Method::PUT,
            &caller.schema("customers", "/update-many"),
            Some(&json!({ "find": { "_id": 999_999 }, "updateData": { "name": "Z" } })),
        )
        .await;
    assert_eq!(none["updatedRowsCount"], json!(0));
    assert_eq!(caller.send(Method::POST, &customers, &[], Some(&asked)).await.source, "cache", "an update of no row");
    let gone = caller.send(Method::DELETE, &caller.schema("customers", "/999999"), &[], None).await;
    assert_eq!(gone.status, 200, "{}", gone.text());
    assert_eq!(caller.send(Method::POST, &customers, &[], Some(&asked)).await.source, "cache", "a removal of no row");
    // A write which went to the database and failed may have changed the table : what was kept is dropped.
    let twice = caller
        .send(
            Method::POST,
            &caller.schema("customers", "/save-single-or-multiple"),
            &[],
            Some(&json!({ "_id": 100, "name": "Twice" })),
        )
        .await;
    assert_eq!(twice.json()["success"], json!(false), "{}", twice.text());
    assert_eq!(caller.send(Method::POST, &customers, &[], Some(&asked)).await.source, "api", "a failed insert");
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;

    // An answer is one while the changes of its table are counted as they were when it was made : once Redis has lost its
    // counters, nobody knows, and it is made anew.
    caller.cached(Method::POST, &customers, &[], Some(&asked)).await;
    let index = format!("AM:temp:user:{user}:instance-api:mongodb:{}:customers:__kept", caller.database);
    let named: Vec<String> = redis_command(redis, redis::cmd("SMEMBERS").arg(&index)).await;
    assert!(!named.is_empty(), "the index names the answers of the table");
    let counters = format!("AM:temp:user:{user}:instance-api:mongodb:__changes");
    let counted: i64 = redis_command(redis, redis::cmd("DEL").arg(&counters)).await;
    assert_eq!(counted, 1, "the changes of the tables of an instance are counted");
    assert_eq!(caller.send(Method::POST, &customers, &[], Some(&asked)).await.source, "api");
    caller.cached(Method::POST, &customers, &[], Some(&asked)).await;
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;

    // The rows `deep` brings of a table which keeps its answers are kept with them.
    let keys_of = |table: &str| {
        let pattern = format!("AM:temp:user:{user}:instance-api:mongodb:{}:{table}:*", caller.database);
        let redis = redis.to_owned();
        async move {
            let client = redis::Client::open(format!("redis://{redis}")).expect("a Redis");
            let mut connection = client.get_multiplexed_async_connection().await.expect("a connection to Redis");
            let keys: Vec<String> =
                redis::cmd("KEYS").arg(&pattern).query_async(&mut connection).await.expect("the keys");
            // (What the cache notes of the changes of a table is no answer.)
            keys.iter().filter(|key| !key.ends_with(":__changes") && !key.ends_with(":__reset")).count()
        }
    };
    let before = keys_of("customers").await;
    let deep = json!({ "find": { "_id": 1002 }, "deep": ["customer_id"] });
    let orders = caller.schema("orders", "/query");
    assert_eq!(caller.data(Method::POST, &orders, Some(&deep)).await[0]["customer_id"]["name"], json!("Ravi"));
    assert!(keys_of("customers").await > before, "the query of the customers `deep` made is kept");
    caller.cached(Method::POST, &orders, &[], Some(&deep)).await;
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;

    // A change of a customer drops what was kept of the customers, and of the orders whose schema refers to them.
    let renamed = caller
        .data(Method::PUT, &caller.schema("customers", "/update-by-id/101"), Some(&json!({ "name": "Ravi K" })))
        .await;
    assert_eq!(renamed["name"], json!("Ravi K"));
    assert_eq!(keys_of("customers").await, 0, "nothing of the customers is kept any more");
    let got = caller.send(Method::POST, &orders, &[], Some(&deep)).await;
    assert_eq!((got.source.as_str(), got.json()["data"][0]["customer_id"]["name"].clone()), ("api", json!("Ravi K")));
    let got = caller.send(Method::POST, &customers, &[], Some(&asked)).await;
    assert_eq!((got.source.as_str(), got.json()["data"][1]["name"].clone()), ("api", json!("Ravi K")));
    caller.data(Method::PUT, &caller.schema("customers", "/update-by-id/101"), Some(&json!({ "name": "Ravi" }))).await;

    // The rows of a table which is three references away, and whose own answers are not kept : `deep` brings them, by the
    // schemas or by the tables its items name, a search goes by one of its columns, or MongoDB itself looks its rows up. The
    // answer goes with a change of that table, by the APIs with a schema and without one.
    let far = json!({ "find": { "_id": 1002 }, "deep": [{ "s_key": "customer_id", "deep": [{ "s_key": "city_id", "deep": ["state_id"] }] }] });
    let named = json!({ "find": { "_id": 1002 }, "deep": [{ "s_key": "customer_id", "t_col": "customers", "deep": [
        { "s_key": "city_id", "t_col": "cities", "deep": [{ "s_key": "state_id", "t_col": "states" }] }] }] });
    let by_state = json!({ "find": { "customer_id.city_id.state_id.name": "Delhi NCT" } });
    let lookup = |table: &str, column: &str, stages: Value| json!({ "$lookup": { "from": table, "localField": column, "foreignField": "_id", "as": column, "pipeline": stages } });
    let states = lookup("states", "state_id", json!([]));
    let looked_up = json!([{ "$match": { "_id": 1002 } }, lookup("customers", "customer_id", json!([lookup("cities", "city_id", json!([states]))]))]);
    let (plain, aggregate) = (caller.api("gen", "orders", "/query"), caller.schema("orders", "/aggregate"));
    let of_the_state = "/data/0/customer_id/city_id/state_id/name";
    for (address, asked, place) in [
        (&orders, &far, of_the_state),
        (&plain, &named, of_the_state),
        (&orders, &by_state, "/data/0/_id"),
        (&aggregate, &looked_up, "/data/0/customer_id/0/city_id/0/state_id/0/name"),
    ] {
        for family in ["gen", "schema"] {
            let shows = |got: &Got, state: &str| {
                assert_eq!(got.status, 200, "{}", got.text());
                let shown = got.json().pointer(place).cloned();
                if asked == &by_state {
                    assert_eq!(shown, (state == "Delhi NCT").then(|| json!(1002)), "{asked}");
                } else {
                    assert_eq!(shown, Some(json!(state)), "{asked}");
                }
            };
            caller.send(Method::POST, address, &[], Some(asked)).await;
            let kept = caller.cached(Method::POST, address, &[], Some(asked)).await;
            shows(&kept, "Delhi NCT");
            let state = caller.api(family, "states", "/update-by-id/11");
            for name in ["Delhi", "Delhi NCT"] {
                caller.data(Method::PUT, &state, Some(&json!({ "name": name }))).await;
                let got = caller.send(Method::POST, address, &[], Some(asked)).await;
                assert_eq!(got.source, "api", "{family}, {name} : {asked}");
                shows(&got, name);
            }
            caller.cached(Method::POST, address, &[], Some(asked)).await;
            // A change of a table it shows nothing of leaves it.
            let category = caller.api(family, "categories", "/update-by-id/900");
            caller.data(Method::PUT, &category, Some(&json!({ "name": "Stationery" }))).await;
            assert_eq!(
                caller.send(Method::POST, address, &[], Some(asked)).await.source,
                "cache",
                "{family} : {asked}"
            );
        }
    }

    // A custom API keeps its answers until a table it names is changed.
    let name = "kept_report";
    let settings = format!(
        "import * as T from 'types';\nlet customApi: T.ICustomApiSettingsTypes = <any>{{\n    name: '{name}',\n    path: '/{name}',\n    requestMethod: T.ERequestMethod.POST,\n    enableCaching: true,\n    resetCacheOnModificationOf: ['DB: mongodb:{}:customers'],\n    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,\n    customApiTimeoutInSeconds: 120,\n}};\nmodule.exports = customApi;\n",
        caller.database
    );
    let code =
        "async function main(g) {\n    return { at: Math.random(), asked: g.req.body };\n}\nmodule.exports = main;\n";
    panel
        .data(
            Method::POST,
            "/api/sites/functions",
            Some(&json!({ "user": user, "apiDocs": "", "functionBasicInfo": settings, "functionCode": code })),
        )
        .await;
    let report = format!("/api/custom-api/{}/{name}", caller.api_path);
    let first = caller.send(Method::POST, &report, &[], Some(&json!({ "a": 1 }))).await;
    assert_eq!((first.status, first.source.as_str()), (200, "api"), "{}", first.text());
    let again = caller.cached(Method::POST, &report, &[], Some(&json!({ "a": 1 }))).await;
    assert_eq!(first.json()["data"], again.json()["data"]);
    let other = caller.send(Method::POST, &report, &[], Some(&json!({ "a": 2 }))).await;
    assert_eq!(other.source, "api");
    assert_ne!(other.json()["data"]["at"], first.json()["data"]["at"]);
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    caller.data(Method::PUT, &caller.schema("customers", "/update-by-id/102"), Some(&json!({ "name": "Meera" }))).await;
    let after = caller.send(Method::POST, &report, &[], Some(&json!({ "a": 1 }))).await;
    assert_eq!(after.source, "api", "a change of the customers dropped the kept answers of the custom API");
    assert_ne!(after.json()["data"]["at"], first.json()["data"]["at"]);

    // Code which writes what its own answer depends on, in a sandbox : its answer is kept, the write of somebody else
    // drops it. One which was asked before that write and is answered after it is not kept.
    let name = "kept_visits";
    let settings = settings.replace("kept_report", name);
    let code = format!(
        "async function main(g) {{\n    const at = String(process.hrtime.bigint());\n    await g.sys.db.updateById({{ instance: 'mongodb', database: '{}', collection: 'customers', id: 103, updateData: {{ name: at }} }});\n    await new Promise(done => setTimeout(done, g.req.body.lasts));\n    return {{ at }};\n}}\nmodule.exports = main;\n",
        caller.database
    );
    panel
        .data(
            Method::POST,
            "/api/sites/functions",
            Some(&json!({ "user": user, "apiDocs": "", "functionBasicInfo": settings, "functionCode": code })),
        )
        .await;
    let visits = format!("/api/custom-api/{}/{name}", caller.api_path);
    let somebody = caller.schema("customers", "/update-by-id/102");
    // (The answers of an API which was saved go once more 5 seconds later : a server may have heard of it only then.)
    tokio::time::sleep(std::time::Duration::from_millis(5500)).await;
    for (lasts, meanwhile) in [(0, false), (1500, true)] {
        let asked = json!({ "lasts": lasts });
        let written = async {
            if meanwhile {
                tokio::time::sleep(std::time::Duration::from_millis(700)).await;
                caller.data(Method::PUT, &somebody, Some(&json!({ "name": "Meera" }))).await;
            }
        };
        let (first, ()) = tokio::join!(caller.send(Method::POST, &visits, &[], Some(&asked)), written);
        assert_eq!((first.status, first.source.as_str()), (200, "api"), "{}", first.text());
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        let again = caller.send(Method::POST, &visits, &[], Some(&asked)).await;
        assert_eq!(again.source, if meanwhile { "api" } else { "cache" }, "{}", again.text());
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        assert_eq!(caller.send(Method::POST, &visits, &[], Some(&asked)).await.source, "cache");
        caller.data(Method::PUT, &somebody, Some(&json!({ "name": "Meera" }))).await;
        assert_eq!(caller.send(Method::POST, &visits, &[], Some(&asked)).await.source, "api", "somebody else wrote");
    }
}
