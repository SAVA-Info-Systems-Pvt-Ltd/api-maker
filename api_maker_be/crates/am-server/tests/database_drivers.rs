//! A server loads the driver of a kind of database the first time it works with an instance of that kind, and never
//! before : a new installation starts and makes its first account with the sample data of a new account (an instance
//! of MongoDB, its schemas, its hooks) without loading any driver. Then a connection of each kind is tried, as the
//! form of an instance of the admin panel tries it : each loads the driver of its kind and no other. A kind of
//! database this server has no driver of is refused, and loads nothing.
//!
//! The test needs what a server needs (`tests/common`) : it does nothing without it. It is the only test of its
//! program : what is loaded is said of the whole process, which the server runs in.

#![allow(clippy::expect_used, reason = "a test says what it expects")]

use http::Method;
use serde_json::{Value, json};

mod common;

use common::{COMMUNICATION, Installation, for_the_way, short};

/// A text the panel was sent encrypted for the way (`passCommunication`), as it is.
fn from_the_way(sent: &str) -> String {
    am_crypto::passphrase::decrypt(am_crypto::passphrase::Cipher::Aes, sent, COMMUNICATION)
        .unwrap_or_else(|_| sent.to_owned())
}

/// The connection strings of the secret every new account gets, as samples, each with the one the test gives : the
/// scratch server for MongoDB, an address nobody listens on for every other kind.
fn connection_strings(mongodb: &str) -> [(&'static str, String); 4] {
    [
        (
            "mongodb://your_username:your_password@server_ip:server_port(27017)/?authSource=admin&replicaSet=rs0&directConnection=true",
            mongodb.to_owned(),
        ),
        (
            "mysql://your_username:your_password@server_ip:server_port?multipleStatements=true",
            "mysql://root:secret@127.0.0.1:1/shop".to_owned(),
        ),
        (
            "mariadb://your_username:your_password@server_ip:server_port?multipleStatements=true",
            "mariadb://root:secret@127.0.0.1:1/shop".to_owned(),
        ),
        (
            "postgresql://your_username:your_password@server_ip:server_port",
            "postgresql://postgres:secret@127.0.0.1:1/shop".to_owned(),
        ),
    ]
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_server_loads_the_driver_of_a_kind_of_database_once_it_works_with_an_instance_of_that_kind() {
    let Some(mut installation) = Installation::start("database_drivers", &[]).await else { return };
    let admin = installation.first_admin().await;
    let panel = &installation.panel;
    let user = admin["_id"].as_str().expect("an id").to_owned();
    let instances = panel.rows("instances", &user).await;
    assert_eq!(instances, Vec::<Value>::new(), "a new account gets no instance");
    // The server started, and made the first account with its sample data : no driver is loaded.
    assert_eq!(am_core::engine::loaded_by_this_process(), Vec::<&str>::new());

    // The default secret of the account names a server for each kind.
    let mongodb = std::env::var("AM_TEST_MONGODB").expect("a MongoDB");
    let secret = panel
        .rows("secrets", &user)
        .await
        .into_iter()
        .find(|secret| secret["isDefault"] == json!(true))
        .expect("the default secret");
    let mut code = from_the_way(secret["keysCode"].as_str().expect("its code"));
    for (sample, given) in connection_strings(&mongodb) {
        assert!(code.contains(sample), "the secret holds {sample}");
        code = code.replace(sample, &given);
    }
    let id = secret["_id"].as_str().expect("an id").to_owned();
    panel
        .data(Method::PUT, &format!("/api/sites/secrets/{id}"), Some(&json!({ "keysCode": for_the_way(&code) })))
        .await;

    // A connection is tried for each kind in turn : the first of each loads its driver, and no other.
    let mut loaded: Vec<&str> = Vec::new();
    for (kind, path) in [
        ("MONGO_DB", "common.connectionString.mongodb"),
        ("MYSQL_DB", "common.connectionString.mysql_8"),
        ("MARIA_DB", "common.connectionString.mariadb"),
        ("POSTGRE_SQL_DB", "common.connectionString.postgresql"),
    ] {
        let instance = json!({
            "user": user, "name": format!("tried_{}", kind.to_lowercase()), "type": kind, "connectionString": path,
        });
        let (status, answer): (u16, Value) =
            panel.ask(Method::POST, "/api/sites/instances/test-instance", Some(&instance)).await;
        if kind == "MONGO_DB" {
            // The scratch server is reached.
            assert!(status == 200 && answer["data"] == json!(true), "{kind} : {status} {}", short(&answer));
        } else {
            // Nobody listens there.
            assert!(answer["success"] != json!(true), "{kind} : {status} {}", short(&answer));
        }
        loaded.push(kind);
        loaded.sort_unstable();
        assert_eq!(am_core::engine::loaded_by_this_process(), loaded, "after {kind} : {}", short(&answer));
    }
    // A kind this server has no driver of : refused in words, and nothing more is loaded.
    let instance = json!({
        "user": user, "name": "tried_cassandra", "type": "CASSANDRA_DB", "connectionString": "common.connectionString.mysql_8",
    });
    let (status, answer): (u16, Value) =
        panel.ask(Method::POST, "/api/sites/instances/test-instance", Some(&instance)).await;
    assert!(answer["success"] != json!(true), "CASSANDRA_DB : {status} {}", short(&answer));
    assert!(
        answer
            .to_string()
            .contains("Please provide valid instance type from [MONGO_DB, MYSQL_DB, MARIA_DB, POSTGRE_SQL_DB]."),
        "CASSANDRA_DB : {}",
        short(&answer)
    );
    assert_eq!(am_core::engine::loaded_by_this_process(), loaded);
    installation.end().await;
}
