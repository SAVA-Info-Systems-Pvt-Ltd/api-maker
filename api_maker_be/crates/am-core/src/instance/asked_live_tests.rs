//! A column a group hides from its users can not be guessed ([`super::asked`]) : on every kind of database, every API which
//! takes a condition, an order or a group refuses one on a hidden column, and nothing is read, changed or removed by it. What
//! a caller may read it may ask by, in every form of a condition, also where it may not write it.
//!
//! The servers are the ones of [`super::row_owner_live_tests`].

use bson::{Bson, Document, bson, doc};

use super::row_owner_live_tests::{Site, api};
use crate::app::collection;
use crate::consts::InstanceApiKind as K;

/// Columns only : `(may read, may write)`.
fn rules(columns: &[(&str, bool, bool)]) -> Document {
    columns
        .iter()
        .map(|(name, read, write)| {
            ((*name).to_owned(), Bson::Document(doc! { "allowRead": *read, "allowWrite": *write }))
        })
        .collect()
}

/// The site with a second API user, whose group hides columns : the total and the status of an order (the total it may
/// write), the address and the password of a person. Gives its token, the one of the first sees everything.
async fn with_hidden_columns(site: &mut Site) -> String {
    let (account, key) = (site.account, site.key());
    let of = |name: &str| site.app.meta.database().collection::<Document>(name);
    // Whose the rows are is another matter.
    of(collection::INSTANCE_API_SETTINGS).delete_many(doc! {}).await.expect("removed");
    if site.is_mongo() {
        let lists = doc! {
            "properties.tags": ["string"], "properties.items": [{ "name": "string", "price": "number" }],
            "properties.parts": [{ "name": "string", "cost": "number" }],
        };
        let orders = doc! { "collectionName": "orders" };
        of(collection::SCHEMAS).update_one(orders, doc! { "$set": lists }).await.expect("the lists of an order");
    }
    let mut orders =
        rules(&[(key, true, true), ("customer_id", true, true), ("total", false, true), ("status", false, false)]);
    orders.extend(rules(&[
        ("tags", true, true),
        ("items", true, true),
        ("items.name", true, true),
        ("items.price", false, true),
    ]));
    orders.extend(rules(&[("parts.name", true, true), ("parts.cost", false, false)]));
    let people =
        rules(&[(key, true, false), ("user_type", true, false), ("email", false, false), ("password", false, false)]);
    let mut tables = Document::new();
    tables.insert(site.table("orders"), orders);
    tables.insert(site.table("people"), people);
    let tables_of = |name: &str| Bson::from(format!("db:{}:{}", site.database, site.table(name)));
    let mut databases = Document::new();
    databases.insert(site.database.clone(), tables);
    let group = doc! {
        "user": account, "active": true, "name": "some columns", "apisRegex": { "allInstanceApis": true },
        "queryParams": {
            "instanceNames": ["db"], "databaseNames": [format!("db:{}", site.database)],
            "collectionNames": [tables_of("orders"), tables_of("people")],
        },
        "fields": { "db": databases },
    };
    of(collection::GROUPS).insert_one(group).await.expect("the group");
    let api_user = doc! {
        "_id": bson::oid::ObjectId::new(), "guid": "narrow", "user": account, "active": true, "name": "narrow", "username": "narrow", "apiPath": "shop",
        "groupNames": ["some columns"], "apiUserPasswordChangedAt": bson::DateTime::now(),
    };
    of(collection::API_USERS).insert_one(api_user.clone()).await.expect("the API user");
    site.app.meta.cache().invalidate_all();
    crate::system::token::for_api_user(&site.app, &api_user).await.expect("signed").expect("a token")
}

/// Asks as the API user whose group hides columns.
async fn asked(
    site: &mut Site,
    token: &str,
    kind: K,
    more: (Option<u8>, Document, Bson),
) -> super::row_owner_live_tests::Said {
    let open = std::mem::replace(&mut site.app_token, token.to_owned());
    let said = site.ask("nobody", "orders", api(kind), more).await;
    site.app_token = open;
    said
}

const BY_URL: [K; 3] = [K::GetAll, K::GetAllStream, K::Distinct];
const BY_BODY: [K; 6] = [K::Query, K::QueryStream, K::Count, K::DistinctQuery, K::QueryDelete, K::UpdateMany];

