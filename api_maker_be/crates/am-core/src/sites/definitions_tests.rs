//! What a save says of the definitions of an account, whatever way it is made ([`Changed::by`]). (What goes with it :
//! `crate::instance::kept_definitions_tests`.)

use super::*;

const ACCOUNT: &str = "6500000000000000000000a1";
const OTHER: &str = "6500000000000000000000a2";

fn account(id: &str) -> ObjectId {
    ObjectId::parse_str(id).expect("an id")
}

/// A call of a route about one document, as its steps leave it for the ones after the route.
fn call(model: Model, operation: Operation, old: Option<Document>, body: Document) -> Call {
    let mut call = Call::new(model, operation);
    call.old = old;
    call.body = Bson::Document(body);
    call
}

/// What was changed, when it is of the one account of the tests.
fn of_the_account(changed: &Changed) -> Option<&Defined> {
    assert!(!changed.everybody, "{changed:?}");
    let defined = changed.accounts.get(&account(ACCOUNT));
    assert_eq!(changed.accounts.len(), usize::from(defined.is_some()), "{changed:?}");
    defined
}

fn tables(names: &[[&str; 3]]) -> BTreeSet<[String; 3]> {
    names.iter().map(|table| table.map(str::to_owned)).collect()
}

fn ids(names: &[&str]) -> BTreeSet<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

