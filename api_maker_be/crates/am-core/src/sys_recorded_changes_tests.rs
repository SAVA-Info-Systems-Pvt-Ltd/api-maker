//! `g.sys.system.applyRecordedChanges` from the code of every category ([`super::Sys::recorded_changes`]) : a
//! database migration script as a deploy runs it, the same script sent from the page of API testing (the panel runs
//! it as a custom API : `CUSTOM_APIS`), a custom API, a scheduler, an event, a hook, a test case, the code of an SSR
//! website… Each makes the changes the panel recorded, as it calls the other system APIs. Only a call made as the
//! visitor of an SSR website is refused : a visitor calls what a browser could call, and no request of a browser
//! reaches the recorded changes.
//!
//! The first tests need nothing : what the call is given is read before anything is reached, so a list of changes
//! which can not run is refused in the words of the recorder, never in words about the category of the code. The
//! last one makes changes on a MongoDB, through the code of each category in turn : it needs `AM_TEST_MONGODB` (a
//! replica set), and does nothing without it.
//!
//! ```sh
//! AM_TEST_MONGODB='mongodb://127.0.0.1:27117/am_core_test?replicaSet=rs0' \
//! cargo test -p am-core --lib sys::recorded_changes_tests
//! ```

use std::sync::Arc;

use am_sandbox::{Called, Calls as _, There, Wrong};
use bson::oid::ObjectId;
use bson::{Bson, Document, bson, doc};
use futures_util::future::BoxFuture;

use super::{RECORDED_CHANGES, Sys};
use crate::app::collection;

/// The runner of the code : these calls ask it nothing.
#[derive(Debug)]
struct Runner;

impl There for Runner {
    fn runtime(&self) -> &str {
        "node"
    }

    fn ask<'a>(&'a self, what: &'a str, _of: Bson) -> BoxFuture<'a, Result<Bson, Wrong>> {
        Box::pin(async move { Err(Wrong::said(&format!("the runner of the test does not do '{what}'"))) })
    }
}

/// The categories of the code `g.sys` serves, as the runs of code name them ([`crate::code::run`]). `CUSTOM_APIS` is
/// also what a migration script sent from the page of API testing runs as.
const CATEGORIES: [&str; 12] = [
    "MIGRATION_SCRIPT",
    "CUSTOM_APIS",
    "SCHEDULERS",
    "EVENTS",
    "PROCESS_INITIALIZER",
    "AM_TEST_CASE",
    "INSTANCES",
    "SYSTEM_APIS",
    "WEB_SOCKET_EVENT",
    "WEB_SOCKET_EVENT_CAN_USER_CONNECT_CODE",
    "CUSTOM_TOKEN_VALIDATOR_FUN",
    "SSR",
];

/// The words the call was refused with before, to the code of every category but the migration scripts.
const REFUSED_BEFORE: &str = "runs in a database migration script only";

/// What the visitor of a website is told.
const NOT_AS_A_VISITOR: &str = "g.sys.system.applyRecordedChanges can not be called as the visitor of a website.";

/// The request the code runs on : `g.req` when it started.
fn request(path: &str) -> Document {
    doc! { "params": { "apiPath": path }, "headers": {}, "requestId": "a-request" }
}

/// `g.sys.system.applyRecordedChanges(asked)`, or `(asked, true)` for the whole answer.
async fn applied(sys: &Sys, asked: &Bson, full: bool) -> Called {
    let mut args = vec![asked.clone()];
    if full {
        args.push(Bson::Boolean(true));
    }
    sys.call(RECORDED_CHANGES, args, Arc::new(Runner)).await
}

/// The messages of the errors of a call which failed.
fn messages(category: &str, called: &Called) -> Vec<String> {
    match &called.outcome {
        Ok(given) => panic!("{category} : the call should fail, it gave {given}"),
        Err(errors) => errors
            .iter()
            .map(|error| {
                error.as_document().and_then(|error| error.get_str("message").ok()).unwrap_or_default().to_owned()
            })
            .collect(),
    }
}

/// The names of the collections of a database of the MongoDB of the test.
async fn collections_of(client: &mongodb::Client, database: &str) -> Vec<String> {
    client.database(database).list_collection_names().await.expect("the collections")
}

/// The statuses of the results of a call, in their order.
fn statuses(results: &Bson) -> Vec<String> {
    let Bson::Array(results) = results else { panic!("a list of results, not {results}") };
    results
        .iter()
        .map(|result| result.as_document().and_then(|result| result.get_str("status").ok()).unwrap_or_default())
        .map(str::to_owned)
        .collect()
}

