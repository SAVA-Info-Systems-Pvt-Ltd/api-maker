//! The columns the server of a table writes (`serverWrites`), on every kind of database : whatever a person sends for them, a
//! new row holds the values of the settings, and a change leaves them as they are. The person who reaches every row
//! (`rowOwner.everybody`) writes them.
//!
//! The servers are the ones of [`super::row_owner_live_tests`].

use bson::{Bson, Document, bson, doc};

use super::row_owner_live_tests::{Said, Site, api};
use crate::app::collection;
use crate::consts::{InstanceApi, InstanceApiKind as K};

const fn gen_api(kind: K) -> InstanceApi {
    InstanceApi { kind, schema: false }
}

/// The orders of the persons, with the state and the day the server writes. A row has to have both.
async fn settings(site: &Site) {
    let day = match site.kind {
        "MONGO_DB" => "",
        "POSTGRE_SQL_DB" => "TIMESTAMP",
        _ => "DATETIME",
    };
    if !day.is_empty() {
        let [orders, made_at] = ["orders", "made_at"].map(|name| site.quoted(name));
        site.run(&site.instance, &format!("ALTER TABLE {orders} ADD COLUMN {made_at} {day}")).await;
    }
    let kept = site.app.meta.database();
    let changed = doc! { "$set": {
        "properties.status.validations": { "required": true },
        "properties.made_at": { "__type": "date", "validations": { "required": true } },
    } };
    let of_orders = doc! { "user": site.account, "collectionName": site.table("orders") };
    kept.collection::<Document>(collection::SCHEMAS).update_one(of_orders.clone(), changed).await.expect("the schema");
    let says = doc! { "$set": { "serverWrites": { "status": "NEW", "made_at": "NOW" } } };
    let settings = kept.collection::<Document>(collection::INSTANCE_API_SETTINGS);
    settings.update_one(of_orders, says).await.expect("the settings");
    for name in [collection::SCHEMAS, collection::INSTANCE_API_SETTINGS] {
        site.app.meta.cache().invalidate(name);
    }
}

fn shown(said: &Said) -> String {
    format!("{} {} {}", said.status, said.data, said.message)
}

/// The state of an order, and whether its day is the one of this test.
async fn order(site: &Site, id: u8) -> (Option<String>, bool) {
    let day = site.held("orders", id, "made_at").await.unwrap_or_default();
    let now = bson::DateTime::now().try_to_rfc3339_string().unwrap_or_default();
    (site.held("orders", id, "status").await, day.get(..8) == now.get(..8) && !day.is_empty())
}

async fn new_rows(site: &mut Site) {
    let row = |id: u8, more: Document, site: &Site| {
        let mut row = doc! { site.key(): site.id(id), "total": 1 };
        row.extend(more);
        Bson::Document(row)
    };
    let forged = || doc! { "status": "paid", "made_at": "2001-02-03T04:05:06.000Z" };
    let save = |body: Bson| (None, Document::new(), body);
    let mut id = 10;
    for (what, kind) in
        [("save", api(K::BulkInsert)), ("master save", api(K::MasterSave)), ("gen save", gen_api(K::BulkInsert))]
    {
        // One which says what it is worth, one which leaves out what a row has to have, and both in a list.
        let single = [row(id, forged(), site), row(id + 1, doc! {}, site)];
        let mut bodies: Vec<Bson> = single.to_vec();
        if kind.kind == K::BulkInsert {
            bodies.push(bson!([row(id + 2, forged(), site), row(id + 3, doc! {}, site)]));
        }
        for body in bodies {
            let said = site.ask("diya", "orders", kind, save(body)).await;
            site.check(what, said.status < 300, &shown(&said));
        }
        let last = if kind.kind == K::BulkInsert { id + 3 } else { id + 1 };
        for made in id..=last {
            let held = order(site, made).await;
            site.check(what, held == (Some("NEW".to_owned()), true), &format!("row {made} : {held:?}"));
        }
        id += 4;
    }
}

