//! A column a group hides from its users can not be guessed ([`super::asked`]) : on every kind of database, every API which
//! takes a condition, an order or a group refuses one on a hidden column, and nothing is read, changed or removed by it. What
//! a caller may read it may ask by, in every form of a condition, also where it may not write it.
//!
//! The servers are the ones of [`super::row_owner_live_tests`].

use std::sync::Arc;

use am_sandbox::Calls as _;
use bson::{Bson, Document, bson, doc};

use super::row_owner_live_tests::{Site, api};
use super::where_statements_run_tests::Runner;
use crate::app::collection;
use crate::consts::{InstanceApiKind as K, header};
use crate::sys::Sys;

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
            // The group does not list these, so they are hidden : a number MongoDB keeps of a collection has the same name, a
            // place, and a part of a column the group may read.
            "properties.count": "number", "properties.spot": ["number"],
            "properties.box": { "size": "number", "code": "string" },
            "properties.meta": { "__type": "json" },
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
    orders.extend(rules(&[("box", true, true), ("box.size", true, true)]));
    if site.is_mongo() {
        // (A field no schema knows, which the group lists.)
        orders.extend(rules(&[("place", true, true), ("meta", true, true)]));
    }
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

/// A third API user, whose group hides columns of the persons and says nothing of the orders. Gives its token.
async fn with_hidden_persons(site: &Site) -> String {
    let of = |name: &str| site.app.meta.database().collection::<Document>(name);
    let mut group =
        of(collection::GROUPS).find_one(doc! { "name": "some columns" }).await.expect("read").expect("a group");
    group.extend(doc! { "_id": bson::oid::ObjectId::new(), "name": "no persons" });
    let tables = group.get_document_mut("fields").and_then(|fields| fields.get_document_mut("db"));
    tables.and_then(|databases| databases.get_document_mut(&site.database)).expect("the tables").remove("orders");
    of(collection::GROUPS).insert_one(group).await.expect("the group");
    let mut api_user = of(collection::API_USERS).find_one(doc! { "guid": "narrow" }).await.expect("read").expect("one");
    api_user.extend(doc! {
        "_id": bson::oid::ObjectId::new(), "guid": "other", "name": "other", "username": "other", "groupNames": ["no persons"],
    });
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

async fn hidden_columns_can_not_be_guessed(site: &mut Site, token: &str) {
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
            let said = asked(site, token, kind, question(kind, asks)).await;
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
        let open = std::mem::replace(&mut site.app_token, token.to_owned());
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
            asked(site, token, K::Query, (None, Document::new(), bson!({ "find": {}, "deep": [deep.clone()] }))).await;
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
            let said = asked(site, token, kind, question(kind, &doc! { "find": find.clone() })).await;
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
    let said = asked(site, token, K::UpdateMany, body(bson!({ "total": 77 }))).await;
    let held = site.held("orders", 1, "total").await;
    site.check("update many", held.as_deref() == Some("77"), &format!("{held:?} {} {}", said.status, said.message));
    let said = asked(site, token, K::UpdateMany, body(bson!({ "status": "x" }))).await;
    let held = site.held("orders", 1, "status").await;
    site.check(
        "update many of a closed column",
        refused(&said) && held.as_deref() == Some("open"),
        &format!("{held:?} {} {}", said.status, said.message),
    );

    if site.is_mongo() {
        in_documents(site, token).await;
    }
    let said = asked(site, token, K::QueryDelete, (None, Document::new(), bson!({ "find": one }))).await;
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
    first_stages(site, token).await;
    other_tables(site, token).await;
}

/// What a pipeline reads and writes besides its own table, with the rights of the caller for each of those tables : on the way to
/// an outside caller, and for code which carries its token.
async fn other_tables(site: &mut Site, token: &str) {
    let database = crate::testing::mongodb_of_instances().await.database(&site.database);
    let of = |name: &str| database.collection::<Document>(name);
    // A field no schema knows, and a boss.
    let people = of("people");
    people.update_many(doc! {}, doc! { "$set": { "forgotten": "unlisted" } }).await.expect("changed");
    let [one, two, three] = [1, 2, 3].map(|number| bson::oid::ObjectId::parse_str(site.id(number)).expect("an id"));
    for (person, boss) in [(one, two), (two, three)] {
        people.update_one(doc! { "_id": person }, doc! { "$set": { "boss": boss } }).await.expect("changed");
    }
    of("orders").update_many(doc! {}, doc! { "$set": { "forgotten": "unlisted" } }).await.expect("changed");

    let hidden = ["pw", "diya", "kabir", "open", "hush", "unlisted", "total", "password", "boss"];
    let of_customer = |more: Document| {
        let mut lookup =
            doc! { "from": "people", "localField": "customer_id", "foreignField": "_id", "as": "customer" };
        lookup.extend(more);
        bson!({ "$lookup": lookup })
    };
    let id = |number: u8| format!("65a0000000000000000000{number:02x}");
    let persons = |ids: &[u8]| -> Vec<Bson> {
        let kind = |id: u8| if id == 3 { "ROOT" } else { "CUSTOMER" };
        ids.iter().map(|person| bson!({ "_id": id(*person), "user_type": kind(*person) })).collect()
    };
    let by_id = bson!({ "$sort": { "_id": 1 } });
    let bosses = doc! { "from": "people", "startWith": "$customer_id", "connectFromField": "_id", "connectToField": "_id", "as": "chain", "depthField": "far" };
    for (what, stages, wanted) in [
        (
            "a lookup",
            bson!([{ "$match": { "_id": id(1) } }, of_customer(doc! {}), { "$project": { "_id": 0, "customer": 1 } }]),
            bson!([{ "customer": persons(&[1]) }]),
        ),
        (
            "a lookup whose rows are taken apart",
            bson!([by_id.clone(), of_customer(doc! {}), { "$unwind": "$customer" }, { "$replaceWith": "$customer" }]),
            Bson::Array(persons(&[1, 1, 2])),
        ),
        (
            "a lookup with a pipeline",
            bson!([{ "$limit": 1 }, { "$lookup": { "from": "people", "pipeline": [{ "$match": { "user_type": "ROOT" } }], "as": "customer" } }, { "$project": { "_id": 0, "customer": 1 } }]),
            bson!([{ "customer": persons(&[3]) }]),
        ),
        (
            "whole rows of a lookup",
            bson!([{ "$limit": 1 }, { "$lookup": { "from": "people", "pipeline": [by_id.clone(), { "$project": { "_id": 0, "all": { "$objectToArray": "$$ROOT" } } }, { "$limit": 1 }], "as": "customer" } }, { "$project": { "_id": 0, "customer": 1 } }]),
            bson!([{ "customer": [{ "all": [{ "k": "_id", "v": id(1) }, { "k": "user_type", "v": "CUSTOMER" }] }] }]),
        ),
        (
            "the rows of another table",
            bson!([{ "$match": { "_id": Bson::Null } }, { "$unionWith": "people" }, by_id.clone()]),
            Bson::Array(persons(&[1, 2, 3])),
        ),
        (
            "the rows of another table by a pipeline",
            bson!([{ "$match": { "_id": Bson::Null } }, { "$unionWith": { "coll": "people", "pipeline": [{ "$match": { "user_type": "ROOT" } }] } }]),
            Bson::Array(persons(&[3])),
        ),
        (
            "a graph",
            bson!([{ "$match": { "_id": id(3) } }, { "$graphLookup": bosses.clone() }, { "$project": { "_id": 0, "chain": 1 } }]),
            bson!([{ "chain": [{ "_id": id(2), "far": 0, "user_type": "CUSTOMER" }] }]),
        ),
        (
            "inside other stages",
            bson!([{ "$limit": 1 }, { "$facet": { "a": [{ "$unionWith": { "coll": "people", "pipeline": [by_id.clone(), { "$limit": 1 }] } }, { "$match": { "user_type": "CUSTOMER" } }] } }]),
            bson!([{ "a": persons(&[1]) }]),
        ),
        // The own table once more.
        (
            "the own table",
            bson!([{ "$match": { "_id": id(3) } }, { "$lookup": { "from": "orders", "localField": "_id", "foreignField": "_id", "as": "tags" } }, { "$project": { "_id": 0, "tags.box": 1, "tags.customer_id": 1 } }]),
            bson!([{ "tags": [{ "customer_id": id(2), "box": { "size": 5 } }] }]),
        ),
        // Behind a stage which tells of the table.
        (
            "a table behind numbers",
            bson!([{ "$collStats": { "count": {} } }, { "$unionWith": "people" }, { "$match": { "user_type": "ROOT" } }]),
            Bson::Array(persons(&[3])),
        ),
    ] {
        let said = asked(site, token, K::Aggregate, (None, Document::new(), stages.clone())).await;
        let shows = am_value::json::to_string(&said.data);
        site.check(
            what,
            said.status == 200
                && shows == am_value::json::to_string(&wanted)
                && !hidden.iter().any(|word| shows.contains(word)),
            &format!("{stages} : {} {shows} {}", said.status, said.message),
        );
        let said = by_a_script(site, token, &stages).await;
        site.check(
            &format!("{what}, for a script"),
            said == (true, am_value::json::to_string(&wanted)),
            &format!("{said:?}"),
        );
        // A generated API gives its own table whole, and the others with the same rights.
        let api = crate::consts::InstanceApi { kind: K::Aggregate, schema: false };
        let open = std::mem::replace(&mut site.app_token, token.to_owned());
        let said = site.ask("nobody", "orders", api, (None, Document::new(), stages.clone())).await;
        site.app_token = open;
        let shows = am_value::json::to_string(&said.data);
        site.check(
            &format!("{what}, of a generated API"),
            said.status == 200 && !["pw", "diya", "kabir", "password", "boss"].iter().any(|word| shows.contains(word)),
            &format!("{} {shows} {}", said.status, said.message),
        );
    }

    let mut by_boss = bosses.clone();
    by_boss.insert("connectFromField", "boss");
    let mut by_letters = bosses;
    by_letters.insert("restrictSearchWithMatch", doc! { "password": { "$regex": "^p" } });
    for stages in [
        // Columns of the other table the caller does not see, by what they are found with and by what they are called.
        bson!([{ "$lookup": { "from": "people", "localField": "user_type", "foreignField": "password", "as": "p" } }]),
        bson!([{ "$lookup": { "from": "people", "localField": "user_type", "foreignField": "forgotten", "as": "p" } }]),
        bson!([of_customer(doc! { "pipeline": [{ "$match": { "email": { "$regex": "^d" } } }] })]),
        bson!([of_customer(doc! { "pipeline": [{ "$set": { "user_type": "$password" } }] })]),
        bson!([{ "$unionWith": { "coll": "people", "pipeline": [{ "$group": { "_id": "$password" } }] } }]),
        bson!([{ "$graphLookup": by_boss }]),
        bson!([{ "$graphLookup": by_letters }]),
        // A table whose columns are not all the caller's to write.
        bson!([{ "$project": { "user_type": "ROOT" } }, { "$merge": { "into": "people", "whenMatched": "merge" } }]),
        bson!([{ "$out": "orders" }]),
    ] {
        let said = asked(site, token, K::Aggregate, (None, Document::new(), stages.clone())).await;
        site.check(
            "a stage which asks or writes what is hidden of another table",
            said.status == 403,
            &format!("{stages} : {} {} {}", said.status, said.data, said.message),
        );
        let said = by_a_script(site, token, &stages).await;
        site.check(
            "a stage which asks or writes what is hidden of another table, for a script",
            !said.0 && said.1.contains("403"),
            &format!("{stages} : {said:?}"),
        );
    }

    // A table the group does not open at all : no pipeline of an outside caller reaches it. Code reaches every table.
    let tickets = bson!([{ "$limit": 1 }, { "$lookup": { "from": "tickets", "pipeline": [by_id.clone()], "as": "t" } }, { "$project": { "_id": 0, "n": { "$size": "$t" } } }]);
    for (stages, table) in [
        (tickets.clone(), "tickets"),
        (bson!([{ "$unionWith": "tickets" }]), "tickets"),
        (
            bson!([{ "$graphLookup": { "from": "ticket_messages", "startWith": "$_id", "connectFromField": "a", "connectToField": "b", "as": "t" } }]),
            "ticket_messages",
        ),
        (
            bson!([{ "$facet": { "a": [{ "$lookup": { "from": "people", "pipeline": [{ "$unionWith": "tickets" }], "as": "t" } }] } }]),
            "tickets",
        ),
        (bson!([{ "$unionWith": "system.profile" }]), "system.profile"),
        (bson!([{ "$merge": "tickets" }]), "tickets"),
        (bson!([{ "$out": "a_new_table" }]), "a_new_table"),
        (bson!([{ "$merge": { "into": { "db": "another_database", "coll": "orders" } } }]), "orders"),
    ] {
        for schema in [true, false] {
            let open = std::mem::replace(&mut site.app_token, token.to_owned());
            let api = crate::consts::InstanceApi { kind: K::Aggregate, schema };
            let said = site.ask("nobody", "orders", api, (None, Document::new(), stages.clone())).await;
            site.app_token = open;
            site.check(
                "a pipeline which goes to a table which is not open",
                said.status == 403 && said.message.contains("tableNotOpen") && said.message.contains(table),
                &format!("{stages} : {} {} {}", said.status, said.data, said.message),
            );
        }
    }
    let said = by_a_script(site, token, &tickets).await;
    site.check(
        "a table which is not open, for a script",
        said == (true, r#"[{"n":2}]"#.to_owned()),
        &format!("{said:?}"),
    );
    let left = of("tickets").count_documents(doc! {}).await.expect("counted");
    site.check("the tickets after it", left == 2, &left.to_string());

    // What is in a column of free data belongs to the column : who may write it writes it, and reads it.
    let meta = bson!({ "color": "blue", "parts": [{ "deep": 1 }] });
    let body = bson!({ "find": { "$and": [{ "_id": id(1) }] }, "updateData": { "meta": meta.clone() } });
    let said = asked(site, token, K::UpdateMany, (None, Document::new(), body)).await;
    site.check("free data which is written", said.status == 200, &format!("{} {}", said.status, said.message));
    let first = bson!([{ "$match": { "_id": id(1) } }, { "$project": { "_id": 0, "meta": 1 } }]);
    for (kind, body) in
        [(K::Query, bson!({ "find": { "meta.color": "blue" }, "select": "meta" })), (K::Aggregate, first)]
    {
        let said = asked(site, token, kind, (None, Document::new(), body)).await;
        let row = said.data.as_array().and_then(|rows| rows.first()).and_then(Bson::as_document);
        let shows = row.and_then(|row| row.get("meta")).map(am_value::json::to_string);
        let is_there = shows.as_deref() == Some(am_value::json::to_string(&meta).as_str());
        site.check(
            "free data which is read",
            is_there,
            &format!("{kind:?} {} {} {}", said.status, said.data, said.message),
        );
    }

    // Who may read and write everything joins and writes everything.
    let all_rights = site.app_token.clone();
    let copy = bson!([of_customer(doc! {}), { "$merge": { "into": "tickets", "whenMatched": "keepExisting" } }]);
    let said = asked(site, &all_rights, K::Aggregate, (None, Document::new(), copy)).await;
    let left = of("tickets").find(doc! { "customer.password": "pw" }).await.expect("read");
    let left = futures_util::TryStreamExt::try_collect::<Vec<_>>(left).await.expect("read").len();
    site.check(
        "a pipeline of who may do everything",
        said.status == 200 && left == 1,
        &format!("{left} {} {}", said.status, said.message),
    );
}

/// What `g.sys.db.aggregate` says to a migration script which is tried in the panel, with the token of the API user who is
/// chosen there : the rows, or the errors it throws.
async fn by_a_script(site: &Site, token: &str, stages: &Bson) -> (bool, String) {
    let req = doc! { "headers": { header::AUTHORIZATION_AM: token }, "params": { "apiPath": "shop" } };
    let sys = Sys::new(Arc::clone(&site.app), "MIGRATION_SCRIPT", "shop", &req);
    let asks = doc! { "instance": "db", "database": &site.database, "collection": "orders", "aggregateQuery": stages };
    match sys.call("db.aggregate", vec![Bson::Document(asks)], Arc::new(Runner)).await.outcome {
        Ok(rows) => (true, am_value::json::to_string(&rows)),
        Err(errors) => (false, am_value::json::to_string(&Bson::Array(errors))),
    }
}

/// What a pipeline starts with. A stage MongoDB takes in the first place only stays there. The ones which tell of the table
/// give none of its rows : what they give is there as it is, also a number with the name of a hidden column. The ones which
/// find the rows themselves give them without what is hidden.
async fn first_stages(site: &mut Site, token: &str) {
    let stored = crate::testing::mongodb_of_instances().await.database(&site.database).collection::<Document>("orders");
    let place = doc! { "type": "Point", "coordinates": [72.5, 23.0] };
    let more =
        doc! { "place": &place, "spot": [72.5, 23.0], "box": { "size": 5, "code": "hush" }, "note": "green tea" };
    stored.update_many(doc! {}, doc! { "$set": more }).await.expect("a place");
    let index = |keys: Document| mongodb::IndexModel::builder().keys(keys).build();
    stored.create_index(index(doc! { "place": "2dsphere" })).await.expect("an index");

    let name = format!("{}.orders", site.database);
    for (stages, wanted) in [
        // A migration script asks so what MongoDB calls its database.
        (bson!([{ "$collStats": { "count": {} } }, { "$project": { "ns": 1 } }]), format!(r#"[{{"ns":"{name}"}}]"#)),
        (bson!([{ "$collStats": { "count": {} } }, { "$project": { "count": 1 } }]), r#"[{"count":3}]"#.to_owned()),
        (
            bson!([{ "$collStats": { "count": {} } }, { "$project": { "_id": 0, "rows": "$count" } }]),
            r#"[{"rows":3}]"#.to_owned(),
        ),
        (
            bson!([{ "$indexStats": {} }, { "$sort": { "name": 1 } }, { "$project": { "name": 1 } }]),
            r#"[{"name":"_id_"},{"name":"place_2dsphere"}]"#.to_owned(),
        ),
    ] {
        let said = asked(site, token, K::Aggregate, (None, Document::new(), stages.clone())).await;
        let shows = am_value::json::to_string(&said.data);
        site.check(
            "a stage which tells of the table",
            said.status == 200 && shows == wanted,
            &format!("{stages} : {} {shows} {}", said.status, said.message),
        );
        let said = by_a_script(site, token, &stages).await;
        site.check(
            "a stage which tells of the table, for a script",
            said == (true, wanted),
            &format!("{stages} : {said:?}"),
        );
    }

    // The rows, without what is hidden of them : found by a place, chosen, in the order of a column. The ones of a place come by an
    // index nobody names, and a condition of the first stage goes on in another table.
    let near = |more: Document| {
        let mut near = doc! { "near": &place, "distanceField": "far" };
        near.extend(more);
        bson!({ "$geoNear": near })
    };
    let (one, two) = (site.id(1), site.id(2));
    for (stages, wanted) in [
        (bson!([near(doc! {})]), vec![1, 2, 3]),
        (bson!([near(doc! { "key": "place" }), { "$match": { "_id": &one } }]), vec![1]),
        (bson!([{ "$sort": "-_id" }, { "$limit": 2 }]), vec![2, 3]),
        (bson!([{ "$match": { "_id": { "$in": [&one, &two] } } }, { "$sort": { "_id": 1 } }, { "$skip": 1 }]), vec![2]),
        (bson!([{ "$match": { "customer_id": { "user_type": "CUSTOMER" } } }]), vec![1, 2, 3]),
        // A column with a hidden part, by its own name and by another one.
        (bson!([{ "$match": { "box": { "$ne": Bson::Null } } }, { "$set": { "tags": "$box" } }]), vec![1, 2, 3]),
    ] {
        let said = asked(site, token, K::Aggregate, (None, Document::new(), stages.clone())).await;
        let shows = am_value::json::to_string(&said.data);
        let is_hidden = !["open", "total", "hush", "spot"].iter().any(|hidden| shows.contains(hidden));
        site.check(
            "the rows of a first stage",
            site.ids(&said.data) == wanted && is_hidden,
            &format!("{stages} : {} {shows} {}", said.status, said.message),
        );
    }
    stored.create_index(index(doc! { "note": "text" })).await.expect("an index");
    let text = bson!([{ "$match": { "$text": { "$search": "green" } } }, { "$sort": { "_id": 1 } }]);
    let all_rights = site.app_token.clone();
    let said = asked(site, &all_rights, K::Aggregate, (None, Document::new(), text.clone())).await;
    site.check(
        "a search of text",
        site.ids(&said.data) == [1, 2, 3],
        &format!("{} {} {}", said.status, said.data, said.message),
    );

    stored.create_index(index(doc! { "spot": "2d" })).await.expect("an index");
    let unlisted = doc! { "$geoNear": { "near": &place, "distanceField": "far", "key": "corner" } };
    let corner = doc! { "corner": &place };
    stored.update_many(doc! {}, doc! { "$set": corner }).await.expect("a place");
    stored.create_index(index(doc! { "corner": "2dsphere" })).await.expect("an index");
    // Somebody asked for a hidden column : MongoDB keeps the question, with its value.
    for _ in 0..3 {
        stored.find(doc! { "status": "open", "total": { "$gt": 1 } }).await.expect("asked");
    }
    let hidden_place =
        doc! { "$geoNear": { "near": [72.5, 23.0], "distanceField": "far", "includeLocs": "tags", "key": "spot" } };
    for stages in [
        // The index of a text can have every column in it.
        text,
        // A condition, a place and the key of an index : asked before anything is left out of a row, or in spite of it.
        bson!([near(doc! { "query": { "status": { "$regex": "^o" } } })]),
        bson!([hidden_place]),
        // A field neither the schema nor the group knows.
        bson!([unlisted]),
        bson!([{ "$match": { "_id": &one } }, { "$project": { "tags": { "$meta": "indexKey" } } }]),
        bson!([{ "$match": { "customer_id": { "email": { "$regex": "^d" } } } }]),
        bson!([{ "$planCacheStats": {} }]),
        // And of a table which is read later.
        bson!([{ "$limit": 1 }, { "$lookup": { "from": "orders", "pipeline": [{ "$planCacheStats": {} }], "as": "rows" } }]),
    ] {
        let said = asked(site, token, K::Aggregate, (None, Document::new(), stages.clone())).await;
        site.check(
            "a first stage which would show what is hidden",
            said.status == 403,
            &format!("{stages} : {} {} {}", said.status, said.data, said.message),
        );
        let said = by_a_script(site, token, &stages).await;
        site.check(
            "a first stage which would show what is hidden to a script",
            !said.0 && said.1.contains("403"),
            &format!("{stages} : {said:?}"),
        );
    }
    // The one index of places which is left is the one of a hidden column : `$geoNear` goes by it without naming it.
    stored.drop_index("place_2dsphere").await.expect("dropped");
    stored.drop_index("corner_2dsphere").await.expect("dropped");
    let by_index = bson!([{ "$geoNear": { "near": [72.5, 23.0], "distanceField": "far" } }]);
    let said = asked(site, token, K::Aggregate, (None, Document::new(), by_index)).await;
    site.check(
        "a hidden place nobody names",
        said.status == 403,
        &format!("{} {} {}", said.status, said.data, said.message),
    );

    // Whoever may read all of the orders may ask them all of this, but no hidden column of the persons.
    let other = with_hidden_persons(site).await;
    for (find, status) in [
        (doc! { "customer_id": { "user_type": "CUSTOMER" }, "status": "open" }, 200),
        (doc! { "customer_id": { "email": { "$regex": "^d" } } }, 403),
        (doc! { "$or": [{ "status": "open" }, { "customer_id.password": "pw" }] }, 403),
    ] {
        let said =
            asked(site, &other, K::Aggregate, (None, Document::new(), bson!([{ "$match": find.clone() }]))).await;
        site.check(
            "a condition on another table in the first stage",
            said.status == status && (status != 200 || site.ids(&said.data) == [1, 2, 3]),
            &format!("{find} : {} {} {}", said.status, said.data, said.message),
        );
    }
    // Operators nobody writes down ask a column as well as the others, wherever a condition is. (An aggregation asks them of rows
    // which are without it.)
    let xor = doc! { "$_internalSchemaXor": [{ "status": { "$regex": "^o" } }] };
    let said = asked(site, token, K::Aggregate, (None, Document::new(), bson!([{ "$match": xor.clone() }]))).await;
    site.check(
        "an operator nobody writes down, in an aggregation",
        said.status == 200 && said.data == bson!([]),
        &format!("{} {} {}", said.status, said.data, said.message),
    );
    for kind in [K::Query, K::Count, K::GetAll] {
        let asks = doc! { "find": xor.clone() };
        let said = asked(site, token, kind, question(kind, &asks)).await;
        site.check(
            "an operator nobody writes down",
            said.status == 403,
            &format!("{kind:?} : {} {} {}", said.status, said.data, said.message),
        );
    }
    // A stage has one name : with two of them it is none of the stages it names.
    let two = bson!([{ "$collStats": { "count": {} }, "$project": { "customer_id": { "$objectToArray": "$$ROOT" } } }]);
    let said = asked(site, token, K::Aggregate, (None, Document::new(), two)).await;
    site.check(
        "a first stage with two names",
        said.status != 200 && !am_value::json::to_string(&said.data).contains("open"),
        &format!("{} {} {}", said.status, said.data, said.message),
    );
}

/// What a write answers of the rows it saved, changed or removed has no column which the group hides, also when something else
/// of the request went wrong.
async fn no_write_answers_a_hidden_column(site: &mut Site, token: &str) {
    let key = site.key();
    let (first, second, customer) = (site.id(61), site.id(62), site.id(1));
    let new = |id: &str| bson!({ key: id, "customer_id": &customer, "total": 5 });
    let body = |body: Bson| (None, Document::new(), body);
    let both = bson!({ key: { "$in": [&first, &second] } });
    let changes = bson!({ "find": both, "updateData": { "total": 7 }, "returnData": true });
    let removes = bson!({ "find": { key: &first }, "returnData": true });
    for (kind, more) in [
        (K::BulkInsert, body(bson!([new(&first), new(&second)]))),
        (K::UpdateById, (Some(61), Document::new(), bson!({ "total": 6 }))),
        (K::UpdateMany, body(changes)),
        (K::QueryDelete, body(removes)),
        (K::DeleteById, (Some(62), Document::new(), Bson::Undefined)),
    ] {
        let said = asked(site, token, kind, more).await;
        let answer = am_value::json::to_string(&said.data);
        let shows = |column: &str| answer.contains(&format!("\"{column}\""));
        site.check(
            "the answer of a write",
            said.status < 300 && shows("customer_id") && !shows("total") && !shows("status"),
            &format!("{kind:?} : {} {answer} {}", said.status, said.message),
        );
    }

    // The tickets of an order, which the group may not save : the order is saved by then, and comes with the error.
    let of = |name: &str| site.app.meta.database().collection::<Document>(name);
    let target = if site.is_mongo() { "collection" } else { "table" };
    let field = doc! {
        "__type": if site.is_mongo() { "objectId" } else { "number" }, "isVirtualField": true, target: site.table("tickets"),
        "s_columnVirtualLinker": key, "t_columnVirtualLinker": "user_id",
    };
    let orders = doc! { "user": site.account, "collectionName": site.table("orders") };
    of(collection::SCHEMAS)
        .update_one(orders, doc! { "$set": { "properties.tickets": field } })
        .await
        .expect("a field");
    let mut group =
        of(collection::GROUPS).find_one(doc! { "name": "some columns" }).await.expect("read").expect("the group");
    let columns = group.get_document_mut("fields").and_then(|fields| fields.get_document_mut("db"));
    let columns = columns.and_then(|databases| databases.get_document_mut(&site.database));
    let columns = columns.and_then(|tables| tables.get_document_mut(site.table("orders")));
    let id_of_ticket = format!("tickets.{key}");
    let listed = [("tickets", true, true), (id_of_ticket.as_str(), true, true), ("tickets.title", true, true)];
    columns.expect("the columns of the orders").extend(rules(&listed));
    let id = group.get_object_id("_id").expect("an id");
    of(collection::GROUPS).replace_one(doc! { "_id": id }, group).await.expect("the group");
    site.app.meta.cache().invalidate_all();
    let tickets = bson!([{ key: (site.id(70)), "title": "a ticket" }]);
    let save = bson!({ key: &first, "customer_id": &customer, "total": 5, "tickets": tickets.clone() });
    for (kind, more) in [
        (K::BulkInsert, body(save)),
        (K::UpdateById, (Some(61), Document::new(), bson!({ "total": 6, "tickets": tickets }))),
    ] {
        let said = asked(site, token, kind, more).await;
        let answer = am_value::json::to_string(&said.data);
        let shows = |column: &str| answer.contains(&format!("\"{column}\""));
        site.check(
            "the answer of a write which went wrong half way",
            said.status == 403 && shows("customer_id") && !shows("total") && !shows("status"),
            &format!("{kind:?} : {} {answer} {}", said.status, said.message),
        );
    }
}

macro_rules! on_each {
    ($($name:ident, $kind:literal, $variable:literal;)*) => {
        $(
            #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
            async fn $name() {
                let Some(mut site) = Site::open(stringify!($name), $kind, $variable).await else { return };
                let token = with_hidden_columns(&mut site).await;
                hidden_columns_can_not_be_guessed(&mut site, &token).await;
                no_write_answers_a_hidden_column(&mut site, &token).await;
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
