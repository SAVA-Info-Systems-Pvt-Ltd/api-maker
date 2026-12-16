//! The designer of tables of the admin panel, as the panel asks it, on the sample instance of MongoDB a new account
//! gets : what the kind offers, the script of a design, a script split and run, a database made with its first
//! collection, and the pages of another account refused.
//!
//! The test needs what a server needs (`tests/common`) : it does nothing without it.

use http::Method;
use serde_json::{Value, json};

mod common;

use common::{COMMUNICATION, Installation, for_the_way, short};

/// The images of the sandboxes of this server have a name of their own : a server removes the old images of its name,
/// never the ones of the other servers of the machine.
const IMAGES: [(&str, &str); 1] = [("am__sandbox__imageName__sandboxNode", "am/sandbox-designer-test-node")];

/// A text the panel was sent encrypted for the way (`passCommunication`), as it is.
fn from_the_way(sent: &str) -> String {
    am_crypto::passphrase::decrypt(am_crypto::passphrase::Cipher::Aes, sent, COMMUNICATION)
        .unwrap_or_else(|_| sent.to_owned())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_collection_is_designed_made_and_scripted_through_the_pages_of_the_designer() {
    let Some(mut installation) = Installation::start("table_designer", &IMAGES).await else { return };
    let admin = installation.first_admin().await;
    let panel = &installation.panel;
    let user = admin["_id"].as_str().expect("an id").to_owned();
    let api_path = admin["apiPath"].as_str().expect("a path").to_owned();
    panel.mongodb_instance(&user).await;
    let instance =
        panel.rows("instances", &user).await.into_iter().find(|instance| instance["type"] == json!("MONGO_DB"));
    let instance =
        instance.and_then(|instance| instance["name"].as_str().map(str::to_owned)).expect("the sample instance");
    let page = |name: &str| format!("/api/sites/instances/{api_path}/table-designer/{instance}/{name}");

    // The secret of the account names the scratch server instead of the sample one.
    let server = std::env::var("AM_TEST_MONGODB").expect("a MongoDB");
    let sample = "mongodb://your_username:your_password@server_ip:server_port(27017)/?authSource=admin&replicaSet=rs0&directConnection=true";
    let secret = panel
        .rows("secrets", &user)
        .await
        .into_iter()
        .find(|secret| secret["keysCode"].as_str().is_some_and(|code| from_the_way(code).contains(sample)));
    let secret = secret.expect("the sample secret");
    let code = from_the_way(secret["keysCode"].as_str().expect("its code")).replace(sample, &server);
    let id = secret["_id"].as_str().expect("an id").to_owned();
    panel
        .data(Method::PUT, &format!("/api/sites/secrets/{id}"), Some(&json!({ "keysCode": for_the_way(&code) })))
        .await;

    // What MongoDB offers.
    let meta = panel.data(Method::GET, &page("meta"), None).await;
    assert_eq!(meta["kind"], json!("MONGO_DB"));
    assert_eq!(meta["instanceName"], json!(instance));
    assert!(meta["types"].as_array().is_some_and(|types| types.iter().any(|kind| kind["name"] == json!("objectId"))));
    assert!(meta["firstCollection"].is_string());

    // The script of a design, and what is wrong with one.
    let design = json!({ "name": "people", "columns": [
        { "name": "email", "type": "string", "nullable": false, "unique": true },
        { "name": "age", "type": "int", "minimum": 0 },
    ] });
    let made = panel.data(Method::POST, &page("generate"), Some(&json!({ "design": design }))).await;
    assert_eq!(made["valid"], json!(true), "{}", short(&made));
    let script = made["script"].as_str().expect("a script").to_owned();
    assert!(script.starts_with("db.createCollection(\"people\""), "{script}");
    let wrong = panel.data(Method::POST, &page("generate"), Some(&json!({ "design": { "name": "a$b" } }))).await;
    assert_eq!(wrong["valid"], json!(false));
    assert_eq!(wrong["issues"][0]["path"], json!("name"));

    // A script is split without running it; one which can not be read says its line.
    let split = panel.data(Method::POST, &page("split"), Some(&json!({ "script": script }))).await;
    assert_eq!(split["statements"].as_array().map(Vec::len), Some(2), "{}", short(&split));
    let unread = panel.data(Method::POST, &page("split"), Some(&json!({ "script": "\ndb.people.find()" }))).await;
    assert_eq!(unread["problem"]["line"], json!(2), "{}", short(&unread));

    // The script runs in a database of the server : each statement says what became of it.
    let database = format!("am_designer_{}", std::process::id());
    let run = |script: String, more: Value| {
        let mut body = json!({ "database": database, "script": script, "stopOnError": false });
        body.as_object_mut().expect("an object").extend(more.as_object().cloned().unwrap_or_default());
        async move { panel.ask(Method::POST, &page("run-script"), Some(&body)).await }
    };
    let script = format!(
        "{script}\ndb.people.insertOne({{ email: 'ann@shop.test', age: 3 }});\ndb.people.insertOne({{ email: 'ann@shop.test' }});"
    );
    let last_line = script.lines().count();
    let (status, answer) = run(script, json!({})).await;
    assert_eq!(status, 200, "{}", short(&answer));
    let report = &answer["data"];
    let statuses: Vec<&str> = report["statements"]
        .as_array()
        .expect("statements")
        .iter()
        .map(|each| each["status"].as_str().unwrap_or_default())
        .collect();
    assert_eq!(statuses, ["done", "done", "done", "failed"], "{}", short(report));
    assert_eq!((report["done"].clone(), report["failed"].clone()), (json!(3), json!(1)));
    assert_eq!(report["statements"][3]["line"], json!(last_line), "the line the failed statement starts on");
    assert_eq!(report["statements"][3]["error"]["code"], json!(11000));

    // The collection is one of the database now.
    let databases = json!([{ "instanceName": instance, "database": database }]);
    let listed =
        panel.data(Method::POST, &format!("/api/sites/instances/{api_path}/get-collections"), Some(&databases)).await;
    let names: Vec<String> = listed
        .as_array()
        .expect("lists")
        .iter()
        .flat_map(|list| list.as_array().cloned().unwrap_or_default())
        .filter_map(|each| each["name"].as_str().map(str::to_owned))
        .collect();
    assert!(names.contains(&"people".to_owned()), "{names:?}");

    // MongoDB holds no transactions of DDL; a script which can not be read runs nothing.
    let (status, answer) = run("db.createCollection('x')".to_owned(), json!({ "atomic": true })).await;
    assert_eq!(status, 400, "{}", short(&answer));
    let (status, answer) = run("db.createCollection('never')\ndb.never.find()".to_owned(), json!({})).await;
    assert_ne!(status, 200, "{}", short(&answer));
    let (_, answer) = run("db.runCommand({ listCollections: 1, nameOnly: true })".to_owned(), json!({})).await;
    let listed = answer["data"]["statements"][0]["rows"][0]["cursor"]["firstBatch"].to_string();
    assert!(!listed.contains("never"), "nothing of a script which can not be read ran : {listed}");

    // The collection is read back as the designer edits it, changed, and its schema follows it.
    let describe = |table: &str| {
        let body = json!({ "database": database, "table": table });
        async move { panel.data(Method::POST, &page("describe"), Some(&body)).await }
    };
    let described = describe("people").await;
    let old = described["design"].clone();
    let fields: Vec<&str> =
        old["columns"].as_array().expect("fields").iter().filter_map(|field| field["name"].as_str()).collect();
    assert_eq!(fields, ["email", "age"], "{}", short(&described));
    let unchanged = panel
        .data(Method::POST, &page("alter"), Some(&json!({ "database": database, "original": old, "design": old })))
        .await;
    assert_eq!(unchanged["statements"], json!([]), "{}", short(&unchanged));

    // A schema of API Maker for the collection : the code the designer offers, saved as a person saves one.
    let status = |tables: Value| {
        let body = json!({ "database": database, "tables": tables });
        async move { panel.data(Method::POST, &page("sync-status"), Some(&body)).await }
    };
    assert_eq!(status(json!(["people"])).await, json!([]), "no schema yet");
    let fresh =
        panel.data(Method::POST, &page("sync-schema"), Some(&json!({ "database": database, "table": "people" }))).await;
    assert_eq!(fresh["schemaId"], json!(null));
    let code = fresh["after"].as_str().expect("the code of a new schema").to_owned();
    assert!(code.contains("email: <ISchemaProperty>{"), "{code}");
    let saved = panel
        .data(
            Method::POST,
            "/api/sites/schemas",
            Some(&json!({ "instanceName": instance, "databaseName": database, "collectionName": "people", "propertiesCode": code, "user": user })),
        )
        .await;
    let schema_id = saved["_id"].as_str().map(str::to_owned).expect("the schema");
    let said = status(json!(["people"])).await;
    assert_eq!(said[0]["state"], json!("inSync"), "{}", short(&said));

    // A field renamed, one added : the statements run, the schema differs, and its code follows, its property
    // renamed with what it said.
    let mut new = old.clone();
    new["columns"][1]["name"] = json!("years");
    new["columns"].as_array_mut().expect("fields").push(json!({ "name": "city", "type": "string", "length": 40 }));
    let altered = panel
        .data(Method::POST, &page("alter"), Some(&json!({ "database": database, "original": old, "design": new })))
        .await;
    assert_eq!(altered["valid"], json!(true), "{}", short(&altered));
    let changes: Vec<&str> =
        altered["changes"].as_array().expect("changes").iter().filter_map(|change| change["action"].as_str()).collect();
    assert_eq!(changes, ["add", "rename"], "{}", short(&altered));
    let (status_code, ran) =
        run(altered["script"].as_str().expect("a script").to_owned(), json!({ "stopOnError": true })).await;
    assert_eq!((status_code, ran["data"]["failed"].clone()), (200, json!(0)), "{}", short(&ran));
    let said = status(json!(["people"])).await;
    assert_eq!(said[0]["state"], json!("differs"), "{}", short(&said));
    let whats: Vec<&str> = said[0]["differences"]
        .as_array()
        .expect("differences")
        .iter()
        .filter_map(|difference| difference["what"].as_str())
        .collect();
    assert!(whats.contains(&"missingInSchema") && whats.contains(&"missingInTable"), "{whats:?}");
    let followed = panel
        .data(
            Method::POST,
            &page("sync-schema"),
            Some(&json!({ "database": database, "table": "people", "renames": [{ "from": "age", "to": "years" }] })),
        )
        .await;
    assert_eq!(followed["schemaId"], json!(schema_id));
    assert_eq!(followed["renamedFrom"], json!(null), "found by its own name");
    let after = followed["after"].as_str().expect("the code").to_owned();
    assert!(after.contains("years:") && after.contains("city:") && !after.contains("age:"), "{after}");
    panel
        .data(
            Method::PUT,
            &format!("/api/sites/schemas/{schema_id}"),
            Some(&json!({ "instanceName": instance, "databaseName": database, "collectionName": "people", "propertiesCode": after, "user": user })),
        )
        .await;
    let said = status(json!(["people"])).await;
    assert_eq!(said[0]["state"], json!("inSync"), "{}", short(&said));

    // The collection renamed by the designer, and back : its schema is found by the old name, the answer says so,
    // and it moves to the new name with the same code.
    for (from, to) in [("people", "folks"), ("folks", "people")] {
        let current = describe(from).await["design"].clone();
        let mut renamed = current.clone();
        renamed["name"] = json!(to);
        let altered = panel
            .data(
                Method::POST,
                &page("alter"),
                Some(&json!({ "database": database, "original": current, "design": renamed })),
            )
            .await;
        assert_eq!(altered["valid"], json!(true), "{}", short(&altered));
        let (status_code, ran) =
            run(altered["script"].as_str().expect("a script").to_owned(), json!({ "stopOnError": true })).await;
        assert_eq!((status_code, ran["data"]["failed"].clone()), (200, json!(0)), "{}", short(&ran));
        let moved = panel
            .data(
                Method::POST,
                &page("sync-schema"),
                Some(&json!({ "database": database, "table": to, "renamedFrom": from })),
            )
            .await;
        assert_eq!(moved["schemaId"], json!(schema_id), "{}", short(&moved));
        assert_eq!(moved["renamedFrom"], json!(from), "{}", short(&moved));
        assert_eq!(moved["collectionName"], json!(to));
        assert_eq!(moved["after"], moved["before"], "a rename alone changes no code");
        let code = moved["before"].as_str().expect("the code").to_owned();
        panel
            .data(
                Method::PUT,
                &format!("/api/sites/schemas/{schema_id}"),
                Some(&json!({ "instanceName": instance, "databaseName": database, "collectionName": to, "propertiesCode": code, "user": user })),
            )
            .await;
        let said = status(json!([to])).await;
        assert_eq!(said[0]["state"], json!("inSync"), "{}", short(&said));
    }

    // The collection removed by the designer : the statement is shown first, then run.
    let shown =
        panel.data(Method::POST, &page("drop-table"), Some(&json!({ "database": database, "table": "people" }))).await;
    assert_eq!(shown["statements"], json!(["db.getCollection(\"people\").drop();"]), "{}", short(&shown));
    let dropped = panel
        .data(Method::POST, &page("drop-table"), Some(&json!({ "database": database, "table": "people", "run": true })))
        .await;
    assert_eq!(dropped["report"]["failed"], json!(0), "{}", short(&dropped));
    let (status_code, _) =
        panel.ask(Method::POST, &page("describe"), Some(&json!({ "database": database, "table": "people" }))).await;
    assert_ne!(status_code, 200, "the collection is gone");
    let said = status(json!(["people"])).await;
    assert_eq!(said[0]["state"], json!("tableMissing"), "{}", short(&said));
    panel.data(Method::DELETE, &format!("/api/sites/schemas/{schema_id}"), None).await;

    // A database made by the page of the databases, with its first collection; then removed.
    let other = format!("am_designer_db_{}", std::process::id());
    let preview = panel
        .data(
            Method::POST,
            &page("database-script"),
            Some(&json!({ "design": { "name": other, "firstCollection": "start" } })),
        )
        .await;
    assert_eq!(preview["valid"], json!(true));
    let made = panel
        .data(
            Method::POST,
            &format!("/api/sites/instances/{api_path}/{instance}/databases"),
            Some(&json!({ "name": other, "firstCollection": "start" })),
        )
        .await;
    assert_eq!(made, json!(true));
    let (status, answer) = panel
        .ask(
            Method::POST,
            &format!("/api/sites/instances/{api_path}/{instance}/databases"),
            Some(&json!({ "name": "a.b" })),
        )
        .await;
    assert_ne!(status, 200, "a name MongoDB refuses : {}", short(&answer));

    // Permanently Delete of the page of databases : the script says `use` of the database first, nothing runs until
    // the person says so, then the statement runs there and the database is gone.
    let collections_of = |name: String| {
        let databases = json!([{ "instanceName": instance, "database": name }]);
        let path = format!("/api/sites/instances/{api_path}/get-collections");
        async move {
            let listed = panel.data(Method::POST, &path, Some(&databases)).await;
            listed
                .as_array()
                .cloned()
                .unwrap_or_default()
                .iter()
                .flat_map(|list| list.as_array().cloned().unwrap_or_default())
                .filter_map(|each| each["name"].as_str().map(str::to_owned))
                .collect::<Vec<String>>()
        }
    };
    let shown = panel.data(Method::POST, &page("drop-database"), Some(&json!({ "database": other }))).await;
    assert_eq!(
        shown["script"],
        json!(format!("use {other}\ndb.runCommand({{ \"dropDatabase\": 1 }});\n")),
        "{}",
        short(&shown)
    );
    assert_eq!(shown["statements"], json!(["db.runCommand({ \"dropDatabase\": 1 });"]), "{}", short(&shown));
    assert!(shown["report"].is_null(), "nothing ran : {}", short(&shown));
    assert_eq!(collections_of(other.clone()).await, ["start"], "shown only");
    let (status, dropped) =
        panel.ask(Method::POST, &page("drop-database"), Some(&json!({ "database": other, "run": true }))).await;
    assert_eq!(status, 200, "{}", short(&dropped));
    let report = &dropped["data"]["report"];
    assert_eq!((report["done"].clone(), report["failed"].clone()), (json!(1), json!(0)), "{}", short(&dropped));
    assert_eq!(report["statements"][0]["line"], json!(2), "the statement after `use`");
    assert!(collections_of(other.clone()).await.is_empty(), "the database is gone");
    panel
        .data(
            Method::POST,
            &format!("/api/sites/instances/{api_path}/remove-database"),
            Some(&json!({ "instanceName": instance, "databaseName": database })),
        )
        .await;

    // An instance which is not the account's is no instance.
    let (status, answer) = panel
        .ask(Method::GET, &format!("/api/sites/instances/{api_path}/table-designer/nothing_here/meta"), None)
        .await;
    assert_ne!(status, 200, "{}", short(&answer));
}