/// A document of every model which defines something, and what a save of it changes : made, changed (as it was and as it is),
/// put in the place of another one, and removed.
#[test]
fn a_save_changes_what_its_document_defines_as_it_was_and_as_it_is() {
    let place = |table: &str| doc! { "instanceName": "shop", "databaseName": "main", "collectionName": table };
    let of_table = |table: &str| Defined { tables: tables(&[["shop", "main", table]]), ..Defined::default() };
    let of_schema = |table: &str| Defined { system_apis: ids(&["IS_VALID_DATA_FOR_TABLE"]), ..of_table(table) };
    let of_database = |instance: &str| Defined {
        tables: tables(&[[instance, "main", ""]]),
        swept: BTreeSet::from([[instance, "main"].map(str::to_owned)]),
        ..Defined::default()
    };
    let of_instance = |name: &str| Defined {
        tables: tables(&[[name, "", ""]]),
        swept: BTreeSet::from([[name, ""].map(str::to_owned)]),
        ..Defined::default()
    };
    let of_system_api = |id: &str| Defined { system_apis: ids(&[id]), ..Defined::default() };
    let shared = || Defined { shared_code: true, ..Defined::default() };
    let (first, second) = ("6500000000000000000000b1", "6500000000000000000000b2");
    let of_custom_api = |id: &str| Defined { custom_apis: ids(&[id]), ..of_system_api("IS_VALID_DATA_FOR_CUSTOM_API") };
    let settings_of_database = || {
        let mut settings = place(text::DATABASE_SETTINGS);
        settings.insert("apiId", text::DATABASE_SETTINGS);
        settings
    };
    // The document before, the one after, and what each of them is about.
    let documents = [
        (Model::Schemas, place("orders"), place("notes"), of_schema("orders"), of_schema("notes")),
        (Model::CollectionHooks, place("orders"), place("notes"), of_table("orders"), of_table("notes")),
        (Model::InstanceApiHooks, place("orders"), place("notes"), of_table("orders"), of_table("notes")),
        (Model::InstanceApiSettings, place("orders"), settings_of_database(), of_table("orders"), of_database("shop")),
        (
            Model::DatabaseHooks,
            doc! { "instanceName": "shop", "databaseName": "main" },
            doc! { "instanceName": "other", "databaseName": "main" },
            of_database("shop"),
            of_database("other"),
        ),
        (
            Model::InstanceHooks,
            doc! { "instanceName": "shop" },
            doc! { "instanceName": "other" },
            of_instance("shop"),
            of_instance("other"),
        ),
        (
            Model::Instances,
            doc! { "name": "shop" },
            doc! { "name": "other" },
            of_instance("shop"),
            of_instance("other"),
        ),
        (
            Model::SystemApiHooks,
            doc! { "apiId": "GET_INDEXES" },
            doc! { "apiId": "HASH_DATA" },
            of_system_api("GET_INDEXES"),
            of_system_api("HASH_DATA"),
        ),
        (
            Model::SystemApiSettings,
            doc! { "apiId": "GET_INDEXES" },
            doc! { "apiId": "HASH_DATA" },
            of_system_api("GET_INDEXES"),
            of_system_api("HASH_DATA"),
        ),
        (Model::CustomApis, doc! { "name": "a" }, doc! { "name": "b" }, of_custom_api(first), of_custom_api(second)),
        (Model::UtilityClasses, doc! { "name": "a" }, doc! { "name": "b" }, shared(), shared()),
        (Model::AmEvents, doc! { "name": "a" }, doc! { "name": "b" }, shared(), shared()),
        (Model::ProcessInitializers, doc! { "name": "a" }, doc! { "name": "b" }, shared(), shared()),
        (Model::Secrets, doc! { "name": "a" }, doc! { "name": "b" }, Defined::everything(), Defined::everything()),
    ];
    for (model, before, after, of_before, of_after) in documents {
        let as_stored = |id: &str, document: &Document| {
            let mut stored = doc! { "_id": account(id), "user": account(ACCOUNT) };
            stored.extend(document.clone());
            stored
        };
        let (old, new) = (as_stored(first, &before), as_stored(second, &after));
        let mut both = of_before.clone();
        both.tables.extend(of_after.tables.clone());
        both.custom_apis.extend(of_after.custom_apis.clone());
        both.system_apis.extend(of_after.system_apis.clone());
        both.swept.extend(of_after.swept.clone());

        let made = |data: Bson| {
            Changed::by(&call(model, Operation::Create, None, after.clone()), &doc! { "success": true, "data": data })
        };
        let mut of_made = of_after;
        if model == Model::Instances {
            // Nothing was kept of it : it is not looked for.
            of_made.swept.clear();
        }
        assert_eq!(of_the_account(&made(new.clone().into())), Some(&of_made), "{model:?} made");
        if model != Model::Instances {
            let list = made(vec![old.clone(), new.clone()].into());
            assert_eq!(of_the_account(&list), Some(&both), "{model:?} a list of them made");
        }
        // (The id of a document does not change.)
        let same = |mut new: Document| {
            new.insert("_id", account(first));
            new
        };
        let (new, mut of_new) = (same(new), both.clone());
        if model == Model::CustomApis {
            of_new = of_before.clone();
        }
        let changed = Changed::by(
            &call(model, Operation::Change, Some(old.clone()), after.clone()),
            &doc! { "success": true, "data": new },
        );
        assert_eq!(of_the_account(&changed), Some(&of_new), "{model:?} changed");
        let cut = Changed::by(
            &call(model, Operation::Change, Some(old.clone()), after.clone()),
            &doc! { "success": true, "data": { "_id": account(first) } },
        );
        assert_eq!(of_the_account(&cut), Some(&of_new), "{model:?} changed, answered with less");
        let counted = doc! { "success": true, "data": { "matchedCount": 1, "modifiedCount": 1 } };
        let replaced = Changed::by(&call(model, Operation::Replace, Some(old.clone()), after.clone()), &counted);
        assert_eq!(of_the_account(&replaced), Some(&of_new), "{model:?} replaced");
        let removed = Changed::by(
            &call(model, Operation::Remove, Some(old.clone()), Document::new()),
            &doc! { "success": true, "data": old.clone() },
        );
        assert_eq!(of_the_account(&removed), Some(&of_before), "{model:?} removed");
        // A pull saves one after the other, and says it once at its end.
        let mut pulled = call(model, Operation::Change, Some(old.clone()), after.clone());
        pulled.origin = Origin::GitPull;
        assert_eq!(
            Changed::by(&pulled, &doc! { "success": true, "data": old }),
            Changed::default(),
            "{model:?} pulled"
        );
    }
}

