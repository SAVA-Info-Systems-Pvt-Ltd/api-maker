//! The complex types of every kind of database through a whole server : vectors, JSON values, shapes, bytes, arrays,
//! intervals and booleans, written and read back
//!
//! - by the generated APIs (`/api/gen`) : a row saved, read by its id, changed by its id, found by a query, removed ;
//! - by the APIs of a schema (`/api/schema`) : the same, the schema made of the table as the panel makes it ;
//! - by the code of custom APIs (TypeScript on Node.js, on Bun and on Deno) : the same calls through `g.sys.db`, in the
//!   sandboxes of the account, and on the runners of the machine of the server (`runOnNativeProcess`) for the runtimes
//!   this machine has ; what the code is answered is what it answers with, and that is what the APIs of the schema
//!   answer ;
//! - by TypeScript which only reads, which the server runs itself with QuickJS (lean code).
//!
//! A row of MongoDB which holds a vector of BSON (binary data of the subtype 9) is read as its numbers.
//!
//! The test needs what a server needs (`tests/common`), and the servers of the kinds of database it tries : each kind
//! whose variable is set (the same variables as the tests of `am-core`) :
//!
//! ```sh
//! AM_TEST_MYSQL='mysql://root:scratch@127.0.0.1:33417'  AM_TEST_MARIADB='mysql://root:scratch@127.0.0.1:33418' \
//! AM_TEST_POSTGRESQL='postgres://postgres:scratch@127.0.0.1:54417/postgres' \
//!   cargo test -p am-server --test data_types -- --nocapture
//! ```
//!
//! MongoDB is the one of the installation (`AM_TEST_MONGODB`), in a database of its own. The servers are expected to
//! be recent : MySQL 9, MariaDB 11.7, PostgreSQL with pgvector (their vectors).
//!
//! The runtimes : `AM_TEST_DATA_TYPES_LANGUAGES=node` tries only those (all of them otherwise) ; the runners of this machine
//! are tried for the ones it has (`node`, `bun`, `deno`). When the agent libraries are
//! given (`AM_SANDBOX_CORE` for the sandboxes, `AM_NATIVE_CORE` for this machine, built from these very sources),
//! the test also checks that the agents answered the calls of the code, not the server.

#![allow(clippy::expect_used, reason = "a test says what it expects")]
#![allow(clippy::print_stderr, reason = "the test says what it tried")]

use http::Method;
use serde_json::{Value, json};

mod common;

use common::{COMMUNICATION, Installation, for_the_way, short};

/// The password of the API user every new account gets, through the settings of the test.
const API_USER_PASS: &str = "data-types-12345";

/// A text the panel was sent encrypted for the way (`passCommunication`), as it is.
fn from_the_way(sent: &str) -> String {
    am_crypto::passphrase::decrypt(am_crypto::passphrase::Cipher::Aes, sent, COMMUNICATION)
        .unwrap_or_else(|_| sent.to_owned())
}

/// A JSON value as the server writes JSON, its keys in order : two values which are the same value give the same text
/// (`2.0` and `2`, `{"b":1,"a":2}` and `{"a":2,"b":1}`).
fn normal(value: &Value) -> String {
    fn sorted(value: bson::Bson) -> bson::Bson {
        match value {
            bson::Bson::Document(object) => {
                let mut pairs: Vec<(String, bson::Bson)> = object.into_iter().collect();
                pairs.sort_by(|(one, _), (other, _)| one.cmp(other));
                bson::Bson::Document(pairs.into_iter().map(|(key, value)| (key, sorted(value))).collect())
            }
            bson::Bson::Array(items) => bson::Bson::Array(items.into_iter().map(sorted).collect()),
            other => other,
        }
    }
    let bson = am_value::json::parse(&value.to_string()).expect("JSON");
    am_value::json::to_string(&sorted(bson))
}

fn assert_same(found: &Value, expected: &Value, said: &str) {
    assert_eq!(normal(found), normal(expected), "{said}\n found {}\n expected {}", short(found), short(expected));
}

