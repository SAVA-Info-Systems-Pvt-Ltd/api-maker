//! What an account owns, on an installation of its own : the routes of the models give a person of the panel the
//! documents of its account and no others, and an account removed by another program takes everything it owns with
//! it. They run when `AM_TEST_MONGODB` and `AM_TEST_REDIS` name a scratch database and a Redis
//! (`crate::testing::installation`), and do nothing otherwise. Nothing here runs code of an account.

use std::sync::Arc;

use bson::oid::ObjectId;
use bson::{Bson, Document, doc};

use super::generic::{self, Call, Operation};
use super::models::{self, Model};
use super::reach::{FOR_OTHER_ACCOUNT, OTHER_ACCOUNT, Reach};
use crate::app::{App, collection};
use crate::request::ApiRequest;
use crate::response::Envelope;
use crate::testing::{installation, person};

/// The id of a person [`person`] made.
fn id_of(person: &Document) -> ObjectId {
    ObjectId::parse_str(person.get_str("_id").expect("an id")).expect("an id")
}

/// A document of a model of an account, stored behind the routes.
async fn seed(app: &App, model: Model, user: ObjectId, name: &str) -> ObjectId {
    let id = ObjectId::new();
    let row = doc! { "_id": id, "guid": format!("guid-{name}"), "user": user, "name": name, "active": true };
    generic::documents(app, model).await.insert_one(row).await.expect("stored");
    super::written(app, model.spec().collection).await;
    id
}

/// A route of a model as a person of the panel calls it (`None` : the token of the process).
async fn ask(
    app: &Arc<App>,
    person: Option<&Document>,
    model: Model,
    operation: Operation,
    id: Option<&str>,
    body: Bson,
) -> Envelope {
    let mut call = Call::new(model, operation);
    call.person = person.cloned();
    call.id = id.map(str::to_owned);
    call.body = body;
    if matches!(operation, Operation::Distinct | Operation::DistinctOf) {
        call.field = Some("name".to_owned());
        call.order = Some("asc".to_owned());
    }
    generic::run(app, &mut call).await
}

/// The names of the documents of an answer, in order.
fn names(answer: &Envelope) -> Vec<String> {
    let mut names: Vec<String> = match answer.get("data") {
        Some(Bson::Array(rows)) => rows
            .iter()
            .filter_map(|row| match row {
                Bson::Document(row) => row.get_str("name").ok().map(str::to_owned),
                Bson::String(name) => Some(name.clone()),
                _ => None,
            })
            .collect(),
        _ => panic!("no list : {answer}"),
    };
    names.sort();
    names
}

/// The status and the message of an answer which refused.
fn refusal(answer: &Envelope) -> (i32, String) {
    assert_eq!(answer.get_bool("success").ok(), Some(false), "not refused : {answer}");
    let first = answer
        .get_array("errors")
        .ok()
        .and_then(|errors| errors.first())
        .and_then(Bson::as_document)
        .cloned()
        .unwrap_or_default();
    (first.get_i32("code").unwrap_or(0), first.get_str("message").unwrap_or_default().to_owned())
}

fn other_account() -> (i32, String) {
    (403, OTHER_ACCOUNT.to_owned())
}

fn for_other_account() -> (i32, String) {
    (403, FOR_OTHER_ACCOUNT.to_owned())
}

/// A group as the panel saves one.
fn group(user: ObjectId, name: &str) -> Bson {
    Bson::Document(doc! { "user": user.to_hex(), "name": name, "apisRegex": { "allInstances": true } })
}

