//! The tour data of the product tour over real sockets, on every kind of database this machine has a server of : what
//! would be made, the shop made in one call, its tables used through their APIs as the steps use them (every row there,
//! a deep read down three tables, a join on the name of a customer, a master save of an order with its lines, a phone
//! kept encrypted, numbers the server counts), the facts which find it, a second call refused, and the removal of the
//! database the tour made. A database the person has takes the tour data too : never next to a table of the same name,
//! and it stays when the tour data goes. A table of the person with the name of one of the tour never goes with it. A
//! connection string of PostgreSQL which names a database works in that one, whatever a call asks for : the tour data is
//! made there or not at all.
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

    /// Two scripts, each with the database it runs in : a table of the person in the place of the reviews of the tour,
    /// and the end of the database.
    fn scripts(&self) -> [(String, String); 2] {
        let name = &self.database;
        let (swap, outside, drop) = match self.kind {
            "MONGO_DB" => {
                ("db.reviews.drop();\ndb.createCollection('reviews');", name.as_str(), "db.dropDatabase();".to_owned())
            }
            "POSTGRE_SQL_DB" => (
                "DROP TABLE public.reviews;\nCREATE TABLE public.reviews (id integer PRIMARY KEY);",
                "postgres",
                format!("DROP DATABASE {name} WITH (FORCE);"),
            ),
            _ => (
                "DROP TABLE reviews;\nCREATE TABLE reviews (id INT PRIMARY KEY);",
                name.as_str(),
                format!("DROP DATABASE {name};"),
            ),
        };
        [(name.clone(), swap.to_owned()), (outside.to_owned(), drop)]
    }
}

