//! The Database Installer on a server of a new installation, with the Docker of the machine : PostgreSQL installed with
//! its instance in one click, as the panel asks for it. The install runs in the background and says where it stands ; the
//! instance reads its connection string from the block of the default secret the installer writes, and works at once (a
//! database is made through it) ; a second install of the same name and a second instance are refused ; the database is
//! stopped and started again, then removed with its data and its instance.
//!
//! The test needs what a server needs (`tests/common`), and `AM_TEST_DB_INSTALLER=1` with the image `postgres:17` on the
//! Docker of the machine : it does nothing without them. It makes one container `db_pgtest_…` and its volume, and
//! removes both.

#![expect(clippy::expect_used, reason = "a test says what it expects")]

use std::time::{Duration, Instant};

use http::Method;
use serde_json::{Value, json};

mod common;

use common::{COMMUNICATION, Installation, TOKEN, for_the_way, short};

/// The users a new installation is made with : the test signs in as they do.
const DEFAULT_USERS: &str = include_str!("../../am-core/assets/standalone/default-users.json");

/// The container a test made and its volume : removed whatever the test says, a failed assertion too.
struct Leftover(String);

impl Drop for Leftover {
    fn drop(&mut self) {
        let docker = |args: &[&str]| std::process::Command::new("docker").args(args).output();
        let _ = docker(&["rm", "-f", &self.0]);
        let _ = docker(&["volume", "rm", &format!("{}_data", self.0)]);
    }
}

/// A secret as it travels outside the encrypted channel of the panel, opened.
fn from_the_way(sent: &Value) -> String {
    am_crypto::passphrase::decrypt(am_crypto::passphrase::Cipher::Aes, sent.as_str().expect("a text"), COMMUNICATION)
        .expect("decrypted")
}