/// A list of changes which can not run, sent by the code of each category : the recorder reads it and says why
/// nothing ran. The call reached it, whatever the category : no category is turned away. The whole answer says the
/// same, and throws nothing.
#[tokio::test]
async fn the_code_of_every_category_reaches_the_recorded_changes() {
    let (app, _root) = crate::testing::app().await;
    let asked = bson!({ "changes": [{ "id": "c-1", "operation": "NOT_AN_OPERATION", "instance": "db" }] });
    for category in CATEGORIES {
        let sys = Sys::new(Arc::clone(&app), category, "shop", &request("shop"));
        let said = messages(category, &applied(&sys, &asked, false).await);
        assert_eq!(said.len(), 1, "{category} : {said:?}");
        assert!(
            said[0].starts_with(
                "Nothing ran, some recorded changes can not run : change 1 : \"operation\" must be one of"
            ),
            "{category} : {said:?}"
        );
        assert!(said[0].contains("not \"NOT_AN_OPERATION\""), "{category} : {said:?}");
        assert!(!said[0].contains(REFUSED_BEFORE), "{category} : {said:?}");

        let whole = match applied(&sys, &asked, true).await.outcome {
            Ok(Bson::Document(whole)) => whole,
            other => panic!("{category} : the whole answer is given, not thrown : {other:?}"),
        };
        assert_eq!(
            (whole.get("success"), whole.get("statusCode"), whole.get("data")),
            (Some(&Bson::Boolean(false)), Some(&Bson::Int32(400)), Some(&Bson::Null)),
            "{category} : {whole}"
        );
        let errors = whole.get_array("errors").unwrap_or_else(|_| panic!("{category} : errors in {whole}"));
        let message = errors.first().and_then(Bson::as_document).and_then(|error| error.get_str("message").ok());
        assert_eq!(message, Some(said[0].as_str()), "{category}");
    }
}

/// A call which gives no list of changes is told what the call takes, by the code of any category.
#[tokio::test]
async fn a_call_without_its_list_of_changes_is_told_what_it_takes() {
    let (app, _root) = crate::testing::app().await;
    for category in ["CUSTOM_APIS", "SCHEDULERS", "MIGRATION_SCRIPT"] {
        let sys = Sys::new(Arc::clone(&app), category, "shop", &request("shop"));
        for asked in [Bson::Undefined, bson!({ "dryRun": true }), bson!("CHANGES")] {
            let said = messages(category, &applied(&sys, &asked, false).await);
            assert_eq!(
                said,
                ["applyRecordedChanges takes { changes : [...] } : the list of the recorded changes."],
                "{category} : {asked}"
            );
        }
    }
}

/// The visitor of an SSR website calls what its browser could call : the recorded changes are refused to it, before
/// what it gave is read, and the whole answer says so. The code of the website itself, which calls as the website,
/// reaches them.
#[tokio::test]
async fn a_visitor_of_a_website_can_not_make_the_recorded_changes() {
    let (app, _root) = crate::testing::app().await;
    let asked = bson!({ "changes": [{ "id": "c-1", "operation": "NOT_AN_OPERATION", "instance": "db" }] });
    let visitor = Sys::new(Arc::clone(&app), "SSR", "shop", &request("shop")).for_visitor();
    let refused = applied(&visitor, &asked, false).await;
    let error = doc! { "code": 403, "message": NOT_AS_A_VISITOR };
    assert_eq!(refused.outcome, Err(vec![Bson::Document(error.clone())]));
    let whole = applied(&visitor, &asked, true).await.outcome.expect("the whole answer is given, not thrown");
    assert_eq!(
        whole,
        Bson::Document(doc! { "success": false, "statusCode": 403, "data": Bson::Null, "errors": [error] })
    );

    let website = Sys::new(Arc::clone(&app), "SSR", "shop", &request("shop"));
    let said = messages("SSR", &applied(&website, &asked, false).await);
    assert!(said[0].starts_with("Nothing ran, some recorded changes can not run"), "{said:?}");
}

