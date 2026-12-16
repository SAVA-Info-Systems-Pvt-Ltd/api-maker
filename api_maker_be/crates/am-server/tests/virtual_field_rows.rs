//! Every write which takes rows (master save, save single or multiple, update and replace by id) saves the rows of the
//! virtual fields of a row with it, in the tables of the fields, each one linked to the row : the column of the row the
//! field links by (`s_columnVirtualLinker`) gives its value to the column of the rows which holds it
//! (`t_columnVirtualLinker`). The schemas here name neither column, but for one field : the rows are linked by the
//! primary key of the row and the one column of their table which refers back to its table, as `deep` reads them back.
//! Through a whole server, in every kind of database this machine has a server of.
//!
//! A master save :
//!
//! - a branch with its contact persons (`cps`), theirs (`cscs`), its own `cscs` and its notes (linked by its `code`) ;
//! - a branch which is there : changed, its contact persons changed and added, or only added (no column of the branch to
//!   change : nothing is written to it) ;
//! - a field before a column which refers to another table in the row : the rows of the field wait for the branch ;
//! - the answer of a master save with `deep` : the rows of a field, read back as they were linked ;
//! - several branches at once, told to answer how many ;
//! - categories under categories : the rows of a field which go into the table of the row ;
//! - a master save which selects what it answers : what links the rows is read all the same, and left out of the
//!   answer ;
//! - what can not be linked is refused, and nothing is left : a field whose rows have no column which refers back, a
//!   row without the value its rows are linked by, a row of a field which is wrong ;
//! - the code of a custom API, through `g.sys.db.masterSave`.
//!
//! The other writes :
//!
//! - a save of one row, of several rows (each one's rows go with it, whatever order the database reads them back in), of
//!   rows told to answer how many, of a row answered with `deep` ;
//! - an update by id which changes the branch and its persons, adds a person, or only adds one ; one of a branch which is
//!   not there (its persons are not saved) ; a replace by id (MongoDB) ;
//! - a field whose rows can not be linked refuses the save before anything is written ;
//! - the code of a custom API, through `g.sys.db.saveSingleOrMultiple` and `g.sys.db.updateById`.
//!
//! The test needs what a server needs (`tests/common`), and the servers of the kinds of database it tries : MongoDB
//! always, and each kind whose variable is set, as for `write_answers` :
//!
//! ```sh
//! AM_TEST_MONGODB='mongodb://127.0.0.1:27197/am_test_all?replicaSet=rs0&directConnection=true' \
//! AM_TEST_REDIS=127.0.0.1:6497 AM_TEST_SANDBOX_DOCKER=1 \
//! AM_TEST_MYSQL='mysql://root:scratch@127.0.0.1:33417'  AM_TEST_MARIADB='mysql://root:scratch@127.0.0.1:33418' \
//! AM_TEST_POSTGRESQL='postgres://postgres:scratch@127.0.0.1:54417/postgres' \
//!   cargo test -p am-server --test virtual_field_rows -- --nocapture
//! ```

#![allow(clippy::expect_used, reason = "a test says what it expects")]
#![allow(clippy::print_stderr, reason = "the test says what it tried")]
#![allow(clippy::too_many_lines, reason = "one test walks through every write which takes rows")]

use std::future::Future;
use std::pin::Pin;

use http::Method;
use serde_json::{Value, json};

mod common;

use common::{COMMUNICATION, Installation, for_the_way, short};

/// The password of the API user every new account gets, through the settings of the test.
const API_USER_PASS: &str = "master-virtual-12345";

/// The tables of the test, by their plain names.
const TABLES: [&str; 7] = ["managers", "branches", "cps", "cscs", "branch_notes", "strays", "categories"];

/// A text the panel was sent encrypted for the way (`passCommunication`), as it is.
fn from_the_way(sent: &str) -> String {
    am_crypto::passphrase::decrypt(am_crypto::passphrase::Cipher::Aes, sent, COMMUNICATION)
        .unwrap_or_else(|_| sent.to_owned())
}

/// A kind of database the test tries : its instance, and the tables it makes.
struct Kind {
    /// The name of the instance, and the key of its connection string in the secret.
    instance: &'static str,
    kind: &'static str,
    /// The database as the path of an API names it.
    database: String,
    /// What the names of the tables start with in the path of an API (`am_mvf_1.` : a schema of PostgreSQL).
    prefix: String,
    /// The primary key of every table.
    key: &'static str,
    /// The statements which make the tables, each run in the database it names (`""` : the one of the connection).
    scripts: Vec<(String, String)>,
    /// What removes them.
    gone: Vec<(String, String)>,
}

impl Kind {
    fn is_mongo(&self) -> bool {
        self.kind == "MONGO_DB"
    }

