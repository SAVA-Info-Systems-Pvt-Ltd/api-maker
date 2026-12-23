//! Kept answers and the pages of the panel which change what a server holds : a collection renamed or removed, a database
//! renamed or removed. What was kept of their tables is not given any more.
//!
//! The tests need what the ones of [`crate::instance::kept_deep_tests`] need : else they do nothing.

use bson::{Bson, Document, bson, doc};

use super::{databases, designer};
use crate::app::collection;
use crate::consts::{InstanceApiKind as K, text};
use crate::instance::kept_deep_tests::{Keeping, Shop, plain, schema};
use crate::request::ApiRequest;

/// What the APIs of the tables of a database answer, and the orders with their customers.
async fn answers(shop: &Shop, database: &str) -> Vec<String> {
    let mut answers = Vec::new();
    for table in ["orders", "notes", "papers", "cities"] {
        let (names, sort) = (("mongo", database, table), doc! { "sort": "_id" });
        let rows = shop.call_of(names, plain(K::GetAll), sort, Bson::Undefined, Document::new()).await;
        answers.push(format!("{database} : {table} : {rows}"));
    }
    for table in ["customers", "clients"] {
        let body = bson!({ "deep": [{ "s_key": "customer_id", "t_col": table }], "sort": { "_id": 1 } });
        let names = ("mongo", database, "orders");
        let rows = shop.call_of(names, plain(K::Query), Document::new(), body, Document::new()).await;
        answers.push(format!("{database} : orders with their {table} : {rows}"));
    }
    answers
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_answer_is_made_anew_once_a_page_of_the_panel_changes_which_tables_there_are() {
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Some(shop) = Shop::open_with("kept_pages", Keeping::TheDatabase, &[]).await else { return };
    let (database, other) = (shop.rows.name().to_owned(), format!("{}_two", shop.rows.name()));
    shop.rows.client().database(&other).drop().await.expect("the other database of the test starts empty");
    let settings = doc! {
        "user": shop.account, "instanceName": "mongo", "databaseName": &other, "collectionName": text::DATABASE_SETTINGS,
        "apiId": text::DATABASE_SETTINGS, "apiAccessType": "IS_PUBLIC", "enableCaching": true,
    };
    shop.store(collection::INSTANCE_API_SETTINGS, vec![settings]).await;
    let all = async || [answers(&shop, &database).await, answers(&shop, &other).await].concat();
    let asked = |more: Document, body: Document| {
        let mut params = doc! { "apiPath": "shop", "instanceName": "mongo", "database": &database };
        params.extend(more);
        ApiRequest { method: "POST".to_owned(), params, body: body.into(), ..ApiRequest::default() }
    };
    let app = &shop.app;
    let renames = |from: &str, to: &str| asked(doc! {}, doc! { "oldName": from, "newName": to });
    let mut wrong = Vec::new();
    for step in [
        "a collection is renamed",
        "a collection rows refer to is renamed",
        "a collection is removed",
        "a database is renamed",
        "a database is removed",
    ] {
        let first = all().await;
        let said = match step {
            "a collection is renamed" => databases::rename_collection(app, &renames("notes", "papers"), "shop").await,
            "a collection rows refer to is renamed" => {
                databases::rename_collection(app, &renames("customers", "clients"), "shop").await
            }
            "a collection is removed" => {
                databases::drop_collection(app, &asked(doc! { "collection": "cities" }, doc! {}), "shop").await
            }
            "a database is renamed" => {
                let (from, to) = (doc! { "name": &database }, doc! { "name": &other });
                let body = doc! { "database": &database, "original": from, "design": to, "run": true };
                Box::pin(designer::alter_database(app, &asked(doc! {}, body), "shop", None)).await
            }
            _ => {
                let body = doc! { "instanceName": "mongo", "databaseName": &other };
                databases::drop_database(app, &asked(doc! {}, body), "shop").await
            }
        };
        let said = said.unwrap_or_else(|thrown| panic!("{step} : {thrown:?}"));
        let next = all().await;
        shop.forget().await;
        let truth = all().await;
        assert_ne!(first, truth, "{step} : it shows : {said}");
        let old = next.into_iter().zip(truth).filter(|(next, truth)| next != truth);
        wrong.extend(old.map(|(next, truth)| format!("{step} : {next}, not {truth}")));
        shop.forget().await;
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    shop.close().await;
}

/// The schemas of a database say another name from now on, and the first one again : what was answered with them, or without
/// them, is made anew. (The table which is asked for is one of another database, whose schema stays as it is : its request
/// does not know the ones its rows refer to.)
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_answer_is_made_anew_once_the_schemas_of_a_database_it_refers_to_are_moved() {
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Some(shop) = Shop::open_with("kept_moved", Keeping::TheDatabase, &[]).await else { return };
    let (database, asked) = (shop.rows.name().to_owned(), format!("{}_two", shop.rows.name()));
    let of_asked = doc! { "user": shop.account, "instanceName": "mongo", "databaseName": &asked };
    let with = |more: Document| of_asked.clone().into_iter().chain(more).collect::<Document>();
    let to_customer = doc! { "__type": "number", "database": &database, "collection": "customers" };
    let columns = doc! { "_id": { "__type": "number", "isPrimaryKey": true }, "customer_id": to_customer };
    let of_orders = doc! {
        "active": true, "collectionName": "orders", "properties": columns, "calculated": { "primaryKey": "_id" },
    };
    shop.store(collection::SCHEMAS, vec![with(of_orders)]).await;
    let settings = text::DATABASE_SETTINGS;
    let of_database = doc! {
        "collectionName": settings, "apiId": settings, "apiAccessType": "IS_PUBLIC", "enableCaching": true,
    };
    shop.store(collection::INSTANCE_API_SETTINGS, vec![with(of_database)]).await;
    let rows = shop.rows.client().database(&asked);
    rows.drop().await.expect("the other database of the test starts empty");
    let order = doc! { "_id": 1, "customer_id": 1 };
    rows.collection::<Document>("orders").insert_one(order).await.expect("an order");

    // (Without the schema of the customers nobody knows what a city is : the answer says so.)
    let ask = async || {
        let (api, body) = (schema(K::Query), bson!({ "deep": [{ "s_key": "customer_id", "deep": ["city_id"] }] }));
        let request = Shop::request(("mongo", &asked, "orders"), api, Document::new(), body);
        Box::pin(crate::instance::call(&shop.app, request, api)).await.expect("an answer").to_string()
    };
    let (instance, moved) = (doc! { "name": "mongo" }, format!("{database}_moved"));
    let mut wrong = Vec::new();
    for (from, to) in [(&database, &moved), (&moved, &database)] {
        let first = ask().await;
        assert_eq!(ask().await, first);
        let moved = designer::move_schemas(&shop.app, shop.account, &instance, from, to).await.expect("moved");
        assert!(moved > 1, "{moved}");
        let next = ask().await;
        shop.forget().await;
        let truth = ask().await;
        assert_ne!(first, truth, "from {from} to {to} : it shows");
        if next != truth {
            wrong.push(format!("from {from} to {to} : {next}, not {truth}"));
        }
        shop.forget().await;
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    rows.drop().await.expect("the other database of the test goes");
    shop.close().await;
}
