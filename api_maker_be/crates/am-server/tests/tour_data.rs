//! The tour data of the product tour over real sockets, on every kind of database this machine has a server of : what
//! would be made, the shop made in one call, its tables used through their APIs as the steps use them (every row there,
//! a deep read down three tables, a join on the name of a customer, a master save of an order with its lines, a phone
//! kept encrypted, numbers the server counts), the facts which find it, a second call refused, and the removal of the
//! database the tour made. A database the person has takes the tour data too : never next to a table of the same name,
//! and it stays when the tour data goes.
//!
//! The test needs what a server needs (`tests/common`), and the servers of the kinds of database it tries : each kind
//! whose variable is set, as for the tests of `am-core` :
//!
//! ```sh
//! AM_TEST_MYSQL='mysql://root:scratch@127.0.0.1:33417'  AM_TEST_MARIADB='mysql://root:scratch@127.0.0.1:33418' \
//! AM_TEST_POSTGRESQL='postgres://postgres:scratch@127.0.0.1:54417/postgres' \
//!   cargo test -p am-server --test tour_data -- --nocapture
//! ```
//!
//! MongoDB is the one of the installation (`AM_TEST_MONGODB`), through the sample instance of the account.

#![allow(clippy::expect_used, reason = "a test says what it expects")]
#![allow(clippy::print_stderr, reason = "the test says what it tried")]

use std::time::Duration;

use http::Method;
use serde_json::{Value, json};

mod common;

use common::{COMMUNICATION, Installation, Panel, for_the_way, short};

/// The password of the API user every new account gets, through the settings of the test.
const API_USER_PASS: &str = "tour-data-12345";

/// The rows of each table of the shop.
const ROWS: [(&str, usize); 6] =
    [("categories", 8), ("customers", 12), ("products", 24), ("orders", 30), ("order_items", 72), ("reviews", 20)];

/// A text the panel was sent encrypted for the way (`passCommunication`), as it is.
fn from_the_way(sent: &str) -> String {
    am_crypto::passphrase::decrypt(am_crypto::passphrase::Cipher::Aes, sent, COMMUNICATION)
        .unwrap_or_else(|_| sent.to_owned())
}

/// A value of a query string : every byte but letters, digits and `-_.~` written as `%XX`.
fn encoded(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 3);
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// A route of the tour, with the token of the process : its status and its answer.
async fn tour(panel: &Panel, api_path: &str, name: &str, body: &Value) -> (u16, Value) {
    panel.ask(Method::POST, &format!("/api/sites/product-tour/{api_path}/{name}"), Some(body)).await
}

/// A kind of database the test tries : its instance, how it names the tables of the shop, and the connection string of
/// its server.
struct Tried {
    instance: &'static str,
    kind: &'static str,
    /// The schema the tables are in, in their names : `public.` on PostgreSQL.
    prefix: &'static str,
    /// The key of a row.
    key: &'static str,
    /// The database the test makes the tour data in.
    database: String,
    connection: String,
}

impl Tried {
    fn table(&self, name: &str) -> String {
        format!("{}{name}", self.prefix)
    }
}

/// The kinds of database this machine has a server of.
fn kinds(mongodb: &str) -> Vec<Tried> {
    let pid = std::process::id();
    let named = |prefix: &str| format!("{prefix}_{pid}");
    let mut found = vec![Tried {
        instance: "mongodb",
        kind: "MONGO_DB",
        prefix: "",
        key: "_id",
        database: named("tour"),
        connection: mongodb.to_owned(),
    }];
    if let Ok(server) = std::env::var("AM_TEST_MYSQL") {
        found.push(Tried {
            instance: "mysql_8",
            kind: "MYSQL_DB",
            prefix: "",
            key: "id",
            database: named("tour_my"),
            connection: server,
        });
    }
    if let Ok(server) = std::env::var("AM_TEST_MARIADB") {
        found.push(Tried {
            instance: "mariadb",
            kind: "MARIA_DB",
            prefix: "",
            key: "id",
            database: named("tour_maria"),
            connection: server.replacen("mysql://", "mariadb://", 1),
        });
    }
    if let Ok(server) = std::env::var("AM_TEST_POSTGRESQL") {
        found.push(Tried {
            instance: "postgresql",
            kind: "POSTGRE_SQL_DB",
            prefix: "public.",
            key: "id",
            database: named("tour_pg"),
            connection: server,
        });
    }
    found
}