    /// A table of the test, as the path of an API and the schemas name it.
    fn table(&self, name: &str) -> String {
        format!("{}{name}", self.prefix)
    }

    /// The path of an API of a table of the test, below `/api/schema`.
    fn api(&self, api_path: &str, table: &str, rest: &str) -> String {
        format!("/api/schema/{api_path}/{}/{}/{}{rest}", self.instance, self.database, self.table(table))
    }

    /// The code of the schema of a table : no schema names the columns its virtual fields link by, but the one of the
    /// notes of the branches.
    fn schema(&self, table: &str) -> String {
        let (id, key_type, relation) = if self.is_mongo() {
            ("_id: <ISchemaProperty>{ __type: EType.objectId, isPrimaryKey: true }", "objectId", "collection")
        } else {
            (
                "id: <ISchemaProperty>{ __type: EType.number, isPrimaryKey: true, isAutoIncrementByDB: true }",
                "number",
                "table",
            )
        };
        let to =
            |name: &str| format!("<ISchemaProperty>{{ __type: EType.{key_type}, {relation}: '{}' }}", self.table(name));
        let virtual_of = |name: &str| {
            format!(
                "<ISchemaProperty>{{ __type: EType.{key_type}, isVirtualField: true, {relation}: '{}' }}",
                self.table(name)
            )
        };
        let text = "<ISchemaProperty>{ __type: EType.string }";
        let columns: Vec<(&str, String)> = match table {
            "managers" | "strays" => vec![("name", text.to_owned())],
            "branches" => vec![
                ("name", text.to_owned()),
                ("code", text.to_owned()),
                ("manager_id", to("managers")),
                ("cps", virtual_of("cps")),
                ("cscs", virtual_of("cscs")),
                (
                    "notes",
                    format!(
                        "<ISchemaProperty>{{ __type: EType.string, isVirtualField: true, {relation}: '{}', s_columnVirtualLinker: 'code', t_columnVirtualLinker: 'branch_code' }}",
                        self.table("branch_notes")
                    ),
                ),
                ("strays", virtual_of("strays")),
            ],
            "cps" => vec![("name", text.to_owned()), ("branch_id", to("branches")), ("cscs", virtual_of("cscs"))],
            "cscs" => vec![
                ("name", text.to_owned()),
                (
                    "branch_id",
                    format!(
                        "<ISchemaProperty>{{ __type: EType.{key_type}, {relation}: '{}', validations: {{ required: true }} }}",
                        self.table("branches")
                    ),
                ),
                ("cp_id", to("cps")),
            ],
            "branch_notes" => vec![("content", text.to_owned()), ("branch_code", text.to_owned())],
            "categories" => {
                vec![("name", text.to_owned()), ("parent_id", to("categories")), ("children", virtual_of("categories"))]
            }
            other => panic!("no table {other}"),
        };
        let mut code = format!(
            "import {{ EType, ISchemaType, ISchemaProperty }} from 'types';\nconst schema: ISchemaType = {{\n    {id},\n"
        );
        for (name, property) in columns {
            code.push_str(&format!("    {name}: {property},\n"));
        }
        code.push_str("};\nmodule.exports = { schema };\n");
        code
    }
}

/// The columns of the tables of SQL, after their key : `(table, columns)`, each column `(name, holds text)`.
const COLUMNS: [(&str, &[(&str, bool)]); 7] = [
    ("managers", &[("name", true)]),
    ("branches", &[("name", true), ("code", true), ("manager_id", false)]),
    ("cps", &[("name", true), ("branch_id", false)]),
    ("cscs", &[("name", true), ("branch_id", false), ("cp_id", false)]),
    ("branch_notes", &[("content", true), ("branch_code", true)]),
    ("strays", &[("name", true)]),
    ("categories", &[("name", true), ("parent_id", false)]),
];

/// The statements which make the tables of SQL : `key` is how the key of a table is written, `text` and `number` the
/// types of the other columns, `quote` how a name is written.
fn creates(
    table: &dyn Fn(&str) -> String,
    key: &str,
    text: &str,
    number: &str,
    quote: &dyn Fn(&str) -> String,
) -> String {
    COLUMNS
        .iter()
        .map(|(name, columns)| {
            let columns: Vec<String> = columns
                .iter()
                .map(|(column, holds_text)| format!("{} {}", quote(column), if *holds_text { text } else { number }))
                .collect();
            format!("CREATE TABLE {} ({} {key}, {})", table(name), quote("id"), columns.join(", "))
        })
        .collect::<Vec<_>>()
        .join(";\n")
}

/// A kind of database the test tries, and the connection string of its server.
type Tried = (Kind, String);

