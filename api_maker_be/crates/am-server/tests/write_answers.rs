//! What the writes of many rows answer, in every kind of database, through a whole server (`returnData`) :
//!
//! - a removal by query answers how many rows went (`{ deletedRowsCount }`), and reads no row before it removes them ;
//!   with `returnData: true` it answers the rows too, as they were, and their ids ;
//! - an update of many rows answers how many rows it changed ; with `returnData: true` it answers the rows too, as they
//!   are after the update : the rows `find` matched before it, also when the update changes what they are found by ;
//! - a save answers the rows it saved ; with `returnData=false` it answers how many (`{ savedRowsCount }`) ;
//! - a master save the same ;
//!
//! by the generated APIs (`/api/gen`), by the APIs of a schema (`/api/schema`), and by the code of a custom API
//! through `g.sys.db` (TypeScript on Node.js, on the runner of this machine).
//!
//! The rows a removal reads before it removes them are what made a sandbox take all the memory of its server
//! (2026-11-04 : 331,000 bills of one branch removed by an import, read whole for an answer nobody read). MongoDB says
//! what it was asked (its profiler) : a removal without `returnData` asks for no row.
//!
//! The test needs what a server needs (`tests/common`), and the servers of the kinds of database it tries : each kind
//! whose variable is set, as for `data_types` :
//!
//! ```sh
//! AM_TEST_MYSQL='mysql://root:scratch@127.0.0.1:33117'  AM_TEST_MARIADB='mysql://root:scratch@127.0.0.1:33118' \
//! AM_TEST_POSTGRESQL='postgres://postgres:scratch@127.0.0.1:54117/postgres' \
//!   cargo test -p am-server --test write_answers -- --nocapture
//! ```

#![allow(clippy::expect_used, reason = "a test says what it expects")]
#![allow(clippy::print_stderr, reason = "the test says what it tried")]
#![allow(clippy::too_many_lines, reason = "one test walks through every write of every kind")]

use http::Method;
use serde_json::{Value, json};

mod common;

use common::{COMMUNICATION, Installation, for_the_way, short};

/// The password of the API user every new account gets, through the settings of the test.
const API_USER_PASS: &str = "write-answers-12345";

/// A text the panel was sent encrypted for the way (`passCommunication`), as it is.
fn from_the_way(sent: &str) -> String {
    am_crypto::passphrase::decrypt(am_crypto::passphrase::Cipher::Aes, sent, COMMUNICATION)
        .unwrap_or_else(|_| sent.to_owned())
}

/// A kind of database the test tries : its instance, and the table it makes.
struct Kind {
    /// The name of the instance, and the key of its connection string in the secret.
    instance: &'static str,
    kind: &'static str,
    /// The database and the table, as the path of an API names them.
    database: String,
    table: String,
    /// The column which is the key of a row.
    key: &'static str,
    /// The statements which make the table, each run in the database it names (`""` : the one of the connection).
    scripts: Vec<(String, String)>,
    /// What removes it.
    gone: Vec<(String, String)>,
}

impl Kind {
    fn api(&self, family: &str, api_path: &str, rest: &str) -> String {
        format!("/api/{family}/{api_path}/{}/{}/{}{rest}", self.instance, self.database, self.table)
    }

    fn is_mongo(&self) -> bool {
        self.kind == "MONGO_DB"
    }

    /// Rows with the numbers `ids`, each with a name and the group `n` it is in.
    fn rows(&self, ids: &[i64], n: i64) -> Value {
        let rows: Vec<Value> = ids
            .iter()
            .map(|id| {
                if self.is_mongo() {
                    json!({ "_id": format!("6ad5a0f0a1b2c3d4e5f6{id:04}"), "name": format!("r{id}"), "n": n })
                } else {
                    json!({ "id": id, "name": format!("r{id}"), "n": n })
                }
            })
            .collect();
        Value::Array(rows)
    }
}

/// A kind of database the test tries, and the connection string of its server.
type Tried = (Kind, String);