/// The columns of `row` which `expected` names, with their values.
fn columns_of(row: &Value, expected: &Value) -> Value {
    let mut picked = serde_json::Map::new();
    for name in expected.as_object().expect("an object").keys() {
        picked.insert(name.clone(), row.get(name).cloned().unwrap_or(Value::Null));
    }
    Value::Object(picked)
}

/// A kind of database the test tries : its instance, the table it makes, and the values of one row.
struct Kind {
    /// The name of the instance, and the key of its connection string in the secret.
    instance: &'static str,
    kind: &'static str,
    /// The database and the table, as the path of an API names them.
    database: String,
    table: String,
    key: &'static str,
    id: Value,
    /// The statements which make the table, each run in the database it names (`""` : the one of the connection).
    scripts: Vec<(String, String)>,
    /// What removes it.
    gone: Vec<(String, String)>,
    /// A row, and what its columns are read as.
    row: Value,
    read: Value,
    /// Values the row is changed to, and what they are read as.
    change: Value,
    changed: Value,
}

impl Kind {
    fn api(&self, family: &str, api_path: &str, rest: &str) -> String {
        format!("/api/{family}/{api_path}/{}/{}/{}{rest}", self.instance, self.database, self.table)
    }

    /// What the code of a custom API is sent : the calls it makes, as the APIs take them.
    fn plan(&self) -> Value {
        let table = json!({ "instance": self.instance, "database": self.database, "collection": self.table });
        let with = |more: Value| {
            let mut call = table.clone();
            call.as_object_mut().expect("an object").extend(more.as_object().cloned().unwrap_or_default());
            call
        };
        let find = json!({ self.key: self.id.clone() });
        json!({
            "instance": self.instance, "database": self.database, "collection": self.table,
            "id": self.id, "row": self.row, "change": self.change, "find": find,
            "save": with(json!({ "saveData": self.row })),
            "get": with(json!({ "id": self.id })),
            "update": with(json!({ "id": self.id, "updateData": self.change })),
            "query": with(json!({ "find": find })),
            "remove": with(json!({ "id": self.id })),
        })
    }
}

/// A kind of database the test tries, and the connection string of its server.
type Tried = (Kind, String);