#[tokio::test]
async fn a_person_of_the_panel_reaches_the_documents_of_its_account_only() {
    let Some((app, _root)) = installation("accounts_reach").await else { return };
    let root = person(&app, "ROOT", "root@example.com", "the root password").await;
    let ada = person(&app, "ADMIN", "ada@example.com", "the password of ada").await;
    let bob = person(&app, "ADMIN", "bob@example.com", "the password of bob").await;
    let mut dev = person(&app, "DEVELOPER", "dev@example.com", "the password of dev").await;
    let (ada_id, bob_id, dev_id) = (id_of(&ada), id_of(&bob), id_of(&dev));
    // The developer is one of ada : its token says so too.
    app.meta
        .database()
        .collection::<Document>(collection::USERS)
        .update_one(doc! { "_id": dev_id }, doc! { "$set": { "user": ada_id } })
        .await
        .expect("updated");
    app.meta.cache().invalidate(collection::USERS);
    dev.insert("user", ada_id.to_hex());

    let ada_1 = seed(&app, Model::Groups, ada_id, "ada-1").await;
    seed(&app, Model::Groups, ada_id, "ada-2").await;
    let bob_1 = seed(&app, Model::Groups, bob_id, "bob-1").await;
    seed(&app, Model::Groups, dev_id, "dev-1").await;
    let stored = |id: ObjectId| {
        let app = Arc::clone(&app);
        async move { generic::documents(&app, Model::Groups).await.find_one(doc! { "_id": id }).await.expect("read") }
    };
    let (as_ada, as_bob, as_dev, as_root) = (Some(&ada), Some(&bob), Some(&dev), Some(&root));

    // What it reads : the lists, the counts, the values and the pipelines are the ones of its account, whatever the
    // filter says.
    assert_eq!(
        names(&ask(&app, as_ada, Model::Groups, Operation::All, None, Bson::Undefined).await),
        ["ada-1", "ada-2"]
    );
    assert_eq!(
        names(&ask(&app, as_ada, Model::Groups, Operation::Query, None, Bson::Document(doc! {})).await),
        ["ada-1", "ada-2"]
    );
    assert_eq!(
        names(&ask(&app, as_bob, Model::Groups, Operation::Query, None, Bson::Document(doc! { "find": {} })).await),
        ["bob-1"]
    );
    for of_others in [
        doc! { "user": bob_id.to_hex() },
        doc! { "name": "bob-1" },
        doc! { "$or": [{ "user": bob_id.to_hex() }, { "name": "bob-1" }, { "name": "dev-1" }] },
        doc! { "user": { "$ne": ada_id.to_hex() } },
        doc! { "_id": bob_1.to_hex() },
    ] {
        let found = ask(
            &app,
            as_ada,
            Model::Groups,
            Operation::Query,
            None,
            Bson::Document(doc! { "find": of_others.clone() }),
        )
        .await;
        assert_eq!(names(&found), [] as [&str; 0], "{of_others}");
        let counted = ask(&app, as_ada, Model::Groups, Operation::Count, None, Bson::Document(of_others.clone())).await;
        assert_eq!(counted.get("data"), Some(&Bson::Int64(0)), "{of_others}");
        // The filter of the values goes to the database as it was written (an id as a text is no id there) : what
        // it finds is still of the account.
        let values =
            ask(&app, as_ada, Model::Groups, Operation::DistinctOf, None, Bson::Document(of_others.clone())).await;
        assert!(names(&values).iter().all(|name| name.starts_with("ada-")), "{of_others} : {values}");
    }
    assert_eq!(
        ask(&app, as_ada, Model::Groups, Operation::Count, None, Bson::Document(doc! {})).await.get("data"),
        Some(&Bson::Int64(2))
    );
    assert_eq!(
        names(&ask(&app, as_ada, Model::Groups, Operation::Distinct, None, Bson::Undefined).await),
        ["ada-1", "ada-2"]
    );
    assert_eq!(
        names(
            &ask(&app, as_ada, Model::Groups, Operation::DistinctOf, None, Bson::Document(doc! { "active": true }))
                .await
        ),
        ["ada-1", "ada-2"]
    );
    let grouped = ask(
        &app,
        as_ada,
        Model::Groups,
        Operation::Aggregate,
        None,
        bson::bson!([{ "$group": { "_id": "$user", "n": { "$sum": 1 } } }]),
    )
    .await;
    assert_eq!(grouped.get("data"), Some(&bson::bson!([{ "_id": ada_id, "n": 2 }])), "{grouped}");
    let matched = ask(
        &app,
        as_ada,
        Model::Groups,
        Operation::Aggregate,
        None,
        bson::bson!([{ "$match": { "user": bob_id.to_hex() } }]),
    )
    .await;
    assert_eq!(matched.get("data"), Some(&bson::bson!([])), "{matched}");

    // A document of another account, named by its id or by its guid : not read, not changed, not replaced, not
    // removed. It stays as it was.
    let before = stored(bob_1).await;
    for id in [bob_1.to_hex(), format!("guid-bob-1:{}", bob_id.to_hex())] {
        let id = Some(id.as_str());
        assert_eq!(
            refusal(&ask(&app, as_ada, Model::Groups, Operation::ById, id, Bson::Undefined).await),
            other_account()
        );
        assert_eq!(
            refusal(
                &ask(&app, as_ada, Model::Groups, Operation::Change, id, Bson::Document(doc! { "name": "taken" }))
                    .await
            ),
            other_account()
        );
        assert_eq!(
            refusal(&ask(&app, as_ada, Model::Groups, Operation::Replace, id, group(ada_id, "taken")).await),
            other_account()
        );
        assert_eq!(
            refusal(&ask(&app, as_ada, Model::Groups, Operation::Remove, id, Bson::Undefined).await),
            other_account()
        );
    }
    assert_eq!(stored(bob_1).await, before);
    // A delete by query removes what is reached of what it finds.
    let removed = ask(
        &app,
        as_ada,
        Model::Groups,
        Operation::RemoveMany,
        None,
        Bson::Document(doc! { "name": { "$in": ["ada-2", "bob-1", "dev-1"] } }),
    )
    .await;
    assert_eq!(
        removed.get_document("data").ok().and_then(|data| data.get("deletedCount")),
        Some(&Bson::Int64(1)),
        "{removed}"
    );
    assert_eq!(
        names(&ask(&app, None, Model::Groups, Operation::Query, None, Bson::Document(doc! {})).await),
        ["ada-1", "bob-1", "dev-1"]
    );

    // What it saves is saved for its own account : a document is not made for another one, and not moved to one.
    assert_eq!(
        refusal(&ask(&app, as_ada, Model::Groups, Operation::Create, None, group(bob_id, "planted")).await),
        for_other_account()
    );
    let both = Bson::Array(vec![group(ada_id, "mine"), group(bob_id, "planted")]);
    assert_eq!(refusal(&ask(&app, as_ada, Model::Groups, Operation::Create, None, both).await), for_other_account());
    assert_eq!(
        refusal(
            &ask(
                &app,
                as_ada,
                Model::Groups,
                Operation::Create,
                None,
                Bson::Document(doc! { "user": "nobody", "name": "planted" })
            )
            .await
        ),
        for_other_account()
    );
    // Nor with the id of a document another account keeps, with or without naming its own account.
    for mut body in [doc! { "name": "planted" }, doc! { "name": "planted", "user": ada_id.to_hex(), "apisRegex": {} }] {
        body.insert("_id", bob_1.to_hex());
        assert_eq!(
            refusal(&ask(&app, as_ada, Model::Groups, Operation::Create, None, Bson::Document(body)).await),
            other_account()
        );
    }
    assert_eq!(
        refusal(
            &ask(
                &app,
                as_ada,
                Model::Groups,
                Operation::Change,
                Some(&ada_1.to_hex()),
                Bson::Document(doc! { "user": bob_id.to_hex() })
            )
            .await
        ),
        for_other_account()
    );
    assert_eq!(
        refusal(
            &ask(&app, as_ada, Model::Groups, Operation::Replace, Some(&ada_1.to_hex()), group(bob_id, "ada-1")).await
        ),
        for_other_account()
    );
    assert_eq!(
        names(&ask(&app, None, Model::Groups, Operation::Query, None, Bson::Document(doc! {})).await),
        ["ada-1", "bob-1", "dev-1"],
        "nothing was made or moved"
    );
    assert_eq!(stored(ada_1).await.and_then(|kept| kept.get_object_id("user").ok()), Some(ada_id));
    // Its own documents are its own : made, read, changed, removed.
    let made = ask(&app, as_ada, Model::Groups, Operation::Create, None, group(ada_id, "mine")).await;
    assert_eq!(made.get_bool("success").ok(), Some(true), "{made}");
    let mine = made
        .get_document("data")
        .ok()
        .and_then(|made| made.get("_id"))
        .map(am_value::js::value::to_text)
        .expect("the id of the new group");
    let read = ask(&app, as_ada, Model::Groups, Operation::ById, Some(&mine), Bson::Undefined).await;
    assert_eq!(read.get_document("data").ok().and_then(|read| read.get_str("name").ok()), Some("mine"), "{read}");
    let changed = ask(
        &app,
        as_ada,
        Model::Groups,
        Operation::Change,
        Some(&mine),
        Bson::Document(doc! { "name": "mine too", "user": ada_id.to_hex() }),
    )
    .await;
    assert_eq!(
        changed.get_document("data").ok().and_then(|changed| changed.get_str("name").ok()),
        Some("mine too"),
        "{changed}"
    );
    let gone = ask(&app, as_ada, Model::Groups, Operation::Remove, Some(&mine), Bson::Undefined).await;
    assert_eq!(gone.get_bool("success").ok(), Some(true), "{gone}");
    // A document which is not there is answered as it was : nothing found.
    let nothing =
        ask(&app, as_ada, Model::Groups, Operation::ById, Some(&ObjectId::new().to_hex()), Bson::Undefined).await;
    assert_eq!((nothing.get_bool("success").ok(), nothing.get("data")), (Some(true), Some(&Bson::Null)), "{nothing}");

    // The people : an account is itself and the developers it added. A developer is an account of its own.
    let emails = |answer: &Envelope| {
        let mut emails: Vec<String> = answer
            .get_array("data")
            .expect("a list")
            .iter()
            .filter_map(|person| person.as_document()?.get_str("email").ok().map(str::to_owned))
            .collect();
        emails.sort();
        emails
    };
    let everybody = Bson::Document(doc! { "find": {} });
    assert_eq!(
        emails(&ask(&app, as_ada, Model::Users, Operation::Query, None, everybody.clone()).await),
        ["ada@example.com", "dev@example.com"]
    );
    assert_eq!(
        emails(&ask(&app, as_bob, Model::Users, Operation::Query, None, everybody.clone()).await),
        ["bob@example.com"]
    );
    assert_eq!(
        emails(&ask(&app, as_dev, Model::Users, Operation::Query, None, everybody.clone()).await),
        ["dev@example.com"]
    );
    assert_eq!(
        ask(&app, as_ada, Model::Users, Operation::Count, None, Bson::Document(doc! { "userType": "ROOT" }))
            .await
            .get("data"),
        Some(&Bson::Int64(0))
    );
    for (who, whom) in [(as_ada, &bob), (as_ada, &root), (as_bob, &dev), (as_dev, &ada), (as_dev, &bob)] {
        let id = whom.get_str("_id").ok();
        assert_eq!(refusal(&ask(&app, who, Model::Users, Operation::ById, id, Bson::Undefined).await), other_account());
        assert_eq!(
            refusal(
                &ask(&app, who, Model::Users, Operation::Change, id, Bson::Document(doc! { "name": "taken" })).await
            ),
            other_account()
        );
        assert_eq!(
            refusal(&ask(&app, who, Model::Users, Operation::Remove, id, Bson::Undefined).await),
            other_account()
        );
    }
    for (who, whom) in [(as_ada, &ada), (as_ada, &dev), (as_dev, &dev)] {
        let read = ask(&app, who, Model::Users, Operation::ById, whom.get_str("_id").ok(), Bson::Undefined).await;
        assert_eq!(
            read.get_document("data").ok().and_then(|read| read.get_str("email").ok()),
            whom.get_str("email").ok(),
            "{read}"
        );
        assert!(
            read.get_document("data").is_ok_and(|read| !read.contains_key("password")),
            "a person is answered without its password"
        );
    }
    assert_eq!(names(&ask(&app, as_dev, Model::Groups, Operation::Query, None, everybody.clone()).await), ["dev-1"]);
    // A developer saves itself with its administrator as its `user` : the account it has stays. No other is named.
    let mut call = Call::new(Model::Users, Operation::Change);
    (call.id, call.reach) = (Some(dev_id.to_hex()), Reach::Account(dev_id));
    call.body = Bson::Document(doc! { "name": "Dev", "user": ada_id.to_hex() });
    assert!(super::reach::admit(&app, &call).await.is_ok());
    call.body = Bson::Document(doc! { "name": "Dev", "user": bob_id.to_hex() });
    assert!(super::reach::admit(&app, &call).await.is_err(), "a developer does not move to another administrator");

    // The root user reaches every account, as does the token the process was started with.
    for whole in [as_root, None] {
        assert_eq!(
            names(&ask(&app, whole, Model::Groups, Operation::Query, None, everybody.clone()).await),
            ["ada-1", "bob-1", "dev-1"]
        );
        let read = ask(&app, whole, Model::Groups, Operation::ById, Some(&bob_1.to_hex()), Bson::Undefined).await;
        assert_eq!(read.get_document("data").ok().and_then(|read| read.get_str("name").ok()), Some("bob-1"), "{read}");
        assert_eq!(emails(&ask(&app, whole, Model::Users, Operation::Query, None, everybody.clone()).await).len(), 4);
    }
    // What a token says is as old as the token : a person whose token says it is the root user and who is kept as an
    // administrator reaches its own account; a person who is not kept any more reaches nothing.
    let mut said_root = ada.clone();
    said_root.insert("userType", "ROOT");
    assert_eq!(
        names(&ask(&app, Some(&said_root), Model::Groups, Operation::Query, None, everybody.clone()).await),
        ["ada-1"]
    );
    let lookup = bson::bson!([{ "$lookup": { "from": "am_root_user_settings", "pipeline": [], "as": "settings" } }]);
    assert_eq!(refusal(&ask(&app, Some(&said_root), Model::Groups, Operation::Aggregate, None, lookup).await).0, 403);
    // Nor does it add an administrator, which the root user alone does.
    let eve = Bson::Document(
        doc! { "name": "Eve", "email": "eve@example.com", "apiPath": "eve", "userType": "ADMIN", "active": true },
    );
    for who in [Some(&said_root), as_ada, as_dev] {
        assert_eq!(
            refusal(&ask(&app, who, Model::Users, Operation::Create, None, eve.clone()).await),
            (403, "Only the root user can add an admin user.".to_owned())
        );
    }
    let nobody =
        doc! { "_id": ObjectId::new().to_hex(), "email": "nobody@example.com", "userType": "ROOT", "active": true };
    assert_eq!(refusal(&ask(&app, Some(&nobody), Model::Groups, Operation::Query, None, everybody).await).0, 401);
    crate::testing::drop_database(&app).await;
}

