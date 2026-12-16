//! `deep` names a column, and the rows it refers to come in its place : their table is the one the schema says the
//! column refers to, and they are found by the primary key of that table, whatever the key is called and whatever path
//! leads to the column (a reference filled before, an object of the row, the objects of a list). A virtual field which
//! names neither column it links by links the primary key of its row to the one column of its rows which refers back.
//! Through a whole server on MongoDB, as an application calls it :
//!
//! - the categories of the sample shop, with the schema the panel writes for them from their documents (`get-schema`) :
//!   a category under another one names it in `parent_category`, the others have no such field ;
//! - places whose keys have names of their own : a city is in a state (`code`), a state in a country (`iso`) ;
//! - 1,500 products of the categories : more than a bunch of rows of a stream.
//!
//! The test needs what a server needs (`tests/common`) : `AM_TEST_MONGODB` (the tables are in a database of their own on
//! that server), `AM_TEST_REDIS` and `AM_TEST_SANDBOX_DOCKER`.
//!
//! ```sh
//! AM_TEST_MONGODB='mongodb://127.0.0.1:27197/am_test_all?replicaSet=rs0&directConnection=true' \
//!   AM_TEST_REDIS=127.0.0.1:6497 AM_TEST_SANDBOX_DOCKER=1 \
//!   cargo test -p am-server --test deep_keys_and_virtual_links -- --nocapture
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
const API_USER_PASS: &str = "deep-keys-12345";
/// How many products there are : rows of two bunches of a stream.
const PRODUCTS: usize = 1500;

/// The categories of the sample shop of Launchpad (`internal/sampledata/shop/mongodb-categories.json`) : the id, the
/// name, and the category above it.
const CATEGORIES: [(&str, &str, Option<&str>); 12] = [
    ("65a000010000000000000001", "Electronics", None),
    ("65a000010000000000000002", "Phones", Some("65a000010000000000000001")),
    ("65a000010000000000000003", "Laptops", Some("65a000010000000000000001")),
    ("65a000010000000000000004", "Audio", Some("65a000010000000000000001")),
    ("65a000010000000000000005", "Home & Kitchen", None),
    ("65a000010000000000000006", "Cookware", Some("65a000010000000000000005")),
    ("65a000010000000000000007", "Furniture", Some("65a000010000000000000005")),
    ("65a000010000000000000008", "Clothing", None),
    ("65a000010000000000000009", "Footwear", Some("65a000010000000000000008")),
    ("65a00001000000000000000a", "Books", None),
    ("65a00001000000000000000b", "Sports", None),
    ("65a00001000000000000000c", "Toys", None),
];

/// The categories the products are in : the ones with categories under them.
const OF_PRODUCTS: [&str; 3] = ["65a000010000000000000001", "65a000010000000000000005", "65a000010000000000000008"];

/// What came back of a request.
struct Got {
    status: u16,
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
    /// The path of an API of a table, below `/api/schema`.
    fn schema(&self, table: &str, rest: &str) -> String {
        format!("/api/schema/{}/mongodb/{}/{table}{rest}", self.api_path, self.database)
    }

    async fn send(&self, method: Method, path: &str, body: Option<&Value>) -> Got {
        let bytes = body.map(|body| serde_json::to_vec(body).expect("JSON")).unwrap_or_default();
        let request = http::Request::builder()
            .method(method)
            .uri(format!("{}{path}", self.base))
            .header("content-type", "application/json")
            .header("x-am-authorization", &self.token)
            .body(Full::new(Bytes::from(bytes)))
            .expect("a request");
        let response = self.client.request(request).await.expect("the server answers");
        let status = response.status().as_u16();
        let body = response.into_body().collect().await.expect("a body").to_bytes().to_vec();
        Got { status, body }
    }

    /// The data of a call which has to work : no error, not even one of `deep`.
    async fn data(&self, method: Method, path: &str, body: Option<&Value>) -> Value {
        let got = self.send(method.clone(), path, body).await;
        let mut answer = got.json();
        let no_errors = match answer.get("errors") {
            None | Some(Value::Null) => true,
            Some(Value::Array(errors)) => errors.is_empty(),
            Some(_) => false,
        };
        // A save answers 201.
        assert!(
            (200..300).contains(&got.status) && answer["success"] == json!(true) && no_errors,
            "{method} {path} {body:?} : {} {}",
            got.status,
            short(&answer)
        );
        answer["data"].take()
    }