/// The kinds of database this machine has a server of, with what each makes and writes.
fn kinds(mongodb: &str) -> Vec<Tried> {
    let pid = std::process::id();
    let vector = json!([1.5, 2, 3]);
    let document = json!({ "a": [1, { "b": null }], "c": "x" });
    let buffer = |data: &[u8]| json!({ "type": "Buffer", "data": data });
    let mut found = Vec::new();

    // MongoDB : the server of the installation, a database of its own.
    let database = format!("am_types_{pid}");
    found.push((
        Kind {
            instance: "mongodb",
            kind: "MONGO_DB",
            database,
            table: "items".to_owned(),
            key: "_id",
            id: json!("6ad5a0f0a1b2c3d4e5f60718"),
            scripts: Vec::new(),
            gone: Vec::new(),
            // A schema of MongoDB is made of what its documents hold : a list of one kind of item.
            row: json!({ "_id": "6ad5a0f0a1b2c3d4e5f60718", "name": "a", "n": 1, "embedding": vector, "doc": { "a": [{ "b": 1 }], "c": "x" } }),
            read: json!({ "embedding": vector, "doc": { "a": [{ "b": 1 }], "c": "x" } }),
            change: json!({ "embedding": [4, 5, 0.5], "doc": { "a": [{ "b": 2 }, { "b": 3 }], "c": "y" } }),
            changed: json!({ "embedding": [4, 5, 0.5], "doc": { "a": [{ "b": 2 }, { "b": 3 }], "c": "y" } }),
        },
        mongodb.to_owned(),
    ));

    let mysql_family = |instance: &'static str, kind: &'static str, server: String, mariadb: bool| {
        let database = format!("am_types_{pid}_{}", if mariadb { "maria" } else { "my" });
        let doc_read = if mariadb { json!(r#"{"a":[1,{"b":null}],"c":"x"}"#) } else { document.clone() };
        let doc_changed = if mariadb { json!(r#"[1,"two"]"#) } else { json!([1, "two"]) };
        (
            Kind {
                instance,
                kind,
                database: database.clone(),
                table: "items".to_owned(),
                key: "id",
                id: json!(1),
                scripts: vec![
                    (String::new(), format!("DROP DATABASE IF EXISTS `{database}`;\nCREATE DATABASE `{database}`;")),
                    (
                        database.clone(),
                        "CREATE TABLE items (id INT PRIMARY KEY, name VARCHAR(40), n INT, embedding VECTOR(3), doc JSON, place POINT, photo BLOB);"
                            .to_owned(),
                    ),
                ],
                gone: vec![(String::new(), format!("DROP DATABASE `{database}`;"))],
                row: json!({
                    "id": 1, "name": "a", "n": 1, "embedding": vector, "doc": document,
                    "place": { "type": "Point", "coordinates": [1, 2] }, "photo": buffer(&[1, 2, 3]),
                }),
                read: json!({ "embedding": vector, "doc": doc_read, "place": { "x": 1, "y": 2 }, "photo": buffer(&[1, 2, 3]) }),
                change: json!({ "embedding": [4, 5, 0.5], "doc": [1, "two"], "place": { "x": 3, "y": 4 }, "photo": buffer(&[9]) }),
                changed: json!({ "embedding": [4, 5, 0.5], "doc": doc_changed, "place": { "x": 3, "y": 4 }, "photo": buffer(&[9]) }),
            },
            server,
        )
    };
    if let Ok(server) = std::env::var("AM_TEST_MYSQL") {
        found.push(mysql_family("mysql_8", "MYSQL_DB", server, false));
    }
    if let Ok(server) = std::env::var("AM_TEST_MARIADB") {
        found.push(mysql_family("mariadb", "MARIA_DB", server.replacen("mysql://", "mariadb://", 1), true));
    }

    if let Ok(server) = std::env::var("AM_TEST_POSTGRESQL") {
        let schema = format!("am_types_{pid}");
        let database = server.rsplit_once('/').map_or("postgres", |(_, database)| database).to_owned();
        found.push((
            Kind {
                instance: "postgresql",
                kind: "POSTGRE_SQL_DB",
                database,
                table: format!("{schema}.items"),
                key: "id",
                id: json!(1),
                scripts: vec![(
                    String::new(),
                    format!(
                        "CREATE EXTENSION IF NOT EXISTS vector;\nDROP SCHEMA IF EXISTS {schema} CASCADE;\nCREATE SCHEMA {schema};\nCREATE TABLE {schema}.items (id integer PRIMARY KEY, name text, n integer, embedding vector(3), doc jsonb, tags text[], spent interval, photo bytea);"
                    ),
                )],
                gone: vec![(String::new(), format!("DROP SCHEMA {schema} CASCADE;"))],
                row: json!({
                    "id": 1, "name": "a", "n": 1, "embedding": vector, "doc": document, "tags": ["x", "y z"],
                    "spent": { "days": 1, "hours": 2 }, "photo": buffer(&[1, 2, 3]),
                }),
                read: json!({
                    "embedding": vector, "doc": document, "tags": ["x", "y z"], "spent": { "days": 1, "hours": 2 },
                    "photo": buffer(&[1, 2, 3]),
                }),
                change: json!({ "embedding": [4, 5, 0.5], "doc": [1, "two"], "tags": ["q"], "spent": { "days": 3 }, "photo": buffer(&[9]) }),
                changed: json!({ "embedding": [4, 5, 0.5], "doc": [1, "two"], "tags": ["q"], "spent": { "days": 3 }, "photo": buffer(&[9]) }),
            },
            server,
        ));
    }
    found
}

/// The code of a custom API, on each runtime : it saves the row of its request, reads it by its id, changes it,
/// finds it by a query and removes it, and answers with what it read (`{ got, updated, found }`).
fn code_of(language: &str) -> &'static str {
    match language {
        "node" | "bun" | "deno" => {
            "async function main(g) {\n    const b = g.req.body;\n    await g.sys.db.saveSingleOrMultiple(b.save);\n    const got = await g.sys.db.getById(b.get);\n    const updated = await g.sys.db.updateById(b.update);\n    const found = await g.sys.db.query(b.query);\n    await g.sys.db.removeById(b.remove);\n    return { got, updated, found };\n}\nmodule.exports = main;\n"
        }
        other => panic!("no code in {other}"),
    }
}

/// The language a runtime is written in, as a custom API names it, and its runtime when that is not the default one.
fn language_of(runtime: &str) -> (&'static str, Option<&'static str>) {
    match runtime {
        "node" => ("typescript", Some("node")),
        "bun" => ("typescript", Some("bun")),
        "deno" => ("typescript", Some("deno")),
        other => panic!("no language for {other}"),
    }
}

/// Whether this machine has the program of a runtime : its runner can run here (`runOnNativeProcess`).
fn on_this_machine(runtime: &str) -> bool {
    let (program, version) = match runtime {
        "node" => ("node", "--version"),
        "bun" => ("bun", "--version"),
        "deno" => ("deno", "--version"),
        _ => return false,
    };
    std::process::Command::new(program).arg(version).output().is_ok_and(|output| output.status.success())
}

/// The settings of a custom API open to everybody, on this machine when `native` says so.
fn settings_of(name: &str, native: bool) -> String {
    format!(
        "import * as T from 'types';\nlet customApi: T.ICustomApiSettingsTypes = <any>{{\n    name: '{name}',\n    path: '/{name}',\n    requestMethod: T.ERequestMethod.POST,\n    enableCaching: false,\n    apiAccessType: T.EAPIAccessType.IS_PUBLIC,\n    customApiTimeoutInSeconds: 900,\n    runOnNativeProcess: {native},\n}};\nmodule.exports = customApi;\n"
    )
}

#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn every_complex_type_goes_through_the_apis_and_the_code_of_every_runtime() {
    let more: Vec<(&str, &str)> = vec![("am__defaultCreation__apiUserPass", API_USER_PASS)];
    let Some(mut installation) = Installation::start("data_types", &more).await else { return };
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
        if kind.kind != "MONGO_DB" {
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
    // A request as the API user : the status and the answer.
    let send = |method: Method, path: String, body: Option<Value>| {
        let token = token.clone();
        async move {
            let bytes = body.map(|body| serde_json::to_vec(&body).expect("JSON")).unwrap_or_default();
            let client = hyper_util::client::legacy::Client::builder(hyper_util::rt::TokioExecutor::new())
                .build_http::<http_body_util::Full<bytes::Bytes>>();
            let request = http::Request::builder()
                .method(method)
                .uri(format!("http://127.0.0.1:{}{path}", installation.port))
                .header("content-type", "application/json")
                .header("x-am-authorization", token)
                .body(http_body_util::Full::new(bytes::Bytes::from(bytes)))
                .expect("a request");
            let response = client.request(request).await.expect("the server answers");
            let status = response.status().as_u16();
            let bytes = http_body_util::BodyExt::collect(response.into_body()).await.expect("a body").to_bytes();
            (status, serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null))
        }
    };
    // A request which has to succeed : its data.
    let call = |method: Method, path: String, body: Option<Value>| {
        let send = &send;
        async move {
            let (status, answer) = send(method.clone(), path.clone(), body).await;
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

    let mut tried = Vec::new();
    for (kind, _) in &kinds {
        // The table.
        for (database, script) in &kind.scripts {
            let body = json!({ "database": database, "script": script, "stopOnError": true });
            let ran = panel.data(Method::POST, &designer(kind.instance, "run-script"), Some(&body)).await;
            assert_eq!(ran["failed"], json!(0), "{} : {}", kind.instance, short(&ran));
        }

        // The generated APIs.
        let generated = |rest: &str| kind.api("gen", &api_path, rest);
        let by_id = format!("/{}/{}", kind.id.as_str().map_or_else(|| kind.id.to_string(), str::to_owned), kind.key);
        call(Method::POST, generated("/save-single-or-multiple"), Some(kind.row.clone())).await;
        let row = call(Method::GET, generated(&format!("/get-by-id{by_id}")), None).await;
        assert_same(&columns_of(&row, &kind.read), &kind.read, &format!("{} : read by a generated API", kind.instance));
        call(Method::PUT, generated(&format!("/update-by-id{by_id}")), Some(kind.change.clone())).await;
        let row = call(Method::GET, generated(&format!("/get-by-id{by_id}")), None).await;
        assert_same(
            &columns_of(&row, &kind.changed),
            &kind.changed,
            &format!("{} : changed by a generated API", kind.instance),
        );
        let found = call(Method::POST, generated("/query"), Some(json!({ "find": { kind.key: kind.id } }))).await;
        assert_same(&found, &json!([row]), &format!("{} : found by a generated API", kind.instance));

        // MongoDB : a vector of BSON, written by another program, is read as its numbers.
        if kind.kind == "MONGO_DB" {
            let vector = bson::Binary {
                subtype: bson::spec::BinarySubtype::Vector,
                bytes: vec![0x27, 0, 0, 0, 0xC0, 0x3F, 0, 0, 0, 0x40],
            };
            let client = installation.mongodb().await;
            client
                .database(&kind.database)
                .collection::<bson::Document>("items")
                .update_one(bson::doc! { "name": "a" }, bson::doc! { "$set": { "packed": vector } })
                .await
                .expect("a vector of BSON");
            let row = call(Method::GET, generated(&format!("/get-by-id{by_id}")), None).await;
            assert_same(&row["packed"], &json!([1.5, 2]), "a vector of BSON");
            client
                .database(&kind.database)
                .collection::<bson::Document>("items")
                .update_one(bson::doc! { "name": "a" }, bson::doc! { "$unset": { "packed": 1 } })
                .await
                .expect("the vector goes");
        }

        // The schema of the table, as the panel makes it of what the table is.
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
        call(Method::DELETE, generated(by_id.as_str()), None).await;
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

        // The APIs of the schema.
        let of_schema = |rest: &str| kind.api("schema", &api_path, rest);
        call(Method::POST, of_schema("/save-single-or-multiple"), Some(kind.row.clone())).await;
        let read = call(
            Method::GET,
            of_schema(&format!("/get-by-id/{}", kind.id.as_str().map_or_else(|| kind.id.to_string(), str::to_owned))),
            None,
        )
        .await;
        assert_same(
            &columns_of(&read, &kind.read),
            &kind.read,
            &format!("{} : read by the API of a schema", kind.instance),
        );
        let updated = call(
            Method::PUT,
            of_schema(&format!(
                "/update-by-id/{}",
                kind.id.as_str().map_or_else(|| kind.id.to_string(), str::to_owned)
            )),
            Some(kind.change.clone()),
        )
        .await;
        assert_same(
            &columns_of(&updated, &kind.changed),
            &kind.changed,
            &format!("{} : changed by the API of a schema", kind.instance),
        );
        let found = call(Method::POST, of_schema("/query"), Some(json!({ "find": { kind.key: kind.id } }))).await;
        assert_same(&found, &json!([updated]), &format!("{} : found by the API of a schema", kind.instance));
        call(
            Method::DELETE,
            of_schema(&format!("/{}", kind.id.as_str().map_or_else(|| kind.id.to_string(), str::to_owned))),
            None,
        )
        .await;
        tried.push((kind, read, updated));
    }

    // TypeScript which only reads : the server runs it itself, with QuickJS.
    let lean = "lean_types";
    let lean_code =
        "async function main(g) {\n    return await g.sys.db.getById(g.req.body.get);\n}\nmodule.exports = main;\n";
    panel
        .data(
            Method::POST,
            "/api/sites/functions",
            Some(&json!({ "user": user, "apiDocs": "", "functionBasicInfo": settings_of(lean, false), "functionCode": lean_code })),
        )
        .await;
    for (kind, read, _) in &tried {
        let of_schema = |rest: &str| kind.api("schema", &api_path, rest);
        call(Method::POST, of_schema("/save-single-or-multiple"), Some(kind.row.clone())).await;
        let before = am_core::lean_runs_done();
        let got = call(Method::POST, format!("/api/custom-api/{api_path}/{lean}"), Some(kind.plan())).await;
        assert_same(&got, read, &format!("{} : read by lean code", kind.instance));
        assert!(am_core::lean_runs_done() > before, "{} : the server ran the code itself, with QuickJS", kind.instance);
        call(
            Method::DELETE,
            of_schema(&format!("/{}", kind.id.as_str().map_or_else(|| kind.id.to_string(), str::to_owned))),
            None,
        )
        .await;
    }

    // The code of custom APIs on every runtime, in the sandboxes of the account and on this machine.
    let languages: Vec<String> = std::env::var("AM_TEST_DATA_TYPES_LANGUAGES").map_or_else(
        |_| ["node", "bun", "deno"].map(str::to_owned).to_vec(),
        |said| said.split(',').map(str::trim).filter(|name| !name.is_empty()).map(str::to_owned).collect(),
    );
    let agents_in_sandboxes = std::env::var_os("AM_SANDBOX_CORE").is_some();
    let agents_on_this_machine = std::env::var_os("AM_NATIVE_CORE").is_some();
    let mut ran = Vec::new();
    for runtime in &languages {
        for native in [false, true] {
            if native && !on_this_machine(runtime) {
                continue;
            }
            let (language, code_runtime) = language_of(runtime);
            let name = format!("types_{runtime}_{}", if native { "native" } else { "sandbox" });
            let mut api = json!({
                "user": user, "apiDocs": "", "functionBasicInfo": settings_of(&name, native),
                "functionCode": code_of(runtime), "codeLanguage": language,
            });
            if let Some(code_runtime) = code_runtime {
                api["codeRuntime"] = json!(code_runtime);
            }
            panel.data(Method::POST, "/api/sites/functions", Some(&api)).await;
            for (kind, read, updated) in &tried {
                let before = am_core::sys::calls_answered();
                let answer = call(Method::POST, format!("/api/custom-api/{api_path}/{name}"), Some(kind.plan())).await;
                let said = format!("{} in {name}", kind.instance);
                assert_same(&columns_of(&answer["got"], &kind.read), &kind.read, &format!("{said} : read"));
                assert_same(&answer["got"], read, &format!("{said} : the row read, as the API of the schema reads it"));
                assert_same(&answer["updated"], updated, &format!("{said} : the row changed"));
                assert_same(&answer["found"], &json!([updated]), &format!("{said} : the rows found"));
                // The agent of the runner answers the calls of the code, where the code runs : the server answers
                // none.
                let agents = if native { agents_on_this_machine } else { agents_in_sandboxes };
                if agents {
                    assert_eq!(am_core::sys::calls_answered(), before, "{said} : the agent answered every call");
                }
            }
            ran.push(name);
        }
    }

    for (kind, _) in &kinds {
        for (database, script) in &kind.gone {
            let body = json!({ "database": database, "script": script, "stopOnError": false });
            panel.data(Method::POST, &designer(kind.instance, "run-script"), Some(&body)).await;
        }
        if kind.kind == "MONGO_DB" {
            let _ = installation.mongodb().await.database(&kind.database).drop().await;
        }
    }
    eprintln!(
        "the complex types went through {:?}, and the code of {ran:?}",
        kinds.iter().map(|(kind, _)| kind.instance).collect::<Vec<_>>()
    );
    installation.end().await;
}