/// On a real database : the code of each category in turn runs the list of the changes, one more change each time.
/// Each run makes its new change and finds the ones before it made already : the first made by a migration script,
/// the next by a custom API (what the page of API testing runs a migration script as), the next by a scheduler…
/// The notes of the installation say a run made them, under the name of the script the code gave. A run which only
/// looks says what would run and makes nothing ; so does a visitor of a website, refused.
#[tokio::test]
async fn on_a_server_the_code_of_every_category_makes_the_recorded_changes_once_each() {
    let Ok(server) = std::env::var("AM_TEST_MONGODB") else { return };
    let path = "recorded_from_code";
    let real = format!("am_recorded_from_code_{}", std::process::id());
    let Some((app, _root)) = crate::testing::app_on_store_with(path, &[]).await else { return };
    let user_id = ObjectId::new();
    let database = app.meta.database();
    let user = doc! {
        "_id": user_id, "name": path, "apiPath": path, "email": "dev@shop.test", "userType": "ADMIN", "active": true,
    };
    database.collection::<Document>(collection::USERS).insert_one(user).await.expect("the account");
    let instance = doc! {
        "_id": ObjectId::new(), "user": user_id, "active": true, "name": "db", "type": "MONGO_DB",
        "connectionStringForTesting": server.as_str(),
    };
    database.collection::<Document>(collection::INSTANCES).insert_one(instance).await.expect("the instance");
    app.meta.cache().invalidate_all();
    let client = mongodb::Client::with_uri_str(&server).await.expect("a client");
    let _ = client.database(&real).drop().await;

    // The change of each category makes a collection of its own in the database `real`.
    let change = |at: usize| {
        Bson::Document(doc! {
            "id": format!("from-code-{at}"), "operation": "RUN_SCRIPT", "summary": format!("Make made_{at}"),
            "instance": "db", "database": real.as_str(), "statements": [format!("db.createCollection(\"made_{at}\")")],
        })
    };
    let mut changes = Vec::new();
    for (at, category) in CATEGORIES.iter().enumerate() {
        changes.push(change(at));
        let sys = Sys::new(Arc::clone(&app), category, path, &request(path));
        let called = applied(&sys, &bson!({ "changes": changes.clone(), "script": "from_code" }), false).await;
        let results = called.outcome.as_ref().unwrap_or_else(|errors| panic!("{category} : {errors:?}"));
        let mut expected = vec!["ALREADY_APPLIED"; at];
        expected.push("APPLIED");
        assert_eq!(statuses(results), expected, "{category} : {results}");
        let logged = format!("[recorded change] APPLIED from-code-{at} : Make made_{at} (");
        assert!(called.logs.iter().any(|line| line.starts_with(&logged)), "{category} : {:?}", called.logs);
    }
    let there = collections_of(&client, &real).await;
    for at in 0..CATEGORIES.len() {
        assert!(there.contains(&format!("made_{at}")), "made_{at} : {there:?}");
    }
    let ids: Vec<String> = (0..CATEGORIES.len()).map(|at| format!("from-code-{at}")).collect();
    let runs = crate::recorder::record::runs_of(&app, user_id, &ids).await.expect("the notes");
    for id in &ids {
        let run = runs.get(id).unwrap_or_else(|| panic!("a note of {id} : {runs:?}"));
        assert_eq!((run.get_str("how").ok(), run.get_str("script").ok()), (Some("RUN"), Some("from_code")), "{id}");
    }

    // A run which only looks, from a custom API, asked for its whole answer : the new change would run.
    let mut more = changes.clone();
    more.push(change(99));
    let custom_api = Sys::new(Arc::clone(&app), "CUSTOM_APIS", path, &request(path));
    let whole = match applied(&custom_api, &bson!({ "changes": more.clone(), "dryRun": true }), true).await.outcome {
        Ok(Bson::Document(whole)) => whole,
        other => panic!("the whole answer : {other:?}"),
    };
    assert_eq!((whole.get("success"), whole.get("statusCode")), (Some(&Bson::Boolean(true)), Some(&Bson::Int32(200))));
    let looked = statuses(whole.get("data").expect("the results"));
    assert_eq!(looked.len(), CATEGORIES.len() + 1, "{looked:?}");
    assert!(looked[..CATEGORIES.len()].iter().all(|status| status == "ALREADY_APPLIED"), "{looked:?}");
    assert_eq!(looked.last().map(String::as_str), Some("PENDING"));

    // The visitor of a website is refused : the change it names is not made.
    let visitor = Sys::new(Arc::clone(&app), "SSR", path, &request(path)).for_visitor();
    assert_eq!(messages("SSR", &applied(&visitor, &bson!({ "changes": more }), false).await), [NOT_AS_A_VISITOR]);
    let there = collections_of(&client, &real).await;
    assert!(!there.contains(&"made_99".to_owned()), "{there:?}");
    let runs = crate::recorder::record::runs_of(&app, user_id, &["from-code-99".to_owned()]).await.expect("the notes");
    assert!(runs.is_empty(), "{runs:?}");

    let _ = client.database(&real).drop().await;
    let _ = app.meta.database().drop().await;
}