    /// The rows of a call which has to work.
    async fn rows(&self, method: Method, path: &str, body: Option<&Value>) -> Vec<Value> {
        let data = self.data(method, path, body).await;
        data.as_array().cloned().unwrap_or_else(|| panic!("{path} : a list, not {}", short(&data)))
    }

    /// The rows of a query of the API of a schema.
    async fn query(&self, table: &str, body: &Value) -> Vec<Value> {
        self.rows(Method::POST, &self.schema(table, "/query"), Some(body)).await
    }
}

/// The row with a value at a key.
fn row<'r>(rows: &'r [Value], key: &str, value: &Value) -> &'r Value {
    rows.iter().find(|row| &row[key] == value).unwrap_or_else(|| panic!("no row with {key} {value} in {rows:?}"))
}

/// The category of a name.
fn category<'r>(rows: &'r [Value], name: &str) -> &'r Value {
    row(rows, "name", &json!(name))
}

/// The names of the rows of a list.
fn names(list: &Value) -> Vec<String> {
    let mut names: Vec<String> = list
        .as_array()
        .unwrap_or_else(|| panic!("a list, not {list}"))
        .iter()
        .map(|item| item["name"].as_str().unwrap_or_default().to_owned())
        .collect();
    names.sort_unstable();
    names
}

/// `%` escapes of a value of a query string.
fn encoded(text: &str) -> String {
    text.bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (byte as char).to_string(),
            other => format!("%{other:02X}"),
        })
        .collect()
}

/// The schema code of a table.
fn code(columns: &str) -> String {
    format!(
        "import {{ EType, ISchemaType, ISchemaProperty }} from 'types';\nconst schema: ISchemaType = {{\n{columns}}};\nmodule.exports = {{ schema }};\n"
    )
}

/// The places : their schemas and their rows. No reference names the column it refers to.
fn places() -> Vec<(&'static str, String, Vec<Value>)> {
    let state = "<ISchemaProperty>{ __type: EType.string, collection: 'states' }";
    vec![
        (
            "countries",
            code(
                "    _id: <ISchemaProperty>{ __type: EType.objectId },\n    iso: <ISchemaProperty>{ __type: EType.string, isPrimaryKey: true },\n    name: <ISchemaProperty>{ __type: EType.string },\n",
            ),
            vec![json!({ "iso": "IN", "name": "India" }), json!({ "iso": "US", "name": "United States" })],
        ),
        (
            "states",
            code(
                "    _id: <ISchemaProperty>{ __type: EType.objectId },\n    code: <ISchemaProperty>{ __type: EType.string, isPrimaryKey: true },\n    name: <ISchemaProperty>{ __type: EType.string },\n    country: <ISchemaProperty>{ __type: EType.string, collection: 'countries' },\n",
            ),
            vec![
                json!({ "code": "GJ", "name": "Gujarat", "country": "IN" }),
                json!({ "code": "MH", "name": "Maharashtra", "country": "IN" }),
                json!({ "code": "CA", "name": "California", "country": "US" }),
            ],
        ),
        (
            "cities",
            code(&format!(
                "    _id: <ISchemaProperty>{{ __type: EType.number, isPrimaryKey: true }},\n    name: <ISchemaProperty>{{ __type: EType.string }},\n    state: {state},\n    address: {{\n        street: <ISchemaProperty>{{ __type: EType.string }},\n        state: {state},\n    }},\n    stops: [{{\n        minutes: <ISchemaProperty>{{ __type: EType.number }},\n        state: {state},\n    }}],\n"
            )),
            vec![
                json!({ "_id": 1, "name": "Ahmedabad", "state": "GJ", "address": { "street": "CG Road", "state": "GJ" },
                        "stops": [{ "minutes": 5, "state": "MH" }, { "minutes": 9, "state": "GJ" }] }),
                json!({ "_id": 2, "name": "Pune", "state": "MH", "address": { "street": "FC Road", "state": "MH" }, "stops": [] }),
                json!({ "_id": 3, "name": "San Jose", "state": "CA", "address": { "street": "1st St", "state": "CA" },
                        "stops": [{ "minutes": 3, "state": "CA" }] }),
                // A state which is not there, and no state at all.
                json!({ "_id": 4, "name": "Atlantis", "state": "ZZ" }),
                json!({ "_id": 5, "name": "Nowhere" }),
            ],
        ),
    ]
}