/// The kinds of database this machine has a server of.
fn kinds(mongodb: &str) -> Vec<Tried> {
    let pid = std::process::id();
    let plain = |name: &str| name.to_owned();
    let mut found = vec![(
        Kind {
            instance: "mongodb",
            kind: "MONGO_DB",
            database: format!("am_mvf_{pid}"),
            prefix: String::new(),
            key: "_id",
            scripts: Vec::new(),
            gone: Vec::new(),
        },
        mongodb.to_owned(),
    )];
    let mysql_family = |instance: &'static str, kind: &'static str, server: String, suffix: &str| {
        let database = format!("am_mvf_{pid}_{suffix}");
        let tables =
            creates(&plain, "INT AUTO_INCREMENT PRIMARY KEY", "VARCHAR(60)", "INT", &|name| format!("`{name}`"));
        (
            Kind {
                instance,
                kind,
                database: database.clone(),
                prefix: String::new(),
                key: "id",
                scripts: vec![
                    (String::new(), format!("DROP DATABASE IF EXISTS `{database}`;\nCREATE DATABASE `{database}`;")),
                    (database.clone(), format!("{tables};")),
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
        let schema = format!("am_mvf_{pid}");
        let database = server.rsplit_once('/').map_or("postgres", |(_, database)| database).to_owned();
        let tables = creates(&|name| format!("{schema}.{name}"), "SERIAL PRIMARY KEY", "text", "integer", &plain);
        found.push((
            Kind {
                instance: "postgresql",
                kind: "POSTGRE_SQL_DB",
                database,
                prefix: format!("{schema}."),
                key: "id",
                scripts: vec![(
                    String::new(),
                    format!("DROP SCHEMA IF EXISTS {schema} CASCADE;\nCREATE SCHEMA {schema};\n{tables};"),
                )],
                gone: vec![(String::new(), format!("DROP SCHEMA {schema} CASCADE;"))],
            },
            server,
        ));
    }
    found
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

/// The names of rows, sorted.
fn names(rows: &[Value]) -> Vec<String> {
    let mut names: Vec<String> = rows.iter().map(|row| row["name"].as_str().unwrap_or_default().to_owned()).collect();
    names.sort_unstable();
    names
}

/// The row of a name.
fn named<'r>(rows: &'r [Value], name: &str) -> &'r Value {
    rows.iter().find(|row| row["name"] == json!(name)).unwrap_or_else(|| panic!("no row {name} in {rows:?}"))
}

/// What a request answered : its status, and its body as JSON.
type Answered = (u16, Value);

/// A request as the API user.
type Send<'a> = Box<dyn Fn(Method, String, Option<Value>) -> Pin<Box<dyn Future<Output = Answered> + 'a>> + 'a>;

/// The code of the custom API : a save, an update by id or a master save through `g.sys.db`.
const CODE: &str = r"async function main(g) {
    const b = g.req.body;
    if (b.mode === 'save') return await g.sys.db.saveSingleOrMultiple({ ...b.table, saveData: b.row });
    if (b.mode === 'update') return await g.sys.db.updateById({ ...b.table, id: b.id, updateData: b.row });
    return await g.sys.db.masterSave({ ...b.table, saveData: b.row });
}
module.exports = main;
";

#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn every_write_links_the_rows_of_virtual_fields_to_their_row() {
    let more: Vec<(&str, &str)> = vec![
        ("am__defaultCreation__apiUserPass", API_USER_PASS),
        // Sandbox images of its own : the server removes the images of its repository no account of its database asks
        // for, and the other servers of the machine use the default one.
        ("am__sandbox__imageName__sandboxNode", "am/sandbox-mvf-test-node"),
    ];
    let Some(mut installation) = Installation::start("master_virtual", &more).await else { return };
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
    let port = installation.port;
    let send: Send<'_> = Box::new(move |method: Method, path: String, body: Option<Value>| {
        let token = token.clone();
        Box::pin(async move {
            let bytes = body.map(|body| serde_json::to_vec(&body).expect("JSON")).unwrap_or_default();
            let client = hyper_util::client::legacy::Client::builder(hyper_util::rt::TokioExecutor::new())
                .build_http::<http_body_util::Full<bytes::Bytes>>();
            let request = http::Request::builder()
                .method(method)
                .uri(format!("http://127.0.0.1:{port}{path}"))
                .header("content-type", "application/json")
                .header("x-am-authorization", token)
                .body(http_body_util::Full::new(bytes::Bytes::from(bytes)))
                .expect("a request");
            let response = client.request(request).await.expect("the server answers");
            let status = response.status().as_u16();
            let bytes = http_body_util::BodyExt::collect(response.into_body()).await.expect("a body").to_bytes();
            (status, serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null))
        })
    });
    let designer =
        |instance: &str, page: &str| format!("/api/sites/instances/{api_path}/table-designer/{instance}/{page}");

    // The custom API whose code saves through `g.sys.db`, on the runner of this machine.
    let node = std::process::Command::new("node").arg("--version").output().is_ok_and(|output| output.status.success());
    if node {
        let settings = "import * as T from 'types';\nlet customApi: T.ICustomApiSettingsTypes = <any>{\n    name: 'master_virtual',\n    path: '/master_virtual',\n    requestMethod: T.ERequestMethod.POST,\n    enableCaching: false,\n    apiAccessType: T.EAPIAccessType.IS_PUBLIC,\n    customApiTimeoutInSeconds: 300,\n    runOnNativeProcess: true,\n};\nmodule.exports = customApi;\n";
        let api = json!({ "user": user, "apiDocs": "", "functionBasicInfo": settings, "functionCode": CODE });
        panel.data(Method::POST, "/api/sites/functions", Some(&api)).await;
    }

    let mut tried = Vec::new();
    for (kind, _) in &kinds {
        for (database, script) in &kind.scripts {
            let body = json!({ "database": database, "script": script, "stopOnError": true });
            let ran = panel.data(Method::POST, &designer(kind.instance, "run-script"), Some(&body)).await;
            assert_eq!(ran["failed"], json!(0), "{} : {}", kind.instance, short(&ran));
        }
        for table in TABLES {
            panel
                .data(
                    Method::POST,
                    "/api/sites/schemas",
                    Some(&json!({
                        "instanceName": kind.instance, "databaseName": kind.database, "collectionName": kind.table(table),
                        "propertiesCode": kind.schema(table), "user": user,
                    })),
                )
                .await;
        }
        master_saves(kind, &api_path, &send, node).await;
        tried.push(kind.instance);
        eprintln!("{} : done", kind.instance);
    }

    for (kind, _) in &kinds {
        for (database, script) in &kind.gone {
            let body = json!({ "database": database, "script": script, "stopOnError": false });
            panel.data(Method::POST, &designer(kind.instance, "run-script"), Some(&body)).await;
        }
        if kind.is_mongo() {
            let _ = installation.mongodb().await.database(&kind.database).drop().await;
        }
    }
    eprintln!("the rows of virtual fields were linked to their rows in {tried:?}, code included : {node}");
    installation.end().await;
}