/// Models whose documents are part of no answer, or are named by the key of one, and what nobody finds.
#[test]
fn a_save_of_anything_else_changes_nothing() {
    let document = || doc! { "_id": account(OTHER), "user": account(ACCOUNT), "name": "a", "instanceName": "shop" };
    for model in [Model::Groups, Model::ApiUsers, Model::LogProfiles, Model::Schedulers] {
        for operation in [Operation::Create, Operation::Change, Operation::Remove, Operation::RemoveMany] {
            let call = call(model, operation, Some(document()), document());
            assert_eq!(Changed::by(&call, &doc! { "data": document() }), Changed::default(), "{model:?} {operation:?}");
        }
    }
    for operation in [Operation::Query, Operation::ById, Operation::All, Operation::Count] {
        let call = call(Model::Schemas, operation, Some(document()), document());
        assert_eq!(Changed::by(&call, &doc! { "data": document() }), Changed::default(), "{operation:?}");
    }
    // A change of a document which is not there.
    let nobody = call(Model::Schemas, Operation::Change, None, document());
    assert_eq!(Changed::by(&nobody, &doc! { "data": null }), Changed::default());
}

/// Of an account only what its code runs with is part of an answer.
#[test]
fn a_save_of_an_account_changes_its_answers_when_they_are_made_with_it() {
    let person = |more: Document| {
        let mut person = doc! { "_id": account(ACCOUNT), "name": "Asha", "apiPath": "shop", "settings": { "logs": 1 } };
        person.extend(more);
        person
    };
    let by = |old: Document, body: Document, new: Document| {
        Changed::by(&call(Model::Users, Operation::Change, Some(old), body), &doc! { "data": new })
    };
    let everything = Defined::everything();
    let shared = Defined { shared_code: true, ..Defined::default() };
    let sandbox = |text: &str, count: i32| {
        doc! { "settings": { "sandbox": { "environmentVariables": text, "sandboxCount": count } } }
    };
    let languages = |version: &str| doc! { "settings": { "nativeLanguages": { "node": { "use": version } } } };
    for (says, old, new, expected) in [
        ("its name", person(doc! {}), person(doc! { "name": "Asha Rao" }), None),
        ("its sandboxes", person(sandbox("a", 1)), person(sandbox("b", 1)), Some(&shared)),
        ("how many sandboxes", person(sandbox("a", 1)), person(sandbox("a", 2)), None),
        ("a language", person(languages("24")), person(languages("22")), Some(&shared)),
    ] {
        assert_eq!(of_the_account(&by(old.clone(), new.clone(), new.clone())), expected, "{says}");
        // By the path of the field alone : the answer has the whole document.
        assert_eq!(of_the_account(&by(old, doc! { "settings.any": 1 }, new)), expected, "{says}, by its path");
    }
    let mut cut = call(
        Model::Users,
        Operation::Change,
        Some(person(doc! {})),
        doc! { "settings.sandbox.environmentVariables": "b" },
    );
    cut.query.insert("select", "name");
    let answer = doc! { "data": { "_id": account(ACCOUNT), "name": "Asha" } };
    assert_eq!(of_the_account(&Changed::by(&cut, &answer)), Some(&everything), "nobody can say");
    let gone = call(Model::Users, Operation::Remove, Some(person(sandbox("a", 1))), Document::new());
    assert_eq!(Changed::by(&gone, &doc! { "data": person(sandbox("a", 1)) }), Changed::default(), "it goes as a whole");
}