/// The token of the admin a new installation is made with (the token of the process stands for the captcha).
async fn admin_token(installation: &Installation) -> String {
    let users: Value = serde_json::from_str(DEFAULT_USERS).expect("the default users");
    let admin = users
        .as_array()
        .and_then(|users| users.iter().find(|user| user["userType"] == json!("ADMIN")))
        .expect("an admin")
        .clone();
    let body = json!({ "email": admin["email"], "password": for_the_way(admin["password"].as_str().expect("a password")), "captcha": TOKEN });
    let (status, answer) = installation.panel.ask_as(None, Method::POST, "/api/sites/users/login", Some(&body)).await;
    assert_eq!(status, 200, "{}", short(&answer));
    answer["data"]["accessToken"].as_str().expect("a token").to_owned()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_database_and_its_instance_are_made_in_one_click() {
    if std::env::var("AM_TEST_DB_INSTALLER").is_err() {
        eprintln!("AM_TEST_DB_INSTALLER is not set : skipped");
        return;
    }
    let Some(mut installation) = Installation::start("db_installer", &[]).await else { return };
    let admin = installation.first_admin().await;
    let user = admin["_id"].as_str().expect("an id").to_owned();
    let api_path = admin["apiPath"].as_str().expect("a path").to_owned();
    let token = admin_token(&installation).await;
    let panel = &installation.panel;
    let page = |name: &str| format!("/api/sites/database-installer/{api_path}/{name}");
    let ask = |name: &str, body: Value| {
        let (path, token) = (page(name), token.clone());
        async move { panel.ask_as(Some(&token), Method::POST, &path, Some(&body)).await }
    };

    // What the page opens with : the engines, and this server with its Docker.
    let (status, catalog) = ask("catalog", json!({})).await;
    assert_eq!(status, 200, "{}", short(&catalog));
    let engines: Vec<&str> =
        catalog["data"]["engines"].as_array().expect("engines").iter().filter_map(|e| e["id"].as_str()).collect();
    assert_eq!(engines, ["mongodb", "postgresql", "mysql", "mariadb"]);
    let server = catalog["data"]["servers"][0].clone();
    assert_eq!(server["docker"], json!(true), "Docker answers on the server : {}", short(&server));
    assert_eq!(catalog["data"]["canAttach"], json!(true), "an admin makes instances");

    // Everything an install needs, worked out by the server.
    let (status, suggested) = ask("suggest", json!({ "engine": "postgresql", "server": server["id"] })).await;
    assert_eq!(status, 200, "{}", short(&suggested));
    let suggested = &suggested["data"];
    assert_eq!((suggested["version"].as_str(), suggested["username"].as_str()), (Some("17"), Some("postgres")));
    assert!(suggested["port"].as_u64().is_some_and(|port| port >= 5433), "{suggested}");
    assert_eq!(suggested["password"].as_str().map(str::len), Some(24));

    // The install, with its instance.
    let name = format!("pgtest_{}", &am_core::db_installer::new_id()[..6]);
    let install = json!({
        "server": server["id"], "engine": "postgresql", "version": "17", "name": name, "port": suggested["port"],
        "password": suggested["password"], "database": "app_db", "attach": true,
    });
    let (status, started) = ask("install", install.clone()).await;
    assert_eq!(status, 200, "{}", short(&started));
    let job_id = started["data"]["job"]["id"].as_str().expect("an install").to_owned();
    let deadline = Instant::now() + Duration::from_secs(300);
    let job = loop {
        tokio::time::sleep(Duration::from_millis(1500)).await;
        let (status, read) = ask("job", json!({ "id": job_id })).await;
        assert_eq!(status, 200, "{}", short(&read));
        let job = read["data"]["job"].clone();
        if job["state"] != json!("running") {
            break job;
        }
        assert!(Instant::now() < deadline, "the install ends in time : {}", short(&job));
    };
    assert_eq!(job["state"], json!("done"), "{}", short(&job));
    assert_eq!(job["instance"].as_str(), Some(name.as_str()));
    let container = job["container"].as_str().expect("a container").to_owned();
    let _leftover = Leftover(container.clone());
    let states: Vec<&str> =
        job["steps"].as_array().expect("steps").iter().filter_map(|step| step["state"].as_str()).collect();
    assert_eq!(states, ["done", "done", "done", "done", "done", "done"], "{}", short(&job));

    // Once only : the same name again is refused, and the instance is given again, never a second one.
    let (status, again) = ask("install", install).await;
    assert_eq!(status, 400, "{}", short(&again));
    let db = json!({ "server": server["id"], "container": container });
    let (status, attached) = ask("attach", db.clone()).await;
    assert_eq!(status, 200, "{}", short(&attached));
    assert_eq!(attached["data"]["instance"]["name"].as_str(), Some(name.as_str()));
    let instances: Vec<Value> =
        panel.rows("instances", &user).await.into_iter().filter(|row| row["name"] == json!(name)).collect();
    assert_eq!(instances.len(), 1, "one instance");
    assert_eq!(instances[0]["connectionString"], json!(format!("installedDatabases.{name}.connectionString")));
    assert_eq!(instances[0]["type"], json!("POSTGRE_SQL_DB"));

    // The list : the database, running, with its instance.
    let (status, list) = ask("list", json!({})).await;
    assert_eq!(status, 200, "{}", short(&list));
    let row = list["data"]["databases"]
        .as_array()
        .expect("databases")
        .iter()
        .find(|row| row["container"] == json!(container))
        .cloned()
        .expect("the database is listed");
    assert_eq!((row["state"].as_str(), row["instance"].as_str()), (Some("running"), Some(name.as_str())));

    // The instance works : a database is made through it, with the connection string of the secret.
    let (status, made) = panel
        .ask_as(
            Some(&token),
            Method::POST,
            &format!("/api/sites/instances/{api_path}/{name}/databases"),
            Some(&json!({ "name": "second_db" })),
        )
        .await;
    assert_eq!(status, 200, "the instance reaches its database : {}", short(&made));

    // Its password and its connection strings : encrypted for the way outside the encrypted channel of the panel.
    let (status, details) = ask("details", db.clone()).await;
    assert_eq!(status, 200, "{}", short(&details));
    assert_eq!(from_the_way(&details["data"]["password"]), suggested["password"].as_str().expect("a password"));
    let connection = from_the_way(&details["data"]["connections"][0]["value"]);
    assert!(
        connection.starts_with("postgresql://postgres:") && connection.ends_with(&format!(":{}", suggested["port"])),
        "{connection}"
    );

    // Stopped, started again.
    for action in ["stop", "start"] {
        let (status, done) =
            ask("action", json!({ "server": server["id"], "container": container, "action": action })).await;
        assert_eq!(status, 200, "{action} : {}", short(&done));
    }
    let (_, logs) = ask("logs", json!({ "server": server["id"], "container": container, "lines": 50 })).await;
    assert!(logs["data"]["text"].as_str().is_some_and(|text| text.contains("database system")), "{}", short(&logs));

    // Removed, with its data and its instance.
    let (status, removed) = ask(
        "remove",
        json!({ "server": server["id"], "container": container, "deleteData": true, "removeInstance": true }),
    )
    .await;
    assert_eq!(status, 200, "{}", short(&removed));
    assert_eq!(removed["data"]["instanceRemoved"], json!(true));
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let (_, list) = ask("list", json!({})).await;
        let there = list["data"]["databases"]
            .as_array()
            .is_some_and(|rows| rows.iter().any(|row| row["container"] == json!(container)));
        if !there {
            break;
        }
        assert!(Instant::now() < deadline, "the container goes");
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
    assert!(
        panel.rows("instances", &user).await.iter().all(|row| row["name"] != json!(name)),
        "its instance went with it"
    );
}

/// The value of a key of the JSON block of the installer in the code of a secret.
fn block_value(code: &str, key: &str) -> Option<String> {
    let start = code.find(&format!("\"{key}\""))?;
    let rest = &code[start + key.len() + 2..];
    let rest = &rest[rest.find('"')? + 1..];
    Some(rest[..rest.find('"')?].to_owned())
}

/// The default data of the Database Installer, on each engine `AM_TEST_DB_INSTALLER_ENGINES` names (`postgresql` when
/// none is named ; their images on the Docker of the machine) : a new account has no instance, the install with its
/// instance makes the sample shop and every sample item which uses it, and what those items ask of the database is
/// answered : a list of orders with their customers (deep), a list of order lines with their products and categories
/// (deep of a deep), orders and products found by a field of a row they point at (find-join), the counts of the
/// tables, and the login of a demo customer with the password the secret keeps for it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_default_data_answers_what_the_sample_apis_ask() {
    if std::env::var("AM_TEST_DB_INSTALLER").is_err() {
        eprintln!("AM_TEST_DB_INSTALLER is not set : skipped");
        return;
    }
    let engines = std::env::var("AM_TEST_DB_INSTALLER_ENGINES").unwrap_or_else(|_| "postgresql".to_owned());
    let Some(mut installation) = Installation::start("db_installer_default_data", &[]).await else { return };
    let admin = installation.first_admin().await;
    let user = admin["_id"].as_str().expect("an id").to_owned();
    let api_path = admin["apiPath"].as_str().expect("a path").to_owned();
    let token = admin_token(&installation).await;
    let panel = &installation.panel;

    // The admin made with the installation has no instance : its sample data needs no database.
    assert_eq!(panel.rows("instances", &user).await, Vec::<Value>::new(), "a new account has no instance");

    let page = |name: &str| format!("/api/sites/database-installer/{api_path}/{name}");
    let ask = |name: &str, body: Value| {
        let (path, token) = (page(name), token.clone());
        async move { panel.ask_as(Some(&token), Method::POST, &path, Some(&body)).await }
    };
    let (_, catalog) = ask("catalog", json!({})).await;
    let server = catalog["data"]["servers"][0]["id"].clone();

    // The API user of the account gets a password, as a person types one into the secret.
    let secret_of = || async {
        let secret = panel
            .rows("secrets", &user)
            .await
            .into_iter()
            .find(|secret| secret["isDefault"] == json!(true))
            .expect("the default secret");
        (secret["_id"].as_str().expect("an id").to_owned(), from_the_way(&secret["keysCode"]))
    };
    let (id, code) = secret_of().await;
    assert_eq!(code.matches("default: '',").count(), 1, "{code}");
    let typed = for_the_way(&code.replace("default: '',", "default: 'api-user-pass-1',"));
    let (status, saved) = panel
        .ask_as(Some(&token), Method::PUT, &format!("/api/sites/secrets/{id}"), Some(&json!({ "keysCode": typed })))
        .await;
    assert_eq!(status, 200, "{}", short(&saved));

    let mut leftovers = Vec::new();
    for engine in engines.split(',').map(str::trim).filter(|engine| !engine.is_empty()) {
        let (_, suggested) = ask("suggest", json!({ "engine": engine, "server": server })).await;
        let suggested = suggested["data"].clone();
        let name = format!("dd{}_{}", &engine[..2], &am_core::db_installer::new_id()[..5]);
        let install = json!({
            "server": server, "engine": engine, "version": suggested["version"], "name": name, "port": suggested["port"],
            "password": suggested["password"], "database": "app_db", "attach": true,
        });
        let (status, started) = ask("install", install).await;
        assert_eq!(status, 200, "{engine} : {}", short(&started));
        let job_id = started["data"]["job"]["id"].as_str().expect("an install").to_owned();
        let deadline = Instant::now() + Duration::from_secs(400);
        let job = loop {
            tokio::time::sleep(Duration::from_millis(1500)).await;
            let (_, read) = ask("job", json!({ "id": job_id })).await;
            let job = read["data"]["job"].clone();
            if job["state"] != json!("running") {
                break job;
            }
            assert!(Instant::now() < deadline, "{engine} : the install ends in time : {}", short(&job));
        };
        leftovers.push(Leftover(job["container"].as_str().expect("a container").to_owned()));
        assert_eq!(job["state"], json!("done"), "{engine} : {}", short(&job));
        let steps = job["steps"].as_array().expect("steps");
        let data = steps.iter().find(|step| step["key"] == json!("data")).expect("the step of the default data");
        assert_eq!(data["state"], json!("done"), "{engine} : {}", short(&job));
        let said = data["detail"].as_str().unwrap_or_default();
        assert!(said.starts_with("166 rows in 6 tables of app_db"), "{engine} : {said}");
        assert!(!said.contains("Not made") && !said.contains("could not"), "{engine} : {said}");

        // What the account got : the six schemas, the login of the customers, the custom APIs of the database.
        let schemas: Vec<Value> =
            panel.rows("schemas", &user).await.into_iter().filter(|row| row["instanceName"] == json!(name)).collect();
        assert_eq!(schemas.len(), 6, "{engine}");
        let apis = panel.rows("functions", &user).await;
        let of_instance = apis
            .iter()
            .filter(|api| {
                api["functionBasicInfo"].as_str().is_some_and(|info| info.contains(&format!("path: '/{name}/")))
            })
            .count();
        assert_eq!(of_instance, if engine == "mongodb" { 10 } else { 8 }, "{engine} : {}", apis.len());

        // The tables as the APIs of the code name them, and the keys of their rows.
        let table = |base: &str| if engine == "postgresql" { format!("public.{base}") } else { base.to_owned() };
        let key = if engine == "mongodb" { "_id" } else { "id" };
        let (_, code) = secret_of().await;
        let demo =
            block_value(&code, "demoCustomerPassword").expect("the password of the demo customers is in the secret");
        let (status, got) = panel
            .ask(
                Method::POST,
                &format!("/api/system-api/{api_path}/token"),
                Some(&json!({ "u": "default", "p": "api-user-pass-1" })),
            )
            .await;
        assert_eq!(status, 200, "{}", short(&got));
        let api_token = got["data"]["token"].as_str().expect("a token").to_owned();
        let schema_call = |table: String, rest: &str, body: Value| {
            let path = format!("/api/schema/{api_path}/{name}/app_db/{table}{rest}");
            let api_token = api_token.clone();
            async move {
                let (status, answer) = panel
                    .ask_with(Method::POST, &path, &[("x-am-authorization", api_token.as_str())], Some(&body))
                    .await;
                assert_eq!(
                    (status, answer["success"].clone()),
                    (200, json!(true)),
                    "{path} {body} : {}",
                    short(&answer)
                );
                answer["data"].clone()
            }
        };

        // Deep Populate Orders : delivered orders, each with its customer.
        let deep = json!([{ "s_key": "customer_id", "t_db": "app_db", "t_col": table("customers"), "t_key": key, "select": "name,email,country" }]);
        let orders = schema_call(table("orders"), "/query", json!({ "find": { "status": "DELIVERED" }, "select": "order_no,total_cents,status,customer_id,placed_at", "sort": "-placed_at", "limit": 50, "deep": deep })).await;
        let orders = orders.as_array().cloned().unwrap_or_default();
        assert!(orders.len() > 10, "{engine} : {orders:?}");
        assert!(
            orders.iter().all(|order| order["customer_id"]["email"]
                .as_str()
                .is_some_and(|email| email.ends_with("@example.com"))),
            "{engine} : {orders:?}"
        );

        // Deep Populate Order Items : each line with its product, and the category of that product.
        let deep = json!([{ "s_key": "product_id", "t_db": "app_db", "t_col": table("products"), "t_key": key, "select": "sku,name,price_cents,category_id",
            "deep": [{ "s_key": "category_id", "t_db": "app_db", "t_col": table("categories"), "t_key": key, "select": "name,slug" }] }]);
        let lines = schema_call(table("order_items"), "/query", json!({ "find": {}, "select": "order_id,product_id,quantity,unit_price_cents", "limit": 200, "deep": deep })).await;
        let lines = lines.as_array().cloned().unwrap_or_default();
        assert_eq!(lines.len(), 72, "{engine}");
        assert!(
            lines.iter().all(|line| line["product_id"]["category_id"]["slug"].is_string()),
            "{engine} : {:?}",
            lines.first()
        );

        // Find Join Orders : delivered orders of customers in India. Find Join Products : the active audio products.
        let indian = schema_call(table("orders"), "/query", json!({ "find": { "status": "DELIVERED", "customer_id.country": "IN" }, "select": "order_no,total_cents,status,customer_id", "limit": 50 })).await;
        assert!(
            indian.as_array().is_some_and(|rows| !rows.is_empty() && rows.len() < orders.len()),
            "{engine} : {indian}"
        );
        let deep = json!([{ "s_key": "category_id", "t_db": "app_db", "t_col": table("categories"), "t_key": key, "select": "name,slug" }]);
        let audio = schema_call(table("products"), "/query", json!({ "find": { "status": "ACTIVE", "category_id.slug": "audio" }, "select": "sku,name,price_cents,stock,category_id", "deep": deep, "limit": 50 })).await;
        let skus: Vec<&str> = audio.as_array().expect("rows").iter().filter_map(|row| row["sku"].as_str()).collect();
        assert_eq!(skus.len(), 3, "{engine} : {audio}");
        assert!(
            audio.as_array().expect("rows").iter().all(|row| row["category_id"]["slug"] == json!("audio")),
            "{engine} : {audio}"
        );

        // Shop Counts : every table counts its rows.
        for (base, rows) in [
            ("categories", 8),
            ("customers", 12),
            ("products", 24),
            ("orders", 30),
            ("order_items", 72),
            ("reviews", 20),
        ] {
            let count = schema_call(table(base), "/count", json!({ "find": {} })).await;
            assert_eq!(count, json!(rows), "{engine} : {base}");
        }

        // Login : the demo customer gets a token of the login of the customers with the password of the secret, a
        // wrong password none ; the password is kept hashed.
        let login = format!("{name}_db_login");
        let (status, got) = panel
            .ask(
                Method::POST,
                &format!("/api/system-api/{api_path}/token"),
                Some(&json!({ "name": login, "u": "aarav.mehta@example.com", "p": demo })),
            )
            .await;
        assert_eq!(status, 200, "{engine} : {}", short(&got));
        assert!(got["data"]["token"].as_str().is_some_and(|token| token.len() > 20), "{engine} : {}", short(&got));
        let (status, wrong) = panel
            .ask(
                Method::POST,
                &format!("/api/system-api/{api_path}/token"),
                Some(&json!({ "name": login, "u": "aarav.mehta@example.com", "p": "not-the-password" })),
            )
            .await;
        assert!(
            status != 200 || !wrong["data"]["token"].is_string(),
            "{engine} : a wrong password gets no token : {}",
            short(&wrong)
        );
        let customers = schema_call(
            table("customers"),
            "/query",
            json!({ "find": { "email": "aarav.mehta@example.com" }, "select": "email,password" }),
        )
        .await;
        let kept = customers[0]["password"].as_str().unwrap_or_default().to_owned();
        assert!(!kept.is_empty() && kept != demo, "{engine} : the password is kept hashed");

        // Removed with its data and its instance.
        let container = job["container"].clone();
        let (status, removed) = ask(
            "remove",
            json!({ "server": server, "container": container, "deleteData": true, "removeInstance": true }),
        )
        .await;
        assert_eq!(status, 200, "{engine} : {}", short(&removed));
    }
    drop(leftovers);
    installation.end().await;
}