/// The master saves of one kind of database.
async fn master_saves(kind: &Kind, api_path: &str, send: &Send<'_>, node: bool) {
    let key = kind.key;
    let said = |what: &str| format!("{} : {what}", kind.instance);
    let api = |table: &str, rest: &str| kind.api(api_path, table, rest);
    // A call which has to work : its data. A body of `null` is no body.
    let call = |method: Method, path: String, body: Value| async move {
        let sent = (!body.is_null()).then(|| body.clone());
        let (status, answer) = send(method.clone(), path.clone(), sent).await;
        let no_errors = match answer.get("errors") {
            None | Some(Value::Null) => true,
            Some(Value::Array(errors)) => errors.is_empty(),
            Some(_) => false,
        };
        assert!(
            (200..300).contains(&status) && answer["success"] == json!(true) && no_errors,
            "{method} {path} {} : {status} {}",
            short(&body),
            short(&answer)
        );
        answer["data"].clone()
    };
    let save = |body: Value| call(Method::POST, api("branches", "/master-save"), body);
    // The rows of a table `find` matches.
    let rows = |table: &str, find: Value| {
        let path = api(table, "/query");
        async move {
            let found = call(Method::POST, path, json!({ "find": find })).await;
            found.as_array().cloned().unwrap_or_else(|| panic!("a list : {}", short(&found)))
        }
    };
    // A master save which has to be refused : the message of its first error.
    let refused = |path: String, body: Value| async move {
        let (status, answer) = send(Method::POST, path.clone(), Some(body.clone())).await;
        assert_eq!(status, 400, "{path} {} : {}", short(&body), short(&answer));
        assert_eq!(answer["success"], json!(false), "{}", short(&answer));
        answer["errors"][0]["message"].as_str().unwrap_or_default().to_owned()
    };

    // A branch with its contact persons, theirs, its own and its notes. Nothing names the columns of the persons : they
    // hold the key of the branch in `branch_id`, the ones of the persons the key of their person in `cp_id`. The notes
    // hold the `code` of the branch. The answer is the branch, as the table has it.
    let mumbai = save(json!({
        "name": "Mumbai", "code": "MUM",
        "cps": [{ "name": "Tinesh", "cscs": [{ "name": "Andheri" }, { "name": "Bandra" }] }, { "name": "Nimesh" }],
        "cscs": { "name": "Direct", "cp_id": null },
        "notes": [{ "content": "first" }, { "content": "second" }],
    }))
    .await;
    assert_eq!(mumbai["name"], json!("Mumbai"), "{}", said(&short(&mumbai)));
    assert!(mumbai.get("cps").is_none() && mumbai.get("notes").is_none(), "{}", said(&short(&mumbai)));
    let branch = mumbai[key].clone();
    let cps = rows("cps", json!({ "branch_id": branch })).await;
    assert_eq!(names(&cps), ["Nimesh", "Tinesh"], "{}", said("the persons of the branch"));
    let tinesh = named(&cps, "Tinesh")[key].clone();
    let of_tinesh = rows("cscs", json!({ "cp_id": tinesh })).await;
    assert_eq!(names(&of_tinesh), ["Andheri", "Bandra"], "{}", said("the persons of a person"));
    // A row further down gets the key of the branch too : its column refers to the branches.
    assert!(of_tinesh.iter().all(|csc| csc["branch_id"] == branch), "{}", said(&format!("{of_tinesh:?}")));
    let direct = rows("cscs", json!({ "name": "Direct" })).await;
    assert_eq!(direct.len(), 1, "{}", said("the person of the branch"));
    assert_eq!((direct[0]["branch_id"].clone(), direct[0]["cp_id"].clone()), (branch.clone(), Value::Null));
    let notes = rows("branch_notes", json!({ "branch_code": "MUM" })).await;
    assert_eq!(notes.len(), 2, "{}", said("the notes, by the code of the branch"));

    // `deep` reads them back by the same columns.
    let deep = json!([
        { "s_key": "cps", "isMultiple": true, "deep": [{ "s_key": "cscs", "isMultiple": true }] },
        { "s_key": "notes", "isMultiple": true },
    ]);
    let id = branch.as_str().map_or_else(|| branch.to_string(), str::to_owned);
    let read = call(
        Method::GET,
        api("branches", &format!("/get-by-id/{id}?deep={}", encoded(&deep.to_string()))),
        Value::Null,
    )
    .await;
    let read_cps = read["cps"].as_array().cloned().unwrap_or_else(|| panic!("{}", said(&short(&read))));
    assert_eq!(names(&read_cps), ["Nimesh", "Tinesh"], "{}", said("deep"));
    let read_cscs = named(&read_cps, "Tinesh")["cscs"].as_array().cloned().unwrap_or_default();
    assert_eq!(names(&read_cscs), ["Andheri", "Bandra"], "{}", said("deep below deep"));
    assert_eq!(read["notes"].as_array().map(Vec::len), Some(2), "{}", said("deep of the notes"));

    // The branch is there : it is changed, a person is changed, a person is added with a person of its own. The new
    // ones get the key of the branch : the changed branch is the row they belong to, as a new one is.
    let changed = save(json!({
        key: branch,
        "name": "Mumbai West",
        "cps": [{ key: tinesh, "name": "Tinesh 2" }, { "name": "Ravi", "cscs": [{ "name": "Dadar" }] }],
    }))
    .await;
    assert_eq!((changed[key].clone(), changed["name"].clone()), (branch.clone(), json!("Mumbai West")));
    let cps = rows("cps", json!({ "branch_id": branch })).await;
    assert_eq!(names(&cps), ["Nimesh", "Ravi", "Tinesh 2"], "{}", said("changed and added"));
    assert_eq!(named(&cps, "Tinesh 2")[key], tinesh, "{}", said("the person was changed, not added"));
    let ravi = named(&cps, "Ravi")[key].clone();
    let of_ravi = rows("cscs", json!({ "cp_id": ravi })).await;
    assert_eq!(names(&of_ravi), ["Dadar"], "{}", said("the person of the new person"));
    assert_eq!(of_ravi[0]["branch_id"], branch, "{}", said("the branch which was changed, further down"));

    // Nothing of the branch to change : only its key, and a new person. The branch is not written, the person is
    // linked to it.
    let unchanged = save(json!({ key: branch, "cps": [{ "name": "Kiran" }] })).await;
    assert_eq!(unchanged["name"], json!("Mumbai West"), "{}", said(&short(&unchanged)));
    let cps = rows("cps", json!({ "branch_id": branch })).await;
    assert_eq!(names(&cps), ["Kiran", "Nimesh", "Ravi", "Tinesh 2"], "{}", said("a person added to the branch"));

    // A field before a column which refers to another table : the manager is saved first, then the branch, then the
    // persons, linked to the branch.
    let surat = save(json!({ "cps": [{ "name": "Early" }], "name": "Surat", "manager_id": { "name": "Meera" } })).await;
    let managers = rows("managers", json!({ "name": "Meera" })).await;
    assert_eq!(managers.len(), 1, "{}", said("the manager"));
    assert_eq!(surat["manager_id"], managers[0][key], "{}", said("the branch refers to its manager"));
    let early = rows("cps", json!({ "name": "Early" })).await;
    assert_eq!(early.len(), 1, "{}", said("the person"));
    assert_eq!(early[0]["branch_id"], surat[key], "{}", said("the person of a branch saved after another row"));

    // The answer of a master save with `deep` : the rows of the field, read back as they were linked.
    let deep = encoded(&json!([{ "s_key": "cps", "isMultiple": true }]).to_string());
    let answered = call(
        Method::POST,
        api("branches", &format!("/master-save?deep={deep}")),
        json!({ "name": "Deep", "cps": [{ "name": "d1" }, { "name": "d2" }] }),
    )
    .await;
    let read_cps = answered["cps"].as_array().cloned().unwrap_or_else(|| panic!("{}", said(&short(&answered))));
    assert_eq!(names(&read_cps), ["d1", "d2"], "{}", said("the answer with deep"));
    assert!(read_cps.iter().all(|cp| cp["branch_id"] == answered[key]), "{}", said(&short(&answered)));

    // Several branches, told to answer how many.
    let counted = call(
        Method::POST,
        api("branches", "/master-save?returnData=false"),
        json!([
            { "name": "Ahmedabad", "cps": [{ "name": "a1" }] },
            { "name": "Baroda", "cps": [{ "name": "b1" }, { "name": "b2" }] },
        ]),
    )
    .await;
    assert_eq!(counted, json!({ "savedRowsCount": 2 }), "{}", said("several branches"));
    for (name, persons) in [("Ahmedabad", vec!["a1"]), ("Baroda", vec!["b1", "b2"])] {
        let found = rows("branches", json!({ "name": name })).await;
        assert_eq!(found.len(), 1, "{}", said(name));
        let cps = rows("cps", json!({ "branch_id": found[0][key] })).await;
        assert_eq!(names(&cps), persons, "{}", said(name));
    }

    // Categories under categories : each one is linked to the one it came with, not to the one saved last.
    let root = call(
        Method::POST,
        api("categories", "/master-save"),
        json!({ "name": "Root", "children": [{ "name": "C1", "children": [{ "name": "G1" }] }, { "name": "C2" }] }),
    )
    .await;
    let children = rows("categories", json!({ "parent_id": root[key] })).await;
    assert_eq!(names(&children), ["C1", "C2"], "{}", said("the categories under the root"));
    let below = rows("categories", json!({ "parent_id": named(&children, "C1")[key] })).await;
    assert_eq!(names(&below), ["G1"], "{}", said("the category under C1"));

    // The rows of a field which no column of its table links : refused, and the branch is taken back.
    let message =
        refused(api("branches", "/master-save"), json!({ "name": "Nowhere", "strays": [{ "name": "s1" }] })).await;
    let table = kind.table("strays");
    let expected = format!(
        "The rows of the virtual field 'strays' can not be linked to their row of '{}' : it is not known which column of '{table}' holds the '{key}' of '{}'. Name it with 't_columnVirtualLinker'.",
        kind.table("branches"),
        kind.table("branches")
    );
    assert_eq!(message, expected, "{}", said("a field without a column which refers back"));
    assert!(rows("branches", json!({ "name": "Nowhere" })).await.is_empty(), "{}", said("the branch was taken back"));
    assert!(rows("strays", json!({})).await.is_empty(), "{}", said("nothing of the field"));

    // A master save which selects what it answers : the key of the branch comes with every selection, and the code its
    // notes are linked by is read all the same, and left out of the answer.
    let path = api("branches", "/master-save?select=name");
    let columns_of = |row: &Value| {
        let mut columns: Vec<String> = row.as_object().map(|row| row.keys().cloned().collect()).unwrap_or_default();
        columns.sort();
        columns
    };
    let mut answered = vec![key.to_owned(), "name".to_owned()];
    answered.sort();
    let saved = call(Method::POST, path.clone(), json!({ "name": "Selected", "cps": [{ "name": "sel" }] })).await;
    assert_eq!(columns_of(&saved), answered, "{}", said(&short(&saved)));
    let cps = rows("cps", json!({ "name": "sel" })).await;
    assert_eq!(cps[0]["branch_id"], saved[key], "{}", said("the person of a branch saved with a selection"));
    let saved = call(
        Method::POST,
        path.clone(),
        json!({ "name": "Coded", "code": "COD", "notes": [{ "content": "c1" }, { "content": "c2" }] }),
    )
    .await;
    assert_eq!(columns_of(&saved), answered, "{}", said(&short(&saved)));
    let notes = rows("branch_notes", json!({ "branch_code": "COD" })).await;
    assert_eq!(notes.len(), 2, "{}", said("the notes of a branch saved with a selection without its code"));
    // ... and a branch saved with a selection is taken back when a row of its fields fails.
    let message = refused(path, json!({ "name": "Hidden", "strays": [{ "name": "s2" }] })).await;
    assert!(message.contains("virtual field 'strays'"), "{}", said(&message));
    assert!(rows("branches", json!({ "name": "Hidden" })).await.is_empty(), "{}", said("taken back, selected"));

    // A branch without the code its notes are linked by : nothing would find them.
    let message =
        refused(api("branches", "/master-save"), json!({ "name": "No code", "notes": [{ "content": "x" }] })).await;
    assert_eq!(
        message,
        format!(
            "The rows of the virtual field 'notes' can not be linked to their row of '{}' : the row has no value in 'code'.",
            kind.table("branches")
        ),
        "{}",
        said("no code")
    );
    assert!(rows("branches", json!({ "name": "No code" })).await.is_empty(), "{}", said("taken back, no code"));
    assert!(rows("branch_notes", json!({ "content": "x" })).await.is_empty(), "{}", said("no note"));

    // A person which is wrong : the branch and the persons saved before it are taken back.
    let message = refused(
        api("branches", "/master-save"),
        json!({ "name": "Broken", "cps": [{ "name": "fine" }, { "name": "bad", "unknown_column": 1 }] }),
    )
    .await;
    assert!(message.contains("unknown_column"), "{}", said(&message));
    assert!(rows("branches", json!({ "name": "Broken" })).await.is_empty(), "{}", said("the branch was taken back"));
    assert!(rows("cps", json!({ "name": "fine" })).await.is_empty(), "{}", said("the person was taken back"));

    // The code of a custom API : `g.sys.db.masterSave` links the same way.
    if node {
        let table =
            json!({ "instance": kind.instance, "database": kind.database, "collection": kind.table("branches") });
        let body = json!({ "table": table, "row": { "name": "Code", "cps": [{ "name": "c1" }, { "name": "c2" }] } });
        let saved = call(Method::POST, format!("/api/custom-api/{api_path}/master_virtual"), body).await;
        let cps = rows("cps", json!({ "branch_id": saved[key] })).await;
        assert_eq!(names(&cps), ["c1", "c2"], "{} {}", said("code"), short(&saved));
    }

    // ---- The other writes which take rows : they link the rows of virtual fields the same way.
    let insert =
        |body: Value, rest: &str| call(Method::POST, api("branches", &format!("/save-single-or-multiple{rest}")), body);
    // One row is answered as one, or as a list of one.
    let one = |answer: Value| answer.as_array().and_then(|rows| rows.first()).cloned().unwrap_or(answer);
    let id_text = |key: &Value| key.as_str().map_or_else(|| key.to_string(), str::to_owned);

    // One row : its persons are linked to it, its note by its code.
    let pune = one(insert(
        json!({ "name": "Pune", "code": "PUN", "cps": [{ "name": "p1" }, { "name": "p2" }], "notes": { "content": "pn" } }),
        "",
    )
    .await);
    assert!(pune.get("cps").is_none(), "{}", said(&short(&pune)));
    let pune_key = pune[key].clone();
    let cps = rows("cps", json!({ "branch_id": pune_key })).await;
    assert_eq!(names(&cps), ["p1", "p2"], "{}", said("the persons of a saved branch"));
    assert_eq!(rows("branch_notes", json!({ "branch_code": "PUN" })).await.len(), 1, "{}", said("its note"));

    // Several rows at once : the persons of each row go with that row.
    let saved = insert(
        json!([
            { "name": "Nagpur", "cps": [{ "name": "n1" }] },
            { "name": "Nashik", "cps": [{ "name": "s1" }, { "name": "s2" }] },
            { "name": "Noida" },
            { "name": "Nellore", "cps": [{ "name": "e1" }] },
        ]),
        "",
    )
    .await;
    let saved = saved.as_array().cloned().unwrap_or_else(|| panic!("{}", said(&short(&saved))));
    assert_eq!(saved.len(), 4, "{}", said("several branches saved"));
    for (name, persons) in
        [("Nagpur", vec!["n1"]), ("Nashik", vec!["s1", "s2"]), ("Noida", vec![]), ("Nellore", vec!["e1"])]
    {
        let cps = rows("cps", json!({ "branch_id": named(&saved, name)[key] })).await;
        assert_eq!(names(&cps), persons, "{}", said(name));
    }

    // Told to answer how many : linked all the same.
    let counted = insert(
        json!([{ "name": "Rajkot", "cps": [{ "name": "r1" }] }, { "name": "Ranchi", "cps": [{ "name": "r2" }] }]),
        "?returnData=false",
    )
    .await;
    assert_eq!(counted, json!({ "savedRowsCount": 2 }), "{}", said("saved, told to answer how many"));
    for (name, person) in [("Rajkot", "r1"), ("Ranchi", "r2")] {
        let branch = rows("branches", json!({ "name": name })).await;
        let cps = rows("cps", json!({ "branch_id": branch[0][key] })).await;
        assert_eq!(names(&cps), [person], "{}", said(name));
    }

    // The answer of a save with `deep` : the persons it saved.
    let deep = encoded(&json!([{ "s_key": "cps", "isMultiple": true }]).to_string());
    let udaipur = one(insert(json!({ "name": "Udaipur", "cps": [{ "name": "u1" }] }), &format!("?deep={deep}")).await);
    let read_cps = udaipur["cps"].as_array().cloned().unwrap_or_else(|| panic!("{}", said(&short(&udaipur))));
    assert_eq!(names(&read_cps), ["u1"], "{}", said("the answer of a save with deep"));

    // An update by id : the branch and a person changed, a person added.
    let p1 = named(&cps_of(&rows, &pune_key).await, "p1")[key].clone();
    let update = |id: &str, body: Value| call(Method::PUT, api("branches", &format!("/update-by-id/{id}")), body);
    let pune_id = id_text(&pune_key);
    let updated =
        update(&pune_id, json!({ "name": "Pune West", "cps": [{ key: p1, "name": "p1x" }, { "name": "p3" }] })).await;
    assert_eq!(updated["name"], json!("Pune West"), "{}", said(&short(&updated)));
    assert_eq!(names(&cps_of(&rows, &pune_key).await), ["p1x", "p2", "p3"], "{}", said("updated and added"));
    // Only a person : the branch is read, not written.
    let unchanged = update(&pune_id, json!({ "cps": [{ "name": "p4" }] })).await;
    assert_eq!(unchanged["name"], json!("Pune West"), "{}", said(&short(&unchanged)));
    assert_eq!(names(&cps_of(&rows, &pune_key).await), ["p1x", "p2", "p3", "p4"], "{}", said("only added"));
    // A branch which is not there : nothing changed, and its persons belong to nothing : not saved.
    let missing = if kind.is_mongo() { "6b0000000000000000000000" } else { "987654" };
    let nothing = update(missing, json!({ "name": "Nowhere", "cps": [{ "name": "orphan" }] })).await;
    assert!(nothing.is_null(), "{}", said(&short(&nothing)));
    assert!(rows("cps", json!({ "name": "orphan" })).await.is_empty(), "{}", said("no person of no branch"));
    // A replace by id (MongoDB only) : the row given, its persons linked to it.
    if kind.is_mongo() {
        let replaced = call(
            Method::PUT,
            api("branches", &format!("/replace-by-id/{pune_id}")),
            json!({ "name": "Pune East", "code": "PUN", "cps": [{ "name": "p5" }] }),
        )
        .await;
        assert_eq!(replaced["name"], json!("Pune East"), "{}", said(&short(&replaced)));
        let p5 = rows("cps", json!({ "name": "p5" })).await;
        assert_eq!(p5[0]["branch_id"], pune_key, "{}", said("the person of a replaced branch"));
    }

    // A field whose rows can not be linked refuses the save before anything is written.
    let message =
        refused(api("branches", "/save-single-or-multiple"), json!({ "name": "Ghost", "strays": [{ "name": "g1" }] }))
            .await;
    assert!(message.contains("virtual field 'strays'"), "{}", said(&message));
    assert!(rows("branches", json!({ "name": "Ghost" })).await.is_empty(), "{}", said("nothing written"));
    assert!(rows("strays", json!({})).await.is_empty(), "{}", said("nothing of the field"));

    // The code of a custom API : a save and an update by id through `g.sys.db`.
    if node {
        let table =
            json!({ "instance": kind.instance, "database": kind.database, "collection": kind.table("branches") });
        let path = format!("/api/custom-api/{api_path}/master_virtual");
        let body = json!({ "mode": "save", "table": table, "row": { "name": "Coded", "cps": [{ "name": "k1" }] } });
        let saved = one(call(Method::POST, path.clone(), body).await);
        let branch = saved[key].clone();
        assert_eq!(names(&cps_of(&rows, &branch).await), ["k1"], "{} {}", said("code : a save"), short(&saved));
        let body = json!({ "mode": "update", "table": table, "id": branch, "row": { "cps": [{ "name": "k2" }] } });
        call(Method::POST, path, body).await;
        assert_eq!(names(&cps_of(&rows, &branch).await), ["k1", "k2"], "{}", said("code : an update by id"));
    }
}

/// The contact persons of a branch.
async fn cps_of<F, R>(rows: &F, branch: &Value) -> Vec<Value>
where
    F: Fn(&str, Value) -> R,
    R: Future<Output = Vec<Value>>,
{
    rows("cps", json!({ "branch_id": branch })).await
}