/// The kinds of database this machine has a server of.
fn kinds(mongodb: &str) -> Vec<Tried> {
    let pid = std::process::id();
    let item = |database: String, table: String, key: &'static str| (database, table, key);
    let mut found = Vec::new();
    let (database, table, key) = item(format!("am_answers_{pid}"), "items".to_owned(), "_id");
    found.push((
        Kind { instance: "mongodb", kind: "MONGO_DB", database, table, key, scripts: Vec::new(), gone: Vec::new() },
        mongodb.to_owned(),
    ));
    let mysql_family = |instance: &'static str, kind: &'static str, server: String, suffix: &str| {
        let database = format!("am_answers_{pid}_{suffix}");
        (
            Kind {
                instance,
                kind,
                database: database.clone(),
                table: "items".to_owned(),
                key: "id",
                scripts: vec![
                    (String::new(), format!("DROP DATABASE IF EXISTS `{database}`;\nCREATE DATABASE `{database}`;")),
                    (database.clone(), "CREATE TABLE items (id INT PRIMARY KEY, name VARCHAR(40), n INT);".to_owned()),
                ],
                gone: vec![(String::new(), format!("DROP DATABASE `{database}`;"))],
            },
            server,
        )
    };
    if let Ok(server) = std::env::var("AM_TEST_MYSQL") {
        found.push(mysql_family("mysql_8", "MYSQL_DB", server, "my"));
    }
    if let Ok(server) = std::env::var("AM_TEST_MARIADB") {
        found.push(mysql_family("mariadb", "MARIA_DB", server.replacen("mysql://", "mariadb://", 1), "maria"));
    }
    if let Ok(server) = std::env::var("AM_TEST_POSTGRESQL") {
        let schema = format!("am_answers_{pid}");
        let database = server.rsplit_once('/').map_or("postgres", |(_, database)| database).to_owned();
        found.push((
            Kind {
                instance: "postgresql",
                kind: "POSTGRE_SQL_DB",
                database,
                table: format!("{schema}.items"),
                key: "id",
                scripts: vec![(
                    String::new(),
                    format!(
                        "DROP SCHEMA IF EXISTS {schema} CASCADE;\nCREATE SCHEMA {schema};\nCREATE TABLE {schema}.items (id integer PRIMARY KEY, name text, n integer);"
                    ),
                )],
                gone: vec![(String::new(), format!("DROP SCHEMA {schema} CASCADE;"))],
            },
            server,
        ));
    }
    found
}

/// The keys of an object, sorted : what an answer holds, whatever its values.
fn keys_of(value: &Value) -> Vec<String> {
    let mut keys: Vec<String> = value.as_object().map(|object| object.keys().cloned().collect()).unwrap_or_default();
    keys.sort();
    keys
}

/// The number a column of a row holds, whole.
#[expect(clippy::cast_possible_truncation, reason = "a small whole number")]
fn number(row: &Value, column: &str) -> i64 {
    row[column].as_i64().or_else(|| row[column].as_f64().map(|n| n as i64)).unwrap_or(-1)
}

/// The code of the custom API : the writes of many rows through `g.sys.db`, with and without `returnData`.
const CODE: &str = r"async function main(g) {
    const b = g.req.body;
    const counted = await g.sys.db.saveSingleOrMultiple({ ...b.table, saveData: b.rows, returnData: false });
    const updated = await g.sys.db.updateMany({ ...b.table, find: b.group, updateData: { name: 'code' }, returnData: true });
    const removed = await g.sys.db.removeByQuery({ ...b.table, find: b.group });
    await g.sys.db.saveSingleOrMultiple({ ...b.table, saveData: b.rows });
    const withRows = await g.sys.db.removeByQuery({ ...b.table, find: b.group, returnData: true });
    return { counted, updated, removed, withRows };
}
module.exports = main;
";