/// A question as each kind of API takes it.
fn question(kind: K, asks: &Document) -> (Option<u8>, Document, Bson) {
    if BY_URL.contains(&kind) {
        let text = |name: &str| {
            asks.get(name).map(|value| match value {
                Bson::String(text) => text.clone(),
                other => am_value::json::to_string(other),
            })
        };
        let query = asks.keys().filter_map(|name| Some((name.clone(), Bson::String(text(name)?)))).collect();
        return (None, query, Bson::Undefined);
    }
    let mut body = asks.clone();
    if kind == K::UpdateMany {
        body.insert("updateData", doc! { "total": 1000 });
    }
    (None, Document::new(), Bson::Document(body))
}

async fn hidden_columns_can_not_be_guessed(site: &mut Site) {
    let token = with_hidden_columns(site).await;
    let key = site.key();
    let before = (site.all("orders", "total").await, site.all("orders", "status").await);
    let refused = |said: &super::row_owner_live_tests::Said| {
        said.status == 403 || (said.status == 500 && said.message.contains("403"))
    };

    // `total` may be written, so its name is no news ; `status` is not named, nor is the column of the customer.
    let mut questions = vec![
        (doc! { "find": { "status": "open" } }, None),
        (doc! { "find": { "$and": [{ key: { "$ne": Bson::Null } }, { "status": { "$regex": "^o" } }] } }, None),
        (doc! { "find": { "$or": [{ "total": { "$gt": 5 } }, { key: site.id(1) }] } }, Some("total")),
        (doc! { "find": { "customer_id": { "email": "diya" } } }, None),
        (doc! { "find": { "no_such_column": 1 } }, None),
        (doc! { "sort": "-status" }, None),
        (doc! { "sort": { "total": 1 } }, Some("total")),
    ];
    if !site.is_mongo() {
        questions.push((doc! { "groupBy": "status", "select": "status" }, None));
    }
    for kind in BY_URL.into_iter().chain(BY_BODY) {
        for (asks, named) in &questions {
            // Only the APIs which give rows take an order or a group.
            let gives_rows = matches!(kind, K::GetAll | K::GetAllStream | K::Query | K::QueryStream);
            if !asks.contains_key("find") && !gives_rows {
                continue;
            }
            let said = asked(site, &token, kind, question(kind, asks)).await;
            let shown = format!("{kind:?} {asks} : {} {} {}", said.status, said.data, said.message);
            site.check("a question on a hidden column", refused(&said), &shown);
            let is_named = named.map_or(!said.message.contains("status") && !said.message.contains("email"), |name| {
                said.message.contains(name)
            });
            site.check("the name of a hidden column", is_named, &shown);
        }
    }
    // A row found by a hidden column, and the conditions of what is read with a row.
    let by_status = doc! { "primaryKey": "status" };
    for kind in [K::GetById, K::DeleteById] {
        let open = std::mem::replace(&mut site.app_token, token.clone());
        let mut request = site.request("nobody", "orders", api(kind), (Some(1), Document::new(), Bson::Undefined));
        site.app_token = open;
        request.params.extend(by_status.clone());
        request.params.insert("id", "open");
        let envelope = Box::pin(crate::instance::call(&site.app, request, api(kind))).await.expect("an answer");
        site.check(
            "a row by a hidden column",
            envelope.get("statusCode").and_then(am_value::js::value::as_number) == Some(403.0),
            &format!("{kind:?} {envelope}"),
        );
    }
    for conditions in [doc! { "find": { "email": "diya" } }, doc! { "sort": { "email": 1 } }] {
        let mut deep = doc! { "s_key": "customer_id" };
        deep.extend(conditions);
        let said =
            asked(site, &token, K::Query, (None, Document::new(), bson!({ "find": {}, "deep": [deep.clone()] }))).await;
        site.check(
            "a condition of deep",
            refused(&said),
            &format!("{deep} : {} {} {}", said.status, said.data, said.message),
        );
    }
    // Nothing was changed and nothing removed by all this.
    let after = (site.all("orders", "total").await, site.all("orders", "status").await);
    site.check("the rows after it", before == after, &format!("{after:?}"));

    // What may be read may be asked by, also a column which may not be written, and one of another table.
    let one = doc! { "$and": [{ key: site.id(1) }] };
    let of_customers = doc! { "customer_id": { "user_type": "CUSTOMER" } };
    for (find, wanted) in [
        (doc! {}, 3),
        (one.clone(), 1),
        (doc! { "$and": [{ key: { "$in": [site.id(1), site.id(3)] } }] }, 2),
        (of_customers, 3),
    ] {
        for kind in [K::Query, K::Count, K::GetAll] {
            let said = asked(site, &token, kind, question(kind, &doc! { "find": find.clone() })).await;
            let count = match &said.data {
                Bson::Array(rows) => rows.len().to_string(),
                other => am_value::js::value::to_text(other),
            };
            site.check(
                "a question on a column which is there",
                count == wanted.to_string() && said.status == 200,
                &format!("{kind:?} {find} : {} {} {}", said.status, said.data, said.message),
            );
            let shows = am_value::json::to_string(&said.data);
            site.check("a row without its hidden columns", !shows.contains("open") && !shows.contains("total"), &shows);
        }
    }

    // Written : the columns which may be, by the conditions which may be asked.
    let body = |data: Bson| (None, Document::new(), bson!({ "find": one.clone(), "updateData": data }));
    let said = asked(site, &token, K::UpdateMany, body(bson!({ "total": 77 }))).await;
    let held = site.held("orders", 1, "total").await;
    site.check("update many", held.as_deref() == Some("77"), &format!("{held:?} {} {}", said.status, said.message));
    let said = asked(site, &token, K::UpdateMany, body(bson!({ "status": "x" }))).await;
    let held = site.held("orders", 1, "status").await;
    site.check(
        "update many of a closed column",
        refused(&said) && held.as_deref() == Some("open"),
        &format!("{held:?} {} {}", said.status, said.message),
    );

    if site.is_mongo() {
        in_documents(site, &token).await;
    }
    let said = asked(site, &token, K::QueryDelete, (None, Document::new(), bson!({ "find": one }))).await;
    let left = site.all("orders", "status").await.len();
    site.check("removal by a query", left == 2, &format!("{left} left : {} {}", said.status, said.message));
}