/// The server of PostgreSQL of this machine, without the database its connection string names.
fn postgresql() -> Option<String> {
    let server = std::env::var("AM_TEST_POSTGRESQL").ok()?;
    let address = server.rsplit_once('/').filter(|(before, _)| !before.ends_with('/'));
    Some(address.map_or(server.as_str(), |(before, _)| before).to_owned())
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
    if let Some(connection) = postgresql() {
        found.push(Tried {
            instance: "postgresql",
            kind: "POSTGRE_SQL_DB",
            prefix: "public.",
            key: "id",
            database: named("tour_pg"),
            connection,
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

/// Writes another connection string into the default secret, in the place of one.
async fn reconnect(panel: &Panel, user: &str, before: &str, after: &str) {
    let secrets = panel.rows("secrets", user).await;
    let secret = secrets.iter().find(|secret| secret["isDefault"] == json!(true)).expect("the default secret");
    let code = from_the_way(secret["keysCode"].as_str().expect("its code"));
    let quoted = |text: &str| serde_json::to_string(text).expect("a text");
    assert_eq!(code.matches(&quoted(before)).count(), 1, "the secret holds {before}");
    let code = code.replace(&quoted(before), &quoted(after));
    let path = format!("/api/sites/secrets/{}", secret["_id"].as_str().expect("an id"));
    panel.data(Method::PUT, &path, Some(&json!({ "keysCode": for_the_way(&code) }))).await;
}

/// What an account does with the tour, and with its servers beside it.
struct OnServer<'a> {
    panel: &'a Panel,
    api_path: String,
}

impl OnServer<'_> {
    async fn tour(&self, name: &str, body: Value) -> (u16, Value) {
        tour(self.panel, &self.api_path, name, &body).await
    }

    /// Runs a script in a database, every statement of it : what each gave.
    async fn run(&self, instance: &str, database: &str, script: &str) -> Vec<Value> {
        let path = format!("/api/sites/instances/{}/table-designer/{instance}/run-script", self.api_path);
        let body = json!({ "database": database, "script": script, "stopOnError": true });
        let report = self.panel.data(Method::POST, &path, Some(&body)).await;
        assert_eq!(report["failed"], json!(0), "{script} : {}", short(&report));
        report["statements"].as_array().cloned().unwrap_or_default()
    }

    /// The names of the tables an instance finds in a database, sorted.
    async fn tables(&self, instance: &str, database: &str) -> Vec<String> {
        let path = format!("/api/sites/instances/{}/get-collections", self.api_path);
        let body = json!([{ "instanceName": instance, "database": database }]);
        let listed = self.panel.data(Method::POST, &path, Some(&body)).await;
        let lists = listed.as_array().expect("lists").iter().filter_map(Value::as_array).flatten();
        let mut names: Vec<String> = lists.filter_map(|one| one["name"].as_str().map(str::to_owned)).collect();
        names.sort_unstable();
        names
    }

    /// The databases of the server of [`FREE`].
    async fn databases(&self) -> Vec<Value> {
        let (_, plan) = self.tour("tour-data", json!({ "instance": FREE })).await;
        plan["data"]["databases"].as_array().cloned().unwrap_or_else(|| panic!("{}", short(&plan)))
    }

    /// Removes the tour data of an instance : what was removed of it, and what could not be.
    async fn remove(&self, instance: &str) -> (Value, Value) {
        let (status, answer) = self.tour("remove-tour-data", json!({ "instance": instance })).await;
        assert_eq!(status, 200, "{}", short(&answer));
        (answer["data"]["removed"].clone(), answer["data"]["failed"].clone())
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

        // Once more, and a table of the person has the name of one of the tour by the time it is removed : the tables of
        // the tour go, this one stays, and so does the database.
        let account = OnServer { panel, api_path: api_path.clone() };
        let body = json!({ "instance": instance, "database": kind.database });
        let (status, added) = account.tour("add-tour-data", body).await;
        assert_eq!(status, 200, "{instance} : {}", short(&added));
        let [(inside, swap), (outside, drop)] = kind.scripts();
        account.run(instance, &inside, &swap).await;
        let (removed, failed) = account.remove(instance).await;
        assert_eq!(failed, json!([]), "{instance}");
        let done = &removed[0];
        assert_eq!((&done["tables"], &done["databaseRemoved"]), (&json!(5), &json!(false)), "{instance} : {done}");
        let why = done["why"].as_str().unwrap_or_default();
        assert!(why.contains("holds tables of yours") && why.contains(&kind.table("reviews")), "{instance} : {why}");
        assert_eq!(account.tables(instance, &kind.database).await, [kind.table("reviews")], "{instance}");
        account.run(instance, &outside, &drop).await;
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

/// An instance of PostgreSQL whose calls work in the database they ask for.
const FREE: &str = "postgresql";
/// One whose connection string names a database. (The secret of a new account has a place for one connection string of
/// PostgreSQL : this one is in the place of another.)
const BOUND: &str = "mysql_8";

/// A connection string of PostgreSQL which names a database works in that one, whatever a call asks for. The tour
/// offers that database alone, and makes nothing when it is asked for another one. When a connection string comes to
/// name a database once the tour data is there, the tables of the person in it are none of the tour, whatever their
/// names ; the ones the tour made there, as it did before it knew, go.
#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn tour_data_is_where_a_connection_string_of_postgresql_leads() {
    let Some(address) = postgresql() else { return };
    let Some(mut installation) = Installation::start("tour_data_named", &[]).await else { return };
    let admin = installation.first_admin().await;
    // A person made at the very end of a server start can get two default secrets : the start is over first.
    tokio::time::sleep(Duration::from_secs(2)).await;
    let panel = &installation.panel;
    let user = admin["_id"].as_str().expect("an id").to_owned();
    let account = OnServer { panel, api_path: admin["apiPath"].as_str().expect("a path").to_owned() };
    let [mine, old, other] = ["mine", "old", "other"].map(|name| format!("tour_{name}_{}", std::process::id()));
    let named = format!("{address}/{mine}");
    let instance = |instance, connection: &str| Tried {
        instance,
        kind: "POSTGRE_SQL_DB",
        prefix: "public.",
        key: "id",
        database: String::new(),
        connection: connection.to_owned(),
    };
    // (Not the text the other instance comes to have : each is found by it in the secret.)
    let bound = format!("{named}?sslmode=disable");
    instances(panel, &user, &[instance(FREE, &address), instance(BOUND, &bound)]).await;
    account.run(FREE, "postgres", &format!("CREATE DATABASE {mine};")).await;
    account.run(FREE, &mine, "CREATE TABLE public.notes (id integer PRIMARY KEY);").await;

    // One database is offered, the one the connection string names, and it is no new one.
    let (_, plan) = account.tour("tour-data", json!({ "instance": BOUND })).await;
    let plan = &plan["data"];
    assert_eq!(plan["connectsTo"], json!(mine), "{}", short(plan));
    assert_eq!((&plan["database"], &plan["taken"]), (&json!(mine), &json!(true)), "{}", short(plan));
    assert_eq!(plan["databases"], json!([mine]), "{}", short(plan));
    let (_, plan) = account.tour("tour-data", json!({ "instance": FREE })).await;
    let plan = &plan["data"];
    assert_eq!((&plan["connectsTo"], &plan["database"]), (&Value::Null, &json!("tour_shop")), "{}", short(plan));
    assert!(plan["databases"].as_array().is_some_and(|databases| databases.len() > 1), "{}", short(plan));

    // Asked for a new database : nothing is made, neither that database nor a table in the one of the person.
    let (status, refused) = account.tour("add-tour-data", json!({ "instance": BOUND, "database": other })).await;
    assert_eq!(status, 400, "{}", short(&refused));
    assert!(short(&refused).contains(&format!("names the database {mine}")), "{}", short(&refused));
    assert!(!account.databases().await.contains(&json!(other)));
    assert_eq!(account.tables(BOUND, &mine).await, ["public.notes"]);

    // In the one of the person, beside its table, which stays when the tour data goes.
    let body = json!({ "instance": BOUND, "database": mine, "existing": true });
    let (status, added) = account.tour("add-tour-data", body).await;
    assert_eq!(status, 200, "{}", short(&added));
    assert_eq!((&added["data"]["made"], &added["data"]["rows"]), (&json!(false), &json!(166)), "{}", short(&added));
    assert_eq!(account.tables(FREE, &mine).await.len(), 7);
    let (removed, failed) = account.remove(BOUND).await;
    assert_eq!((&removed[0]["tables"], &failed), (&json!(6), &json!([])), "{}", short(&removed));
    assert_eq!(account.tables(FREE, &mine).await, ["public.notes"]);

    // Tour data in a database of its own. Then the connection string comes to name the one of the person, which has
    // tables of the same names : a removal takes none of them, and says what to do.
    let body = json!({ "instance": FREE, "database": old });
    let (status, added) = account.tour("add-tour-data", body.clone()).await;
    assert_eq!((status, &added["data"]["made"]), (200, &json!(true)), "{}", short(&added));
    let of_the_person = "CREATE TABLE public.customers (id integer PRIMARY KEY, name text);\n\
                         INSERT INTO public.customers VALUES (1, 'mine');\n\
                         CREATE TABLE public.orders (id integer PRIMARY KEY);";
    account.run(BOUND, &mine, of_the_person).await;
    reconnect(panel, &user, &address, &named).await;
    let (removed, failed) = account.remove(FREE).await;
    assert_eq!(removed, json!([]), "{}", short(&removed));
    assert!(short(&failed).contains(&format!("names the database {mine} now")), "{}", short(&failed));
    assert_eq!(account.tables(BOUND, &mine).await, ["public.customers", "public.notes", "public.orders"]);
    let kept = account.run(BOUND, &mine, "SELECT name FROM public.customers;").await;
    assert_eq!(kept[0]["rows"], json!([{ "name": "mine" }]));

    // What it says to do does it.
    reconnect(panel, &user, &named, &address).await;
    let (removed, failed) = account.remove(FREE).await;
    assert_eq!((&removed[0]["databaseRemoved"], &failed), (&json!(true), &json!([])), "{}", short(&removed));
    assert!(!account.databases().await.contains(&json!(old)));

    // As the tour left it before it knew : a database it made, and its tables in the one of the person. They are told
    // by the comments the tour gives them.
    let (status, added) = account.tour("add-tour-data", body).await;
    assert_eq!(status, 200, "{}", short(&added));
    let comments = "SELECT relname::text AS name, obj_description(oid, 'pg_class') AS about FROM pg_class \
                    WHERE relnamespace = 'public'::regnamespace AND relkind = 'r';";
    let told = account.run(FREE, &old, comments).await;
    let told = told[0]["rows"].as_array().cloned().unwrap_or_default();
    assert_eq!(told.len(), 6, "{told:?}");
    let mut script = "DROP TABLE public.customers, public.orders;".to_owned();
    for table in &told {
        let (name, about) = (table["name"].as_str().expect("a name"), table["about"].as_str().expect("a comment"));
        script.push_str(&format!("\nCREATE TABLE public.{name} (id integer PRIMARY KEY);"));
        script.push_str(&format!("\nCOMMENT ON TABLE public.{name} IS '{about}';"));
    }
    account.run(BOUND, &mine, &script).await;
    reconnect(panel, &user, &address, &named).await;
    let (removed, failed) = account.remove(FREE).await;
    assert_eq!(failed, json!([]), "{}", short(&failed));
    assert_eq!((&removed[0]["tables"], &removed[0]["databaseRemoved"]), (&json!(6), &json!(false)));
    let why = removed[0]["why"].as_str().unwrap_or_default();
    assert!(why.contains(&old) && why.contains(&mine) && !why.contains("Left alone"), "{why}");
    assert_eq!(account.tables(BOUND, &mine).await, ["public.notes"]);
    reconnect(panel, &user, &named, &address).await;
    assert!(account.databases().await.contains(&json!(old)), "a database nobody looked into is not removed");

    let drop = format!("DROP DATABASE {mine} WITH (FORCE);\nDROP DATABASE {old} WITH (FORCE);");
    account.run(FREE, "postgres", &drop).await;
    installation.end().await;
}