#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn writes_of_many_rows_answer_their_rows_only_when_they_are_asked_for() {
    let more: Vec<(&str, &str)> = vec![("am__defaultCreation__apiUserPass", API_USER_PASS)];
    let Some(mut installation) = Installation::start("write_answers", &more).await else { return };
    let admin = installation.first_admin().await;
    let panel = &installation.panel;
    let user = admin["_id"].as_str().expect("an id").to_owned();
    panel.mongodb_instance(&user).await;
    let api_path = admin["apiPath"].as_str().expect("a path").to_owned();
    let mongodb = std::env::var("AM_TEST_MONGODB").expect("a MongoDB");
    let kinds = kinds(&mongodb);

    // The default secret names the servers of the test, and the instances use it.
    let secret = panel
        .rows("secrets", &user)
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
    for (kind, connection) in &kinds {
        let (_, sample) = samples.iter().find(|(name, _)| *name == kind.instance).expect("a sample");
        assert!(code.contains(sample), "the secret holds {sample}");
        code = code.replace(sample, &serde_json::to_string(connection).expect("a text"));
    }
    let id = secret["_id"].as_str().expect("an id").to_owned();
    panel
        .data(Method::PUT, &format!("/api/sites/secrets/{id}"), Some(&json!({ "keysCode": for_the_way(&code) })))
        .await;
    for (kind, _) in &kinds {
        let instance = json!({
            "user": user, "name": kind.instance, "label": kind.instance, "type": kind.kind, "active": true,
            "connectionString": format!("common.connectionString.{}", kind.instance), "maxPoolConnections": 10,
        });
        // The account has the sample instance of MongoDB already.
        if !kind.is_mongo() {
            panel.data(Method::POST, "/api/sites/instances", Some(&instance)).await;
        }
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
    let token = got["data"]["token"].as_str().expect("a token").to_owned();
    // A request as the API user which has to succeed : its data.
    let call = |method: Method, path: String, body: Option<Value>| {
        let token = token.clone();
        async move {
            let bytes = body.map(|body| serde_json::to_vec(&body).expect("JSON")).unwrap_or_default();
            let client = hyper_util::client::legacy::Client::builder(hyper_util::rt::TokioExecutor::new())
                .build_http::<http_body_util::Full<bytes::Bytes>>();
            let request = http::Request::builder()
                .method(method.clone())
                .uri(format!("http://127.0.0.1:{}{path}", installation.port))
                .header("content-type", "application/json")
                .header("x-am-authorization", token)
                .body(http_body_util::Full::new(bytes::Bytes::from(bytes)))
                .expect("a request");
            let response = client.request(request).await.expect("the server answers");
            let status = response.status().as_u16();
            let bytes = http_body_util::BodyExt::collect(response.into_body()).await.expect("a body").to_bytes();
            let answer = serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null);
            assert!(
                (200..300).contains(&status) && answer["success"] == json!(true),
                "{method} {path} : {status} {}",
                short(&answer)
            );
            answer["data"].clone()
        }
    };
    let designer =
        |instance: &str, page: &str| format!("/api/sites/instances/{api_path}/table-designer/{instance}/{page}");

    // The custom API whose code writes through `g.sys.db`, on the runner of this machine.
    let node = std::process::Command::new("node").arg("--version").output().is_ok_and(|output| output.status.success());
    if node {
        let settings = "import * as T from 'types';\nlet customApi: T.ICustomApiSettingsTypes = <any>{\n    name: 'write_answers',\n    path: '/write_answers',\n    requestMethod: T.ERequestMethod.POST,\n    enableCaching: false,\n    apiAccessType: T.EAPIAccessType.IS_PUBLIC,\n    customApiTimeoutInSeconds: 300,\n    runOnNativeProcess: true,\n};\nmodule.exports = customApi;\n";
        let api = json!({ "user": user, "apiDocs": "", "functionBasicInfo": settings, "functionCode": CODE });
        panel.data(Method::POST, "/api/sites/functions", Some(&api)).await;
    }

    let mut tried = Vec::new();
    for (kind, _) in &kinds {
        let said = |what: &str| format!("{} : {what}", kind.instance);
        for (database, script) in &kind.scripts {
            let body = json!({ "database": database, "script": script, "stopOnError": true });
            let ran = panel.data(Method::POST, &designer(kind.instance, "run-script"), Some(&body)).await;
            assert_eq!(ran["failed"], json!(0), "{} : {}", kind.instance, short(&ran));
        }

        for family in ["gen", "schema"] {
            if family == "schema" {
                // The schema of the table, as the panel makes it of what the table is : made of a row of it.
                call(Method::POST, kind.api("gen", &api_path, "/save-single-or-multiple"), Some(kind.rows(&[90], 9)))
                    .await;
                let schema = panel
                    .data(
                        Method::GET,
                        &format!(
                            "/api/sites/instances/{api_path}/{}/{}/{}/get-schema",
                            kind.instance, kind.database, kind.table
                        ),
                        None,
                    )
                    .await;
                let code = schema["fieldsString"].as_str().expect("the code of a schema").to_owned();
                let removed = call(
                    Method::POST,
                    kind.api("gen", &api_path, "/query/delete"),
                    Some(json!({ "find": { "n": 9 } })),
                )
                .await;
                assert_eq!(removed, json!({ "deletedRowsCount": 1 }), "{}", said("the row of the schema goes"));
                panel
                    .data(
                        Method::POST,
                        "/api/sites/schemas",
                        Some(&json!({
                            "instanceName": kind.instance, "databaseName": kind.database, "collectionName": kind.table,
                            "propertiesCode": code, "user": user,
                        })),
                    )
                    .await;
            }
            let api = |rest: &str| kind.api(family, &api_path, rest);
            let said = |what: &str| format!("{} {family} : {what}", kind.instance);

            // A save answers its rows ; told not to, how many.
            let saved = call(Method::POST, api("/save-single-or-multiple"), Some(kind.rows(&[1, 2], 1))).await;
            // A table of SQL without a schema answers what its driver answers (`affectedRows`…) : nothing says which
            // column finds the rows again.
            if kind.is_mongo() || family == "schema" {
                let saved = saved.as_array().unwrap_or_else(|| panic!("{} {}", said("the saved rows"), short(&saved)));
                assert_eq!(saved.len(), 2, "{}", said("the saved rows"));
                assert_eq!(saved[0]["name"], json!("r1"), "{}", said("a saved row"));
            }
            let counted =
                call(Method::POST, api("/save-single-or-multiple?returnData=false"), Some(kind.rows(&[3, 4, 5], 2)))
                    .await;
            assert_eq!(counted, json!({ "savedRowsCount": 3 }), "{}", said("a save told not to answer its rows"));
            let one = call(
                Method::POST,
                api("/save-single-or-multiple?returnData=false"),
                Some(kind.rows(&[6], 3)[0].clone()),
            )
            .await;
            assert_eq!(one, json!({ "savedRowsCount": 1 }), "{}", said("one row saved, its rows not answered"));
            let all = call(Method::POST, api("/query"), Some(json!({ "find": {} }))).await;
            assert_eq!(all.as_array().map(Vec::len), Some(6), "{}", said("every row was saved"));

            // An update of many rows answers how many ; asked, the rows too, as they are after it.
            let changed = call(
                Method::PUT,
                api("/update-many"),
                Some(json!({ "find": { "n": 1 }, "updateData": { "name": "u" } })),
            )
            .await;
            assert_eq!(changed, json!({ "updatedRowsCount": 2 }), "{}", said("an update of many rows"));
            let changed = call(
                Method::PUT,
                api("/update-many"),
                Some(json!({ "find": { "n": 1 }, "updateData": { "name": "w" }, "returnData": true })),
            )
            .await;
            assert_eq!(keys_of(&changed), ["updatedRows", "updatedRowsCount"], "{}", said("asked for its rows"));
            let rows = changed["updatedRows"].as_array().expect("the rows");
            assert_eq!(rows.len(), 2, "{}", said("the changed rows"));
            assert!(rows.iter().all(|row| row["name"] == json!("w")), "{} {}", said("the rows after"), short(&changed));
            // The rows `find` matched before the update, also when the update changes what they are found by. A
            // table of SQL without a schema has no key API Maker knows : its rows are the ones `find` matches after.
            if kind.is_mongo() || family == "schema" {
                let moved = call(
                    Method::PUT,
                    api("/update-many"),
                    Some(json!({ "find": { "n": 1 }, "updateData": { "n": 4 }, "returnData": true })),
                )
                .await;
                let rows = moved["updatedRows"].as_array().expect("the rows");
                assert_eq!(rows.len(), 2, "{} {}", said("the rows the update moved"), short(&moved));
                assert!(rows.iter().all(|row| number(row, "n") == 4), "{}", said("the moved rows, as they are"));
            } else {
                call(Method::PUT, api("/update-many"), Some(json!({ "find": { "n": 1 }, "updateData": { "n": 4 } })))
                    .await;
            }

            // A removal answers how many rows went ; asked, the rows and their ids too.
            let removed = call(Method::POST, api("/query/delete"), Some(json!({ "find": { "n": 2 } }))).await;
            assert_eq!(removed, json!({ "deletedRowsCount": 3 }), "{}", said("a removal by query"));
            let removed =
                call(Method::POST, api("/query/delete"), Some(json!({ "find": { "n": 4 }, "returnData": true }))).await;
            assert_eq!(keys_of(&removed), ["deletedRows", "deletedRowsCount", "ids"], "{}", said("asked for its rows"));
            assert_eq!(removed["deletedRowsCount"], json!(2), "{}", said("the rows which went"));
            assert_eq!(removed["deletedRows"].as_array().map(Vec::len), Some(2), "{}", said("the removed rows"));
            assert_eq!(removed["ids"].as_array().map(Vec::len), Some(2), "{}", said("their ids"));
            // Without a key API Maker knows (SQL without a schema), the rows stand for their ids.
            let rows = removed["deletedRows"].as_array().expect("rows");
            let ids: Vec<Value> = match kind.is_mongo() || family == "schema" {
                true => rows.iter().map(|row| row[kind.key].clone()).collect(),
                false => rows.clone(),
            };
            assert_eq!(removed["ids"].as_array().expect("ids"), &ids, "{}", said("the ids are the keys of the rows"));
            // `returnData: false` says what nothing says.
            let removed =
                call(Method::POST, api("/query/delete"), Some(json!({ "find": { "n": 3 }, "returnData": false })))
                    .await;
            assert_eq!(removed, json!({ "deletedRowsCount": 1 }), "{}", said("told not to answer its rows"));
            let removed = call(Method::POST, api("/query/delete"), Some(json!({ "find": { "n": 99 } }))).await;
            assert_eq!(removed, json!({ "deletedRowsCount": 0 }), "{}", said("a removal of no row"));

            if family == "schema" {
                // A master save answers its rows ; told not to, how many.
                let saved = call(Method::POST, api("/master-save"), Some(kind.rows(&[7, 8], 5))).await;
                assert_eq!(saved.as_array().map(Vec::len), Some(2), "{}", said("a master save"));
                let counted = call(Method::POST, api("/master-save?returnData=false"), Some(kind.rows(&[9], 5))).await;
                assert_eq!(counted, json!({ "savedRowsCount": 1 }), "{}", said("a master save told not to"));
                let removed = call(Method::POST, api("/query/delete"), Some(json!({ "find": { "n": 5 } }))).await;
                assert_eq!(removed, json!({ "deletedRowsCount": 3 }), "{}", said("the rows of the master saves"));
            }
        }

        // The code : `g.sys.db` passes `returnData` to the APIs.
        if node {
            let table = json!({ "instance": kind.instance, "database": kind.database, "collection": kind.table });
            let body = json!({ "table": table, "rows": kind.rows(&[11, 12, 13], 7), "group": { "n": 7 } });
            let got = call(Method::POST, format!("/api/custom-api/{api_path}/write_answers"), Some(body)).await;
            assert_eq!(got["counted"], json!({ "savedRowsCount": 3 }), "{} {}", said("code : a save"), short(&got));
            assert_eq!(got["updated"]["updatedRowsCount"], json!(3), "{}", said("code : an update"));
            assert_eq!(got["updated"]["updatedRows"].as_array().map(Vec::len), Some(3), "{}", said("code : its rows"));
            assert_eq!(got["removed"], json!({ "deletedRowsCount": 3 }), "{}", said("code : a removal"));
            assert_eq!(got["withRows"]["deletedRows"].as_array().map(Vec::len), Some(3), "{}", said("code : rows"));
            assert_eq!(got["withRows"]["ids"].as_array().map(Vec::len), Some(3), "{}", said("code : ids"));
        }
        tried.push(kind.instance);
    }

    // MongoDB says what it was asked : a removal by query without `returnData` asks for no row before it removes them,
    // with it, it asks for them.
    let mongo = kinds.iter().map(|(kind, _)| kind).find(|kind| kind.is_mongo()).expect("MongoDB");
    let database = installation.mongodb().await.database(&mongo.database);
    let many: Vec<Value> = (100..2100).map(|id| kind_row(mongo, id)).collect();
    call(Method::POST, mongo.api("gen", &api_path, "/save-single-or-multiple?returnData=false"), Some(json!(many)))
        .await;
    // The profiler starts again with nothing noted : what it notes next is what the next call asked.
    let watch = || {
        let database = database.clone();
        async move {
            database.run_command(bson::doc! { "profile": 0 }).await.expect("the profiler is off");
            let _ = database.collection::<bson::Document>("system.profile").drop().await;
            database.run_command(bson::doc! { "profile": 2 }).await.expect("the profiler is on");
        }
    };
    let asked = || {
        let database = database.clone();
        let namespace = format!("{}.{}", mongo.database, mongo.table);
        async move {
            let mut cursor = database
                .collection::<bson::Document>("system.profile")
                .find(bson::doc! { "ns": &namespace })
                .await
                .expect("the profiler");
            let mut operations = Vec::new();
            while cursor.advance().await.expect("a row of the profiler") {
                let row: bson::Document = cursor.deserialize_current().expect("a row of the profiler");
                operations.push(row.get_str("op").unwrap_or_default().to_owned());
            }
            operations
        }
    };
    watch().await;
    let removed =
        call(Method::POST, mongo.api("gen", &api_path, "/query/delete"), Some(json!({ "find": { "n": 50 } }))).await;
    assert_eq!(removed, json!({ "deletedRowsCount": 2000 }), "2,000 rows go");
    let operations = asked().await;
    assert!(operations.iter().any(|op| op == "remove"), "the rows were removed : {operations:?}");
    assert!(!operations.iter().any(|op| op == "query"), "no row was read before the removal : {operations:?}");
    call(Method::POST, mongo.api("gen", &api_path, "/save-single-or-multiple"), Some(json!(many[..10].to_vec()))).await;
    watch().await;
    let removed = call(
        Method::POST,
        mongo.api("gen", &api_path, "/query/delete"),
        Some(json!({ "find": { "n": 50 }, "returnData": true })),
    )
    .await;
    assert_eq!(removed["deletedRows"].as_array().map(Vec::len), Some(10), "10 rows, read before they went");
    let operations = asked().await;
    assert!(operations.iter().any(|op| op == "query"), "the rows were read : {operations:?}");
    database.run_command(bson::doc! { "profile": 0 }).await.expect("the profiler is off");

    for (kind, _) in &kinds {
        for (database, script) in &kind.gone {
            let body = json!({ "database": database, "script": script, "stopOnError": false });
            panel.data(Method::POST, &designer(kind.instance, "run-script"), Some(&body)).await;
        }
        if kind.is_mongo() {
            let _ = installation.mongodb().await.database(&kind.database).drop().await;
        }
    }
    eprintln!("the writes of many rows answered as asked in {tried:?}, code included : {node}");
    installation.end().await;
}

/// A row of MongoDB in the group the profiler watches.
fn kind_row(kind: &Kind, id: i64) -> Value {
    kind.rows(&[id], 50)[0].clone()
}