#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn deep_finds_tables_and_keys_by_itself_at_any_depth_and_links_virtual_fields() {
    let more = [
        ("am__defaultCreation__apiUserPass", API_USER_PASS),
        // Sandbox images of its own : the server removes the images of its repository no account of its database asks
        // for, and the other servers of the machine use the default one.
        ("am__sandbox__imageName__sandboxNode", "am/sandbox-deep-test-node"),
    ];
    let Some(mut installation) = Installation::start("deep_keys", &more).await else { return };
    let admin = installation.first_admin().await;
    let panel = &installation.panel;
    let user = admin["_id"].as_str().expect("an id").to_owned();
    panel.mongodb_instance(&user).await;
    let api_path = admin["apiPath"].as_str().expect("a path").to_owned();
    let mongodb = std::env::var("AM_TEST_MONGODB").expect("a MongoDB");
    let database = format!("am_deep_keys_{}", std::process::id());

    // The sample instance of MongoDB is the server of the test.
    let secret = panel
        .rows("secrets", &user)
        .await
        .into_iter()
        .find(|secret| secret["isDefault"] == json!(true))
        .expect("the default secret");
    let secret_code = am_crypto::passphrase::decrypt(
        am_crypto::passphrase::Cipher::Aes,
        secret["keysCode"].as_str().expect("its code"),
        COMMUNICATION,
    )
    .expect("the code of the secret");
    let sample = "'mongodb://your_username:your_password@server_ip:server_port(27017)/?authSource=admin&replicaSet=rs0&directConnection=true'";
    assert!(secret_code.contains(sample), "the secret holds {sample}");
    let secret_code = secret_code.replace(sample, &serde_json::to_string(&mongodb).expect("a text"));
    let id = secret["_id"].as_str().expect("an id");
    panel
        .data(Method::PUT, &format!("/api/sites/secrets/{id}"), Some(&json!({ "keysCode": for_the_way(&secret_code) })))
        .await;

    // The rows, written behind the back of the server.
    let client = installation.mongodb().await;
    let tables_of_the_test = client.database(&database);
    tables_of_the_test.drop().await.expect("the database of the test starts empty");
    let oid = |hex: &str| bson::oid::ObjectId::parse_str(hex).expect("an id");
    let categories: Vec<bson::Document> = CATEGORIES
        .iter()
        .map(|(id, name, parent)| {
            let mut category = bson::doc! { "_id": oid(id), "name": *name };
            if let Some(parent) = parent {
                category.insert("parent_category", oid(parent));
            }
            category
        })
        .collect();
    tables_of_the_test.collection::<bson::Document>("categories").insert_many(categories).await.expect("the rows");
    let products: Vec<bson::Document> = (0..PRODUCTS)
        .map(|n| bson::doc! { "name": format!("Product {n:04}"), "n": i64::try_from(n).expect("a number"), "category": oid(OF_PRODUCTS[n % 3]) })
        .collect();
    tables_of_the_test.collection::<bson::Document>("products").insert_many(products).await.expect("the rows");
    for (table, _, rows) in places() {
        let documents: Vec<bson::Document> = rows
            .iter()
            .filter_map(|row| match am_value::json::parse(&row.to_string()) {
                Ok(bson::Bson::Document(document)) => Some(document),
                _ => None,
            })
            .collect();
        tables_of_the_test.collection::<bson::Document>(table).insert_many(documents).await.expect("the rows");
    }

    // The schema of the categories : the one the panel writes from their documents, with two virtual fields which name
    // no column to link by. Some categories have no `parent_category` : it refers to the categories all the same.
    let generated = panel
        .data(Method::GET, &format!("/api/sites/instances/{api_path}/mongodb/{database}/categories/get-schema"), None)
        .await;
    let generated = generated["fieldsString"].as_str().expect("the code of a schema").to_owned();
    assert!(
        generated.contains("parent_category: <ISchemaProperty>{\n        __type: EType.objectId,\n        collection: \"categories\"\n    }"),
        "{generated}"
    );
    let virtual_of = |table: &str| json!({ "__type": "objectId", "isVirtualField": true, "collection": table });
    let schemas = [
        (
            "categories",
            generated,
            json!([{ "path": "children", "value": virtual_of("categories") }, { "path": "products", "value": virtual_of("products") }]),
        ),
        (
            "products",
            code(
                "    _id: <ISchemaProperty>{ __type: EType.objectId, isPrimaryKey: true },\n    name: <ISchemaProperty>{ __type: EType.string },\n    n: <ISchemaProperty>{ __type: EType.number },\n    category: <ISchemaProperty>{ __type: EType.objectId, collection: 'categories' },\n",
            ),
            json!([]),
        ),
    ];
    let places_schemas = places().into_iter().map(|(table, schema, _)| (table, schema, json!([])));
    for (table, schema, overrides) in schemas.into_iter().chain(places_schemas) {
        panel
            .data(
                Method::POST,
                "/api/sites/schemas?__runningFromTestCase=true",
                Some(&json!({
                    "instanceName": "mongodb", "databaseName": database, "collectionName": table,
                    "propertiesCode": schema, "user": user, "overrides": overrides,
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
        api_path,
        database: database.clone(),
    };

    the_column_names_its_table(&caller).await;
    eprintln!("a column which names its table : done");
    paths_find_the_keys_of_their_tables(&caller).await;
    eprintln!("keys at any depth : done");
    virtual_fields_link_by_themselves(&caller).await;
    eprintln!("virtual fields : done");
    every_api_which_takes_deep(&caller).await;
    eprintln!("every API : done");

    tables_of_the_test.drop().await.expect("the database of the test is removed");
    installation.end().await;
}

/// The call of a get all as the API Testing page of the panel sends it : every parameter, most of them empty.
async fn the_column_names_its_table(caller: &Caller) {
    let path =
        caller.schema("categories", "?find=&skip=&limit=1000&sort=&select=&deep=parent_category&getTotalCount=false");
    let rows = caller.rows(Method::GET, &path, None).await;
    assert_eq!(rows.len(), CATEGORIES.len());
    // The category above each one, read by the key of the categories. The ones on top have none.
    assert_eq!(category(&rows, "Phones")["parent_category"]["name"], json!("Electronics"));
    assert_eq!(category(&rows, "Phones")["parent_category"]["_id"], json!("65a000010000000000000001"));
    assert_eq!(category(&rows, "Footwear")["parent_category"]["name"], json!("Clothing"));
    assert!(category(&rows, "Toys").get("parent_category").is_none(), "{}", category(&rows, "Toys"));

    // Two levels : the category above the one above.
    let rows = caller
        .rows(Method::GET, &caller.schema("categories", "?deep=parent_category,parent_category.parent_category"), None)
        .await;
    assert_eq!(category(&rows, "Phones")["parent_category"]["name"], json!("Electronics"));
    let nested = encoded(r#"[{"s_key":"parent_category","deep":["parent_category"]}]"#);
    let rows = caller.rows(Method::GET, &caller.schema("categories", &format!("?deep={nested}")), None).await;
    assert_eq!(category(&rows, "Cookware")["parent_category"]["name"], json!("Home & Kitchen"));
}

/// The keys of the places have names of their own : each table is read by its own key, at any depth.
async fn paths_find_the_keys_of_their_tables(caller: &Caller) {
    let id = |n: i64| json!(n);
    // The first level.
    let rows = caller.rows(Method::GET, &caller.schema("cities", "?deep=state&sort=_id"), None).await;
    assert_eq!(row(&rows, "_id", &id(1))["state"]["name"], json!("Gujarat"));
    assert_eq!(row(&rows, "_id", &id(4))["state"], json!("ZZ"));
    assert!(row(&rows, "_id", &id(5)).get("state").is_none());

    // The country of the state : read by the key of the countries (it was the key of the states : `AM_00066`).
    for deep in [
        "state,state.country",
        r#"[{"s_key":"state","deep":["country"]}]"#,
        r#"[{"s_key":"state","deep":[{"s_key":"country"}]}]"#,
    ] {
        let rows = caller
            .rows(Method::GET, &caller.schema("cities", &format!("?sort=_id&deep={}", encoded(deep))), None)
            .await;
        let ahmedabad = row(&rows, "_id", &id(1));
        assert_eq!(
            ahmedabad["state"]["country"],
            json!({ "_id": ahmedabad["state"]["country"]["_id"], "iso": "IN", "name": "India" }),
            "{deep}"
        );
        assert_eq!(row(&rows, "_id", &id(3))["state"]["country"]["name"], json!("United States"), "{deep}");
        assert_eq!(row(&rows, "_id", &id(4))["state"], json!("ZZ"), "{deep}");
    }

    // Through an object of the row, and through the objects of a list : read by the key of the states.
    let rows = caller.query("cities", &json!({ "deep": ["address.state", "stops.state"], "sort": { "_id": 1 } })).await;
    let ahmedabad = row(&rows, "_id", &id(1));
    assert_eq!(ahmedabad["address"]["state"]["name"], json!("Gujarat"));
    assert_eq!(ahmedabad["address"]["street"], json!("CG Road"));
    assert_eq!(ahmedabad["stops"][0]["state"]["name"], json!("Maharashtra"));
    assert_eq!(ahmedabad["stops"][1]["state"]["name"], json!("Gujarat"));
    assert_eq!(ahmedabad["stops"][1]["minutes"], json!(9));
    assert_eq!(row(&rows, "_id", &id(3))["stops"][0]["state"]["code"], json!("CA"));
    // ... and further, through them.
    let rows = caller
        .query("cities", &json!({ "deep": ["address.state", "address.state.country"], "sort": { "_id": 1 } }))
        .await;
    assert_eq!(row(&rows, "_id", &id(2))["address"]["state"]["country"]["name"], json!("India"));

    // An item which selects some columns of its rows : the column the item after it goes through is read too.
    let selected = json!([{ "s_key": "state", "select": "name" }, "state.country"]);
    let rows = caller.query("cities", &json!({ "deep": selected, "sort": { "_id": 1 } })).await;
    let state = &row(&rows, "_id", &id(1))["state"];
    assert_eq!(
        (state["name"].clone(), state["country"]["name"].clone()),
        (json!("Gujarat"), json!("India")),
        "{state}"
    );

    // What the item names counts first.
    let named = json!([{ "s_key": "state", "deep": [{ "s_key": "country", "t_key": "name" }] }]);
    let rows = caller.query("cities", &json!({ "deep": named, "sort": { "_id": 1 } })).await;
    assert_eq!(row(&rows, "_id", &id(1))["state"]["country"], json!("IN"), "the ids are no names of countries");
}

/// The virtual fields of the categories name no column to link by : the key of the category, and the column of the
/// rows which refers to the categories.
async fn virtual_fields_link_by_themselves(caller: &Caller) {
    let children = json!({ "s_key": "children", "isMultiple": true });
    let rows = caller.query("categories", &json!({ "deep": [children] })).await;
    assert_eq!(names(&category(&rows, "Electronics")["children"]), ["Audio", "Laptops", "Phones"]);
    assert_eq!(names(&category(&rows, "Home & Kitchen")["children"]), ["Cookware", "Furniture"]);
    // A category nothing is under keeps no field.
    assert!(category(&rows, "Phones").get("children").is_none(), "{}", category(&rows, "Phones"));

    // The products of each category, and one only without `isMultiple`.
    let rows = caller
        .query("categories", &json!({ "deep": [{ "s_key": "products", "isMultiple": true, "select": "n" }] }))
        .await;
    let of_electronics = category(&rows, "Electronics")["products"].as_array().expect("its products").len();
    assert_eq!(of_electronics, PRODUCTS / 3);
    assert!(category(&rows, "Books").get("products").is_none());
    let rows = caller.query("categories", &json!({ "deep": ["products"] })).await;
    assert_eq!(category(&rows, "Clothing")["products"]["category"], json!("65a000010000000000000008"));

    // Below a reference : the categories beside each category, and the products of the category of a product.
    let siblings = json!([{ "s_key": "parent_category", "deep": [{ "s_key": "children", "isMultiple": true }] }]);
    let rows = caller.query("categories", &json!({ "deep": siblings })).await;
    assert_eq!(names(&category(&rows, "Footwear")["parent_category"]["children"]), ["Footwear"]);
    let rows = caller
        .query(
            "categories",
            &json!({ "deep": ["parent_category", { "s_key": "parent_category.children", "isMultiple": true }] }),
        )
        .await;
    assert_eq!(names(&category(&rows, "Audio")["parent_category"]["children"]), ["Audio", "Laptops", "Phones"]);
    let deep = json!(["category", { "s_key": "category.children", "isMultiple": true }]);
    let rows = caller.query("products", &json!({ "deep": deep, "limit": 3, "sort": { "n": 1 } })).await;
    assert_eq!(names(&rows[0]["category"]["children"]), ["Audio", "Laptops", "Phones"]);
    assert_eq!(names(&rows[2]["category"]["children"]), ["Footwear"]);
}

/// The APIs which take `deep` : by id, a query, a stream of two bunches, and the writes.
async fn every_api_which_takes_deep(caller: &Caller) {
    // By its id.
    let deep = encoded(r#"[{"s_key":"state","deep":["country"]}]"#);
    let one = caller.data(Method::GET, &caller.schema("cities", &format!("/get-by-id/1?deep={deep}")), None).await;
    assert_eq!(one["state"]["country"]["iso"], json!("IN"));
    let children = encoded(r#"[{"s_key":"children","isMultiple":true}]"#);
    let one = caller
        .data(
            Method::GET,
            &caller.schema("categories", &format!("/get-by-id/65a000010000000000000005?deep={children}")),
            None,
        )
        .await;
    assert_eq!(names(&one["children"]), ["Cookware", "Furniture"]);

    // A stream of two bunches : the rows of the second one get their references too, the virtual field below a
    // reference as well (what the first bunch found of it is noted in the item).
    let stream = caller.schema("products", "/query-stream");
    let body =
        json!({ "sort": { "n": 1 }, "deep": ["category", { "s_key": "category.children", "isMultiple": true }] });
    let got = caller.send(Method::POST, &stream, Some(&body)).await;
    assert_eq!(got.status, 200, "{}", got.text().chars().take(1500).collect::<String>());
    let answer: Value =
        serde_json::from_slice(&got.body).unwrap_or_else(|error| panic!("one JSON ({error}) : {}", got.text()));
    let rows = answer["data"].as_array().expect("the rows");
    assert_eq!(rows.len(), PRODUCTS);
    for (n, product) in rows.iter().enumerate() {
        let expected = match n % 3 {
            0 => vec!["Audio", "Laptops", "Phones"],
            1 => vec!["Cookware", "Furniture"],
            _ => vec!["Footwear"],
        };
        assert_eq!(names(&product["category"]["children"]), expected, "product {n}");
    }

    // The writes answer the rows they wrote with their references.
    let saved = caller
        .data(
            Method::POST,
            &caller.schema("cities", "/save-single-or-multiple?deep=state,state.country"),
            Some(&json!({ "_id": 6, "name": "Surat", "state": "GJ" })),
        )
        .await;
    let saved = saved.as_array().and_then(|rows| rows.first()).cloned().unwrap_or(saved);
    assert_eq!(saved["state"]["country"]["name"], json!("India"), "{saved}");
    let updated = caller
        .data(
            Method::PUT,
            &caller.schema("cities", &format!("/update-by-id/6?deep={}", encoded("state,state.country"))),
            Some(&json!({ "state": "CA" })),
        )
        .await;
    assert_eq!(updated["state"]["country"]["iso"], json!("US"), "{updated}");
}