/// The default secret names the servers of the test, and an instance of each kind uses it.
async fn instances(panel: &Panel, user: &str, kinds: &[Tried]) {
    let secret = panel
        .rows("secrets", user)
        .await
        .into_iter()
        .find(|secret| secret["isDefault"] == json!(true))
        .expect("the default secret");
    let mut code = from_the_way(secret["keysCode"].as_str().expect("its code"));
    let samples = [
        (
            "mongodb",
            "'mongodb://your_username:your_password@server_ip:server_port(27017)/?authSource=admin&replicaSet=rs0&directConnection=true'",
        ),
        ("mysql_8", "'mysql://your_username:your_password@server_ip:server_port?multipleStatements=true'"),
        ("mariadb", "'mariadb://your_username:your_password@server_ip:server_port?multipleStatements=true'"),
        ("postgresql", "'postgresql://your_username:your_password@server_ip:server_port'"),
    ];
    for kind in kinds {
        let (_, sample) = samples.iter().find(|(name, _)| *name == kind.instance).expect("a sample");
        assert!(code.contains(sample), "the secret holds {sample}");
        code = code.replace(sample, &serde_json::to_string(&kind.connection).expect("a text"));
    }
    let id = secret["_id"].as_str().expect("an id").to_owned();
    panel
        .data(Method::PUT, &format!("/api/sites/secrets/{id}"), Some(&json!({ "keysCode": for_the_way(&code) })))
        .await;
    // A new account has no instance : the instance `mongodb` is made as the accounts made before had it, with the
    // sample connection string (the sample instance of the tour).
    for kind in kinds {
        let instance = json!({
            "user": user, "name": kind.instance, "label": kind.instance, "type": kind.kind, "active": true,
            "connectionString": format!("common.connectionString.{}", kind.instance), "maxPoolConnections": 10,
        });
        panel.data(Method::POST, "/api/sites/instances", Some(&instance)).await;
    }
}

/// A call as the API user of the account : its status and its answer.
struct Caller {
    port: u16,
    token: String,
}

impl Caller {
    async fn send(&self, method: Method, path: &str, body: Option<&Value>) -> (u16, Value) {
        let bytes = body.map(|body| serde_json::to_vec(body).expect("JSON")).unwrap_or_default();
        let client = hyper_util::client::legacy::Client::builder(hyper_util::rt::TokioExecutor::new())
            .build_http::<http_body_util::Full<bytes::Bytes>>();
        let request = http::Request::builder()
            .method(method)
            .uri(format!("http://127.0.0.1:{}{path}", self.port))
            .header("content-type", "application/json")
            .header("x-am-authorization", &self.token)
            .body(http_body_util::Full::new(bytes::Bytes::from(bytes)))
            .expect("a request");
        let response = client.request(request).await.expect("the server answers");
        let status = response.status().as_u16();
        let bytes = http_body_util::BodyExt::collect(response.into_body()).await.expect("a body").to_bytes();
        (status, serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null))
    }

    /// What a call which has to succeed answers.
    async fn data(&self, method: Method, path: &str, body: Option<&Value>) -> Value {
        let (status, answer) = self.send(method.clone(), path, body).await;
        assert!(
            (200..300).contains(&status) && answer["success"] == json!(true),
            "{method} {path} : {status} {}",
            short(&answer)
        );
        answer["data"].clone()
    }

    /// The rows of a table, every one of them.
    async fn rows(&self, api: &str, more: &str) -> Vec<Value> {
        let path = format!("{api}?limit=1000{more}");
        self.data(Method::GET, &path, None).await.as_array().cloned().unwrap_or_else(|| panic!("rows of {path}"))
    }
}