#[tokio::test]
async fn an_account_removed_by_another_program_takes_everything_it_owns_with_it() {
    const PROGRAM: &str = "the token of the other program, 48 characters long";
    let Some((app, _root)) = installation("accounts_removed").await else { return };
    person(&app, "ROOT", "root@example.com", "the root password").await;
    let acme = person(&app, "ADMIN", "acme@example.com", "the password of acme").await;
    let developer = person(&app, "DEVELOPER", "acme-dev@example.com", "the password of the developer").await;
    let other = person(&app, "ADMIN", "other@example.com", "the password of other").await;
    let (acme_id, developer_id, other_id) = (id_of(&acme), id_of(&developer), id_of(&other));
    let users = app.meta.database().collection::<Document>(collection::USERS);
    users.update_one(doc! { "_id": developer_id }, doc! { "$set": { "user": acme_id } }).await.expect("updated");
    let token = am_crypto::fixed_iv::encrypt(PROGRAM, crate::testing::DB_KEY).expect("encrypted");
    let settings = app.meta.database().collection::<Document>(collection::ROOT_USER_SETTINGS);
    settings
        .update_one(
            doc! { "active": true },
            doc! { "$set": { "operateUsingApi": true, "rootUserCommunicationToken": token } },
        )
        .await
        .expect("updated");
    app.meta.cache().invalidate(collection::ROOT_USER_SETTINGS);
    app.meta.cache().invalidate(collection::USERS);

    // Something of every model for the account, for its developer and for another account. The logs are kept in the
    // database of the logs, which this installation has none of.
    let owned: Vec<Model> = models::ALL
        .iter()
        .map(|spec| spec.model)
        .filter(|model| !matches!(model, Model::Users | Model::Logs))
        .collect();
    let mut schedulers = Vec::new();
    for model in &owned {
        for (owner, name) in [(acme_id, "of-acme"), (developer_id, "of-the-developer"), (other_id, "of-other")] {
            let id = seed(&app, *model, owner, name).await;
            if *model == Model::Schedulers {
                schedulers.push((owner, id));
            }
        }
    }
    // And what is kept for them next to the database.
    let keys_of = |owner: ObjectId, path: &str| {
        let mut keys = vec![
            format!("AM:temp:internal:{}:logs", owner.to_hex()),
            format!("AM:temp:internal:test-run-last:{}", owner.to_hex()),
            format!("AM:important:sandbox-build:{}|javascript", owner.to_hex()),
            format!("AM:important:auto-increment:{path}:orders"),
        ];
        for (_, scheduler) in schedulers.iter().filter(|(of, _)| *of == owner) {
            keys.push(format!("AM:important:scheduler-runs:{}", scheduler.to_hex()));
            keys.push(format!("AM:important:scheduler-runs-now:{}", scheduler.to_hex()));
        }
        keys
    };
    let (of_acme, of_developer, of_other) =
        (keys_of(acme_id, "acme"), keys_of(developer_id, "acme-dev"), keys_of(other_id, "other"));
    // No other test flushes the keys of the shared Redis until they are checked.
    let keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    for key in of_acme.iter().chain(&of_developer).chain(&of_other) {
        assert!(crate::kv::set(&app, key, "kept", 600).await, "{key}");
    }

    let operate = |operation: &'static str, path: &'static str| {
        let app = Arc::clone(&app);
        let body = doc! { "token": PROGRAM, "operation": operation, "payload": { "apiPath": path } };
        async move {
            super::operate_by_api::handle(
                &app,
                &ApiRequest { method: "POST".to_owned(), body: Bson::Document(body), ..ApiRequest::default() },
            )
            .await
        }
    };
    assert_eq!(operate("DELETE_ADMIN_USER", "acme").await.expect("removed"), Bson::Boolean(true));

    // The account and its developer are gone, with every document of theirs in every model. The other account has
    // all of its own.
    let people: Vec<String> = {
        use futures_util::TryStreamExt as _;
        let found: Vec<Document> = users.find(doc! {}).await.expect("read").try_collect().await.expect("read");
        let mut emails: Vec<String> =
            found.iter().filter_map(|person| person.get_str("email").ok().map(str::to_owned)).collect();
        emails.sort();
        emails
    };
    assert_eq!(people, ["other@example.com", "root@example.com"]);
    for model in &owned {
        let documents = generic::documents(&app, *model).await;
        let left =
            documents.count_documents(doc! { "user": { "$in": [acme_id, developer_id] } }).await.expect("counted");
        assert_eq!(left, 0, "{model:?} : documents of the removed account are left");
        assert_eq!(
            documents.count_documents(doc! { "user": other_id }).await.expect("counted"),
            1,
            "{model:?} : the other account lost a document"
        );
    }
    // No collection of the database names them any more, whatever it is.
    for name in app.meta.database().list_collection_names().await.expect("listed") {
        let collection = app.meta.database().collection::<Document>(&name);
        let named = doc! { "$or": [{ "user": { "$in": [acme_id, developer_id] } }, { "user": { "$in": [acme_id.to_hex(), developer_id.to_hex()] } }] };
        assert_eq!(collection.count_documents(named).await.expect("counted"), 0, "{name}");
    }
    for key in of_acme.iter().chain(&of_developer) {
        assert_eq!(crate::kv::get(&app, key).await, None, "{key} is left");
    }
    for key in &of_other {
        assert_eq!(crate::kv::get(&app, key).await.as_deref(), Some("kept"), "{key} of the other account");
    }
    drop(keys_stay);

    // An account which is not there : nothing to remove. A path has to be named.
    assert_eq!(operate("DELETE_ADMIN_USER", "acme").await.expect("answered"), Bson::Boolean(false));
    assert_eq!(operate("DELETE_ADMIN_USER", "no-such-account").await.expect("answered"), Bson::Boolean(false));
    assert!(operate("DELETE_ADMIN_USER", "").await.is_err());
    let keys: Vec<&str> = of_other.iter().map(String::as_str).collect();
    crate::kv::remove(&app, &keys).await;
    crate::testing::drop_database(&app).await;
}