/// What only MongoDB has : lists in a row, the operators of an update, aggregations.
async fn in_documents(site: &mut Site, token: &str) {
    let refused = |said: &super::row_owner_live_tests::Said| said.status == 403;
    let one = site.id(1);
    let list = |operation: Document| {
        (
            None,
            Document::new(),
            bson!({ "find": { "$and": [{ "_id": { "$in": [&one] } }] }, "operations": [operation] }),
        )
    };
    let push = |path: &str, data: Bson| list(doc! { "operation": "push", "path": path, "dataToPush": data });
    for (what, more, is_right) in [
        ("push to a list", push("tags", bson!(["new"])), true),
        ("push items", push("items", bson!([{ "name": "a", "price": 5 }])), true),
        ("push to a closed column", push("status", bson!(["x"])), false),
        // An item goes as a whole, with the columns the caller does not see ; what is added is its own.
        ("add a part", push("parts", bson!([{ "name": "a" }, { "name": "b" }])), true),
        ("add a part with a closed cost", push("parts", bson!([{ "name": "c" }, { "name": "d", "cost": 5 }])), false),
        (
            "take a part by its name",
            list(doc! { "operation": "pull", "path": "parts", "queryToRemove": { "name": "a" } }),
            true,
        ),
        ("take the last part", list(doc! { "operation": "pop", "path": "parts", "direction": 1 }), true),
        (
            "take a part by a closed cost",
            list(doc! { "operation": "pull", "path": "parts", "queryToRemove": { "cost": 5 } }),
            false,
        ),
        (
            "take items by a hidden price",
            list(doc! { "operation": "pull", "path": "items", "queryToRemove": { "price": 5 } }),
            false,
        ),
        (
            "change items by a hidden price",
            list(
                doc! { "operation": "set", "path": "items", "dataToSet": { "items.$[item].name": "b" }, "arrayFilters": [{ "item.price": 5 }] },
            ),
            false,
        ),
        (
            "take items by their name",
            list(doc! { "operation": "pull", "path": "items", "queryToRemove": { "name": "a" } }),
            true,
        ),
    ] {
        let said = asked(site, token, K::ArrayOperations, more).await;
        site.check(
            what,
            refused(&said) != is_right && (!is_right || said.status == 200),
            &format!("{} {} {}", said.status, said.data, said.message),
        );
    }
    let hidden = (
        None,
        Document::new(),
        bson!({ "find": { "status": "open" }, "operations": [{ "operation": "push", "path": "tags", "dataToPush": ["x"] }] }),
    );
    let said = asked(site, token, K::ArrayOperations, hidden).await;
    site.check("array operations by a hidden column", refused(&said), &format!("{} {}", said.status, said.message));

    // A table with a schema takes no operator by id : the schema says so, the rights of the caller do not.
    let update = |changes: Bson| (Some(1), Document::new(), changes);
    let said = asked(site, token, K::UpdateById, update(bson!({ "$inc": { "total": 1 } }))).await;
    site.check(
        "an operator on a column which may be written",
        said.status == 400,
        &format!("{} {}", said.status, said.message),
    );
    for changes in [
        bson!({ "$set": { "status": "x" } }),
        bson!({ "$rename": { "total": "status" } }),
        bson!({ "$unset": { "status": "" } }),
    ] {
        let said = asked(site, token, K::UpdateById, update(changes.clone())).await;
        site.check(
            "an operator on a closed column",
            refused(&said),
            &format!("{changes} : {} {}", said.status, said.message),
        );
    }

    // A hidden column under another name.
    let selects = question(K::GetAll, &doc! { "select": { "customer_id": "$status" } });
    let said = asked(site, token, K::GetAll, selects).await;
    let shows = am_value::json::to_string(&said.data);
    site.check("a hidden column selected as another", !shows.contains("open"), &format!("{} {shows}", said.status));
    let aggregates = |stages: Bson| (None, Document::new(), stages);
    for stages in [
        bson!([{ "$match": { "status": "open" } }]),
        bson!([{ "$match": { "$expr": { "$eq": ["$status", "open"] } } }]),
        bson!([{ "$project": { "customer_id": "$status" } }]),
        bson!([{ "$group": { "_id": "$total" } }]),
        bson!([{ "$sort": { "status": 1 } }]),
        bson!([{ "$unwind": "$items" }, { "$match": { "items.price": 5 } }]),
        bson!([{ "$lookup": { "from": "orders", "localField": "_id", "foreignField": "_id", "as": "tags" } }]),
        bson!([{ "$lookup": { "from": "people", "localField": "customer_id", "foreignField": "_id", "as": "tags" } }]),
    ] {
        let said = asked(site, token, K::Aggregate, aggregates(stages.clone())).await;
        site.check(
            "an aggregation on a hidden column",
            refused(&said),
            &format!("{stages} : {} {} {}", said.status, said.data, said.message),
        );
    }
    // The whole row under the name of a column : it is without what is hidden.
    let whole = bson!([{ "$project": { "customer_id": { "$objectToArray": "$$ROOT" } } }]);
    let said = asked(site, token, K::Aggregate, aggregates(whole)).await;
    let shows = am_value::json::to_string(&said.data);
    site.check(
        "an aggregation of whole rows",
        said.status == 200 && shows.contains("customer_id") && !shows.contains("open") && !shows.contains("total"),
        &format!("{} {shows} {}", said.status, said.message),
    );
    let said = asked(
        site,
        token,
        K::Aggregate,
        aggregates(bson!([{ "$match": { "_id": &one } }, { "$sort": { "customer_id": 1 } }])),
    )
    .await;
    site.check(
        "an aggregation on what is there",
        site.ids(&said.data) == [1],
        &format!("{} {} {}", said.status, said.data, said.message),
    );
}

macro_rules! on_each {
    ($($name:ident, $kind:literal, $variable:literal;)*) => {
        $(
            #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
            async fn $name() {
                let Some(mut site) = Site::open(stringify!($name), $kind, $variable).await else { return };
                hidden_columns_can_not_be_guessed(&mut site).await;
                let wrong = std::mem::take(&mut site.wrong);
                site.close().await;
                assert!(wrong.is_empty(), "{} wrong :\n{}\n", wrong.len(), wrong.join("\n"));
            }
        )*
    };
}

on_each! {
    hidden_mongo, "MONGO_DB", "AM_TEST_MONGODB";
    hidden_mysql, "MYSQL_DB", "AM_TEST_MYSQL";
    hidden_percona, "MYSQL_DB", "AM_TEST_PERCONA";
    hidden_tidb, "MYSQL_DB", "AM_TEST_TIDB";
    hidden_maria, "MARIA_DB", "AM_TEST_MARIADB";
    hidden_pg, "POSTGRE_SQL_DB", "AM_TEST_POSTGRESQL";
}