/// The text of a field of a row which a database may give as a number or as a text.
fn number_of(value: &Value) -> i64 {
    value.as_i64().or_else(|| value.as_str().and_then(|text| text.parse().ok())).unwrap_or(-1)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn tour_data_is_made_used_found_and_removed_on_every_kind_of_database() {
    let more: Vec<(&str, &str)> = vec![("am__defaultCreation__apiUserPass", API_USER_PASS)];
    let Some(mut installation) = Installation::start("tour_data", &more).await else { return };
    let admin = installation.first_admin().await;
    // A person made at the very end of a server start can get two default secrets : the start is over first.
    tokio::time::sleep(Duration::from_secs(2)).await;
    let panel = &installation.panel;
    let user = admin["_id"].as_str().expect("an id").to_owned();
    let api_path = admin["apiPath"].as_str().expect("a path").to_owned();
    let mongodb = std::env::var("AM_TEST_MONGODB").expect("a MongoDB");
    let kinds = kinds(&mongodb);
    instances(panel, &user, &kinds).await;
    let (status, got) = panel
        .ask(
            Method::POST,
            &format!("/api/system-api/{api_path}/token"),
            Some(&json!({ "u": "default", "p": API_USER_PASS })),
        )
        .await;
    assert_eq!(status, 200, "{}", short(&got));
    let caller = Caller { port: installation.port, token: got["data"]["token"].as_str().expect("a token").to_owned() };

    // Every instance of a kind the tour knows is offered, the person's own first.
    let (status, plan) = tour(panel, &api_path, "tour-data", &json!({})).await;
    assert_eq!(status, 200, "{}", short(&plan));
    let offered: Vec<&str> = plan["data"]["instances"]
        .as_array()
        .expect("instances")
        .iter()
        .filter_map(|one| one["name"].as_str())
        .collect();
    assert_eq!(offered.len(), kinds.len(), "{offered:?}");
    assert_eq!(offered.last(), Some(&"mongodb"), "the sample instance comes last : {offered:?}");

    let mut tried = Vec::new();
    for kind in &kinds {
        let instance = kind.instance;
        let api = |table: &str| format!("/api/schema/{api_path}/{instance}/{}/{}", kind.database, kind.table(table));

        // What would be made : six tables, their rows, and the server answers.
        let (status, plan) = tour(panel, &api_path, "tour-data", &json!({ "instance": instance })).await;
        assert_eq!(status, 200, "{}", short(&plan));
        let plan = &plan["data"];
        assert_eq!(plan["instance"], json!(instance), "{}", short(plan));
        assert_eq!(plan["reachable"], json!(true), "{instance} : {}", short(plan));
        assert_eq!(plan["rows"], json!(166));
        let tables: Vec<&str> =
            plan["tables"].as_array().expect("tables").iter().filter_map(|one| one["name"].as_str()).collect();
        assert_eq!(tables, ROWS.map(|(table, _)| kind.table(table)).iter().map(String::as_str).collect::<Vec<_>>());
        assert!(plan["notes"].as_array().is_some_and(|notes| notes.len() == 3), "{}", short(plan));

        // Made in one call.
        let (status, added) =
            tour(panel, &api_path, "add-tour-data", &json!({ "instance": instance, "database": kind.database })).await;
        assert_eq!(status, 200, "{instance} : {}", short(&added));
        let added = &added["data"];
        assert_eq!(added["made"], json!(true), "{}", short(added));
        assert_eq!(added["rows"], json!(166), "{}", short(added));
        assert_eq!(added["pick"]["table"], json!(kind.table("customers")));
        assert_eq!(added["relationPick"]["table"], json!(kind.table("orders")));
        eprintln!("{instance} : tour data made in {} ms", added["millis"]);

        // Every row is there, through the APIs of the tables.
        for (table, count) in ROWS {
            let rows = caller.rows(&api(table), "").await;
            assert_eq!(rows.len(), count, "{instance} {table}");
        }

        // A deep read : an order, its customer, its lines, their products and the categories of those.
        let deep = encoded(
            "[{s_key:'customer_id'},{s_key:'items',isMultiple:true,deep:[{s_key:'product_id',deep:[{s_key:'category_id'}]}]}]",
        );
        let orders = caller.rows(&api("orders"), &format!("&deep={deep}")).await;
        let order = &orders[0];
        assert!(
            order["customer_id"]["email"].as_str().is_some_and(|email| email.ends_with("@example.com")),
            "{instance} : {}",
            short(order)
        );
        let lines = order["items"].as_array().unwrap_or_else(|| panic!("{instance} : lines of {}", short(order)));
        assert!(!lines.is_empty(), "{instance} : {}", short(order));
        assert!(lines[0]["product_id"]["category_id"]["name"].is_string(), "{instance} : {}", short(&lines[0]));

        // A join : the orders of a customer, by its email. Aarav ordered four times.
        let find = encoded(&json!({ "customer_id.email": "aarav.mehta@example.com" }).to_string());
        let his = caller.rows(&api("orders"), &format!("&find={find}")).await;
        assert_eq!(his.len(), 4, "{instance} : {}", short(&json!(his)));

        // The phone is kept encrypted, the email in small letters.
        let find = encoded(&json!({ "email": "aarav.mehta@example.com" }).to_string());
        let customer =
            caller.rows(&api("customers"), &format!("&find={find}")).await.into_iter().next().expect("Aarav");
        let phone = customer["phone"].as_str().unwrap_or_default();
        assert!(
            !phone.is_empty() && phone != "+91 98200 55501",
            "{instance} : the phone is stored encrypted, not {phone}"
        );

        // The server counted the numbers of the orders, from 1001.
        let mut numbers: Vec<i64> = orders.iter().map(|order| number_of(&order["order_no"])).collect();
        numbers.sort_unstable();
        assert_eq!((numbers.first(), numbers.last()), (Some(&1001), Some(&1030)), "{instance}");

        // The steps write on it : an order with its line, by one master save.
        let product = caller.rows(&api("products"), "").await.into_iter().next().expect("a product");
        let order = json!({
            "customer_id": customer[kind.key], "status": "pending", "total_cents": 1200, "created_by": "default",
            "items": [{ "product_id": product[kind.key], "quantity": 1, "unit_price_cents": 1200 }],
        });
        let saved = caller.data(Method::POST, &format!("{}/master-save", api("orders")), Some(&order)).await;
        assert_eq!(saved["status"], json!("PENDING"), "{instance} : {}", short(&saved));
        assert_eq!(caller.rows(&api("order_items"), "").await.len(), 73, "{instance}");

        // The facts find it : a step of the tour reads them.
        let (_, state) = tour(panel, &api_path, "state", &json!({ "facts": true })).await;
        let facts = &state["data"]["facts"];
        let group = facts["tourData"]
            .as_array()
            .and_then(|groups| groups.iter().find(|group| group["instance"] == json!(instance)).cloned());
        let group = group.unwrap_or_else(|| panic!("{instance} : {}", short(facts)));
        assert_eq!((group["database"].clone(), group["made"].clone()), (json!(kind.database), json!(true)));
        assert_eq!(group["tables"].as_array().map(Vec::len), Some(6));
        let marked = facts["tables"]
            .as_array()
            .expect("tables")
            .iter()
            .filter(|table| table["instance"] == json!(instance) && table["tour"] == json!(true))
            .count();
        assert_eq!(marked, 6, "{instance} : {}", short(facts));
        assert_eq!(
            facts["counts"]["tables"]["own"],
            json!(0),
            "tour data is no table of the person's own : {}",
            short(facts)
        );

        // Twice : refused, nothing written over.
        let (status, again) =
            tour(panel, &api_path, "add-tour-data", &json!({ "instance": instance, "database": kind.database })).await;
        assert_eq!(status, 400, "{}", short(&again));
        assert!(short(&again).contains("already"), "{}", short(&again));

        // Removed : the database went with it, since the tour made it.
        let (status, removed) = tour(panel, &api_path, "remove-tour-data", &json!({ "instance": instance })).await;
        assert_eq!(status, 200, "{}", short(&removed));
        let removed = &removed["data"];
        assert_eq!(removed["failed"], json!([]), "{instance} : {}", short(removed));
        assert_eq!(removed["removed"][0]["databaseRemoved"], json!(true), "{instance} : {}", short(removed));
        assert_eq!(removed["removed"][0]["tables"], json!(6));
        let (_, plan) = tour(panel, &api_path, "tour-data", &json!({ "instance": instance })).await;
        let databases = plan["data"]["databases"].as_array().cloned().unwrap_or_default();
        assert!(!databases.contains(&json!(kind.database)), "{instance} : {}", short(&plan));
        assert!(plan["data"]["found"].as_array().is_some_and(Vec::is_empty), "{}", short(&plan));
        tried.push(instance);
    }

    // A database the person has : tables of the same names are never written over, its own tables stay, and so does it.
    let mongo = &kinds[0];
    let mine = format!("mine_{}", std::process::id());
    let designer = format!("/api/sites/instances/{api_path}/table-designer/{}/run-script", mongo.instance);
    let script = |script: &str| json!({ "database": mine, "script": script, "stopOnError": true });
    panel
        .data(Method::POST, &designer, Some(&script("db.createCollection('orders');\ndb.createCollection('notes');")))
        .await;
    let body = json!({ "instance": mongo.instance, "database": mine, "existing": true });
    let (status, clash) = tour(panel, &api_path, "add-tour-data", &body).await;
    assert_eq!(status, 400, "{}", short(&clash));
    assert!(short(&clash).contains("orders"), "{}", short(&clash));
    panel.data(Method::POST, &designer, Some(&script("db.orders.drop();"))).await;
    let (status, added) = tour(panel, &api_path, "add-tour-data", &body).await;
    assert_eq!(status, 200, "{}", short(&added));
    assert_eq!(added["data"]["made"], json!(false), "{}", short(&added));
    let (_, removed) =
        tour(panel, &api_path, "remove-tour-data", &json!({ "instance": mongo.instance, "database": mine })).await;
    assert_eq!(removed["data"]["removed"][0]["databaseRemoved"], json!(false), "{}", short(&removed));
    let listed = panel
        .data(
            Method::POST,
            &format!("/api/sites/instances/{api_path}/get-collections"),
            Some(&json!([{ "instanceName": mongo.instance, "database": mine }])),
        )
        .await;
    let names: Vec<String> = listed
        .as_array()
        .expect("lists")
        .iter()
        .flat_map(|list| list.as_array().cloned().unwrap_or_default())
        .filter_map(|each| each["name"].as_str().map(str::to_owned))
        .collect();
    assert_eq!(names, ["notes"], "the database of the person keeps its own collection, and only it");
    panel.data(Method::POST, &designer, Some(&script("db.dropDatabase();"))).await;

    eprintln!("tour data made, used and removed on : {}", tried.join(", "));
    installation.end().await;
}