async fn changes(site: &mut Site) {
    let body = |id: u8, body: Bson| (Some(id), Document::new(), body);
    let forged = || bson!({ "status": "paid", "total": 50 });
    // (Of the start : "open", 5.)
    let before = site.held("orders", 1, "status").await;
    site.check("the row of the start", before.as_deref() == Some("open"), &format!("{before:?}"));
    for (what, kind) in [("update", api(K::UpdateById)), ("gen update", gen_api(K::UpdateById))] {
        let said = site.ask("diya", "orders", kind, body(1, forged())).await;
        let held = (site.held("orders", 1, "status").await, site.held("orders", 1, "total").await);
        site.check(
            what,
            said.status == 200 && held == (before.clone(), Some("50".to_owned())),
            &format!("{held:?} {}", shown(&said)),
        );
        // Nothing else to change : said, not done in silence.
        let said = site.ask("diya", "orders", kind, body(1, bson!({ "status": "paid" }))).await;
        site.check(what, said.status == 403 && said.message.contains("written by the server"), &shown(&said));
        // Another spelling is the same column for most databases.
        for spelling in ["STATUS", "Status", "\u{17f}tatus", "\u{ff53}tatus", "status "] {
            let said = site.ask("diya", "orders", kind, body(1, bson!({ spelling: "paid", "total": 51 }))).await;
            let held = site.held("orders", 1, "status").await;
            site.check(what, held == before, &format!("{spelling} : {held:?} {}", shown(&said)));
        }
    }
    let find = || bson!({ "total": { "$gt": 0 } });
    for (what, kind) in [("update many", api(K::UpdateMany)), ("gen update many", gen_api(K::UpdateMany))] {
        let said =
            site.ask("diya", "orders", kind, (None, doc! {}, bson!({ "find": find(), "updateData": forged() }))).await;
        let held = (site.held("orders", 1, "status").await, site.held("orders", 2, "total").await);
        site.check(
            what,
            said.status == 200 && held == (before.clone(), Some("50".to_owned())),
            &format!("{held:?} {}", shown(&said)),
        );
    }
    let saved = bson!({ site.key(): site.id(2), "status": "paid", "total": 7 });
    let said = site.ask("diya", "orders", api(K::MasterSave), (None, doc! {}, saved)).await;
    let held = (site.held("orders", 2, "status").await, site.held("orders", 2, "total").await);
    site.check(
        "master save of a row which is there",
        held == (before.clone(), Some("7".to_owned())),
        &format!("{held:?} {}", shown(&said)),
    );
    // The one who reaches every row decides the state.
    let said = site.ask("root", "orders", api(K::UpdateById), body(1, bson!({ "status": "paid" }))).await;
    let held = site.held("orders", 1, "status").await;
    site.check("the person who may", held.as_deref() == Some("paid"), &format!("{held:?} {}", shown(&said)));
}

/// What only MongoDB has : a whole document in the place of another, operators, lists, an update which inserts.
async fn documents(site: &mut Site) {
    let body = |id: u8, query: Document, body: Bson| (Some(id), query, body);
    for of in [api, gen_api as fn(K) -> InstanceApi] {
        let before = site.held("orders", 2, "status").await;
        for (what, kind, more) in [
            ("replace", K::ReplaceById, body(2, doc! {}, bson!({ "status": "paid", "total": 1 }))),
            ("$unset", K::UpdateById, body(2, doc! {}, bson!({ "$unset": { "status": 1 } }))),
            ("$rename", K::UpdateById, body(2, doc! {}, bson!({ "$rename": { "note": "status" } }))),
            ("a pipeline", K::UpdateById, body(2, doc! {}, bson!([{ "$set": { "status": "paid" } }]))),
            ("an upsert", K::UpdateById, body(30, doc! { "upsert": "true" }, bson!({ "total": 1 }))),
            (
                "an operation",
                K::ArrayOperations,
                (
                    None,
                    doc! {},
                    bson!({ "find": {}, "operations": [{ "operation": "push", "path": "status", "dataToPush": ["x"] }] }),
                ),
            ),
        ] {
            let said = site.ask("diya", "orders", of(kind), more).await;
            let held = site.held("orders", 2, "status").await;
            site.check(what, said.status == 403 && held == before, &format!("{held:?} {}", shown(&said)));
        }
        let both = bson!({ "$set": { "status": "paid", "total": 9 } });
        let said = site.ask("diya", "orders", of(K::UpdateById), body(2, doc! {}, both)).await;
        let held = (site.held("orders", 2, "status").await, site.held("orders", 2, "total").await);
        site.check("$set", said.status < 500 && held.0 == before, &format!("{held:?} {}", shown(&said)));
    }
}

async fn on(name: &str, kind: &'static str, variable: &str) {
    let Some(mut site) = Box::pin(Site::open(name, kind, variable)).await else { return };
    Box::pin(settings(&site)).await;
    Box::pin(changes(&mut site)).await;
    Box::pin(new_rows(&mut site)).await;
    if site.is_mongo() {
        Box::pin(documents(&mut site)).await;
    }
    let wrong = std::mem::take(&mut site.wrong);
    site.close().await;
    assert!(wrong.is_empty(), "{} wrong :\n{}", wrong.len(), wrong.join("\n"));
}

macro_rules! on_each {
    ($($test:ident $kind:literal $variable:literal),* $(,)?) => {
        $(#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
        async fn $test() {
            on(stringify!($test), $kind, $variable).await;
        })*
    };
}

on_each! {
    server_writes_mongo "MONGO_DB" "AM_TEST_MONGODB",
    server_writes_mysql "MYSQL_DB" "AM_TEST_MYSQL",
    server_writes_percona "MYSQL_DB" "AM_TEST_PERCONA",
    server_writes_tidb "MYSQL_DB" "AM_TEST_TIDB",
    server_writes_maria "MARIA_DB" "AM_TEST_MARIADB",
    server_writes_pg "POSTGRE_SQL_DB" "AM_TEST_POSTGRESQL",
}