/// A query which removes documents says not which ones : everything of whoever it can reach.
#[test]
fn many_documents_removed_at_once_are_anything_of_their_account() {
    let of_account = doc! { "user": ACCOUNT };
    let by = |reach: Reach, filter: Document| {
        let mut call = call(Model::Schemas, Operation::RemoveMany, None, filter);
        call.reach = reach;
        Changed::by(&call, &doc! { "data": { "deletedCount": 2 } })
    };
    let everything = Defined::everything();
    assert_eq!(of_the_account(&by(Reach::Account(account(ACCOUNT)), doc! { "name": "a" })), Some(&everything));
    assert_eq!(of_the_account(&by(Reach::Account(account(ACCOUNT)), doc! { "user": OTHER })), Some(&everything));
    assert_eq!(of_the_account(&by(Reach::Everything, of_account)), Some(&everything));
    let whoever = by(Reach::Everything, doc! { "name": "a" });
    assert_eq!(whoever, Changed { everybody: true, ..Changed::default() });
}

/// Whoever saves the settings, the hooks or the schema of a table loads the driver of no database for the answers which are
/// kept, whatever the account keeps (`AM_TEST_MONGODB`, `AM_TEST_REDIS`).
#[tokio::test]
async fn what_is_saved_is_told_without_the_driver_of_any_database() {
    let Ok(redis) = std::env::var("AM_TEST_REDIS") else { return };
    let (host, port) = redis.split_once(':').expect("host:port");
    let nodes = format!(r#"{{nodes: [{{port: {port}, host: "{host}", pass: ""}}]}}"#);
    let settings = [("am__redisExternal", nodes.as_str())];
    let Some((app, _root)) = crate::testing::installation_with("saved_without_drivers", &settings).await else {
        return;
    };
    assert!(app.answers.is_configured());
    let user = ObjectId::new();
    let store = async |name: &str, documents: Vec<Document>| {
        app.meta.database().collection::<Document>(name).insert_many(documents).await.expect("stored");
        app.meta.cache().invalidate(name);
    };
    store(collection::USERS, vec![doc! { "_id": user, "apiPath": "shop", "userType": "ADMIN", "active": true }]).await;
    let kinds = app.engines.names();
    let named = kinds.iter().map(|kind| {
        doc! {
            "name": *kind, "type": *kind, "user": user, "active": true,
            "connectionStringForTesting": "postgres://postgres:postgres@127.0.0.1:1/named",
        }
    });
    store(collection::INSTANCES, named.collect()).await;
    for is_kept in [false, true] {
        if is_kept {
            let settings = kinds.iter().map(|kind| {
                doc! {
                    "user": user, "active": true, "instanceName": *kind, "databaseName": "main", "collectionName": "orders",
                    "apiId": text::COLLECTION_SETTINGS, "enableCaching": true,
                }
            });
            store(collection::INSTANCE_API_SETTINGS, settings.collect()).await;
        }
        for kind in &kinds {
            for (model, table) in [
                (Model::CollectionHooks, "orders"),
                (Model::InstanceApiHooks, "orders"),
                (Model::InstanceApiSettings, "orders"),
                (Model::Schemas, "orders"),
                (Model::DatabaseHooks, ""),
                (Model::InstanceHooks, ""),
            ] {
                let mut saved = doc! { "user": user, "instanceName": *kind };
                if model != Model::InstanceHooks {
                    saved.insert("databaseName", "main");
                }
                if !table.is_empty() {
                    saved.insert("collectionName", table);
                }
                let removed = call(model, Operation::Remove, Some(saved), Document::new());
                let changed = Changed::by(&removed, &doc! { "success": true });
                assert_eq!(changed.accounts.len(), 1, "{model:?} of {kind}");
                changed.tell(&app).await;
            }
        }
        assert!(app.engines.loaded().is_empty(), "loaded : {:?}, kept : {is_kept}", app.engines.loaded());
    }
    // The counters of a table of PostgreSQL name the database its connection string leads to.
    let account = app.find_one(collection::USERS, doc! { "_id": user }).await.expect("read").expect("the account");
    let real = async |kind: &str| crate::instance::written::real_database(&app, &account, kind, "main").await;
    assert_eq!(real("POSTGRE_SQL_DB").await, "named");
    assert_eq!(real("MYSQL_DB").await, "main");
    assert!(app.engines.loaded().is_empty(), "loaded : {:?}", app.engines.loaded());
    crate::testing::drop_database(&app).await;
}
