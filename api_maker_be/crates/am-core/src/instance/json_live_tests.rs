//! A column of free data (`EType.json`) in every kind of database : the table as the designer makes it for the schema, an
//! object and a list saved through the APIs of the schema, and read back as values in every way the APIs read, whatever type
//! the database keeps them in.
//!
//! The servers are the ones of [`super::row_owner_live_tests`].

use bson::{Bson, Document, bson, doc};

use super::row_owner_live_tests::{Said, Site, api};
use crate::app::collection;
use crate::consts::InstanceApiKind as K;
use crate::sites::generic::{Call, Operation, Origin};
use crate::sites::hooks::common;
use crate::sites::models::Model;

/// The row of an answer of rows which has an id, and what its column of free data holds.
fn meta_of(site: &Site, said: &Said, id: u8) -> Option<Bson> {
    let rows: Vec<&Document> = match &said.data {
        Bson::Array(rows) => rows.iter().filter_map(Bson::as_document).collect(),
        Bson::Document(row) => vec![row],
        _ => Vec::new(),
    };
    let row = rows.into_iter().find(|row| site.ids(&Bson::Document((*row).clone())) == [id])?;
    row.get("meta").cloned()
}

/// The table `notes`, made as the table designer makes a table which follows its schema, with its schema.
async fn notes(site: &Site) {
    let key = site.key();
    let id = if site.is_mongo() { "objectId" } else { "number" };
    let properties = doc! {
        key: { "__type": id, "isPrimaryKey": true },
        "title": "string",
        "meta": { "__type": "json" },
    };
    let kind = am_ddl::Kind::of(site.kind).expect("a kind of database");
    if kind.is_sql() {
        let columns: Vec<Document> =
            properties.iter().filter_map(|(name, property)| am_ddl::sync::column_for(kind, name, property)).collect();
        let name = site.table("notes");
        let made = am_ddl::table(kind, &doc! { "name": name.rsplit('.').next().expect("a name"), "columns": columns });
        assert!(!am_ddl::has_errors(&made.issues), "{} : {:?}", site.kind, made.issues);
        for statement in &made.statements {
            site.ran(&site.instance, statement)
                .await
                .unwrap_or_else(|thrown| panic!("{} : {statement} : {thrown:?}", site.kind));
        }
    }
    // Saved as the panel saves it, with every check of a schema.
    let code = am_value::json::to_string(&Bson::Document(doc! { "name": "db_notes", "schema": properties }));
    let mut save = Call::new(Model::Schemas, Operation::Create);
    save.body = Bson::Document(doc! {
        "guid": crate::sites::new_guid(), "user": site.account.to_hex(), "active": true, "instanceName": "db",
        "databaseName": &site.database, "collectionName": site.table("notes"),
        "propertiesCode": format!("module.exports = {code};"),
    });
    save.origin = Origin::Internal;
    let saved = common::internal(&site.app, save).await.unwrap_or_else(|thrown| panic!("{} : {thrown:?}", site.kind));
    let calculated =
        saved.as_document().and_then(|saved| saved.get_document("calculated").ok()).expect("what it was read into");
    assert_eq!(
        calculated.get_array("jsonColumns").ok(),
        Some(&vec![Bson::from("meta")]),
        "{} : {calculated}",
        site.kind
    );
}

async fn free_data(site: &mut Site) {
    notes(site).await;
    let key = site.key();
    let object = bson!({ "color": "red", "sizes": [1, 2.5, "XL"], "deep": { "a.b": Bson::Null, "ok": true } });
    let list = bson!([{ "at": "2026-12-24" }, "two", 3]);
    let row = |site: &Site, id: u8, meta: Bson| bson!({ key: site.id(id), "title": "a note", "meta": meta });
    let save = |body: Bson| (None, Document::new(), body);

    // One, several, and as a form sends it : the text of its JSON.
    let said = site.ask("nobody", "notes", api(K::BulkInsert), save(row(site, 1, object.clone()))).await;
    site.check(
        "save an object",
        said.status == 201 && meta_of(site, &said, 1) == Some(object.clone()),
        &format!("{} {} {}", said.status, said.data, said.message),
    );
    let many =
        bson!([row(site, 2, list.clone()), row(site, 3, Bson::from(r#"{"from":"a form"}"#)), row(site, 4, Bson::Null)]);
    let said = site.ask("nobody", "notes", api(K::BulkInsert), save(many)).await;
    let form = bson!({ "from": "a form" });
    site.check(
        "save a list",
        said.status == 201
            && meta_of(site, &said, 2) == Some(list.clone())
            && meta_of(site, &said, 3) == Some(form.clone()),
        &format!("{} {} {}", said.status, said.data, said.message),
    );
    // What is neither is refused with the name of the column, and nothing of it is written.
    for (id, meta) in [(8, bson!("plain words")), (9, bson!(5)), (10, bson!("7"))] {
        let said = site.ask("nobody", "notes", api(K::BulkInsert), save(row(site, id, meta.clone()))).await;
        site.check(
            "save a plain value",
            said.status == 400 && said.message.contains("'meta' holds free data"),
            &format!("{meta} {} {} {}", said.status, said.data, said.message),
        );
    }

    // Read in every way.
    let query = || (None, Document::new(), bson!({ "find": {}, "sort": { key: 1 } }));
    for (kind, more) in [
        (K::GetAll, (None, Document::new(), Bson::Undefined)),
        (K::GetAllStream, (None, Document::new(), Bson::Undefined)),
        (K::Query, query()),
        (K::QueryStream, query()),
    ] {
        // Twice : the second answer may be a kept one.
        for _ in 0..2 {
            let said = site.ask("nobody", "notes", api(kind), more.clone()).await;
            let read = [1, 2, 3, 4].map(|id| meta_of(site, &said, id));
            let wanted = [Some(object.clone()), Some(list.clone()), Some(form.clone()), Some(Bson::Null)];
            site.check("read", read == wanted, &format!("{kind:?} {} {} {}", said.status, said.data, said.message));
        }
    }
    let said = site.ask("nobody", "notes", api(K::GetById), (Some(2), Document::new(), Bson::Undefined)).await;
    site.check(
        "read one",
        meta_of(site, &said, 2) == Some(list.clone()),
        &format!("{} {} {}", said.status, said.data, said.message),
    );

    // Changed : an object becomes a list, by its id and by a query.
    let said =
        site.ask("nobody", "notes", api(K::UpdateById), (Some(1), Document::new(), bson!({ "meta": ["new"] }))).await;
    site.check(
        "change one",
        said.status == 200 && meta_of(site, &said, 1) == Some(bson!(["new"])),
        &format!("{} {} {}", said.status, said.data, said.message),
    );
    let find = bson!({ "$and": [{ key: site.id(2) }] });
    let said = site
        .ask(
            "nobody",
            "notes",
            api(K::UpdateMany),
            save(bson!({ "find": find, "updateData": { "meta": object.clone() } })),
        )
        .await;
    let read = site.ask("nobody", "notes", api(K::GetById), (Some(2), Document::new(), Bson::Undefined)).await;
    site.check(
        "change many",
        said.status == 200 && meta_of(site, &read, 2) == Some(object.clone()),
        &format!("{} {} {}", said.status, read.data, said.message),
    );

    if site.is_mongo() {
        // What is in it can be asked for : the schema says nothing of it.
        for (find, wanted) in [
            (bson!({ "meta.color": "red" }), vec![2]),
            (bson!({ "meta.deep.ok": true }), vec![2]),
            (bson!({ "meta": ["new"] }), vec![1]),
            (bson!({ "$or": [{ "meta.from": "a form" }, { "meta.sizes": 2.5 }] }), vec![2, 3]),
            (bson!({ "meta.none": { "$exists": true } }), vec![]),
        ] {
            let said = site.ask("nobody", "notes", api(K::Query), save(bson!({ "find": find.clone() }))).await;
            site.check(
                "ask for what is in it",
                site.ids(&said.data) == wanted,
                &format!("{find} {} {} {}", said.status, said.data, said.message),
            );
        }
        let said = site.ask("nobody", "notes", api(K::Query), save(bson!({ "find": { "metal.color": "red" } }))).await;
        site.check("a column which is not there", said.status == 400, &format!("{} {}", said.status, said.message));
    } else if site.kind == "MARIA_DB" {
        // The database keeps a text there, and only the text of JSON.
        let statement = format!("INSERT INTO {} (id, meta) VALUES (70, 'no json')", site.table("notes"));
        let refused = site.ran(&site.instance, &statement).await.is_err();
        site.check("a text which is no JSON", refused, "written");
    }
}

/// Rows of one save which hold a value in a column and rows which hold none : each comes back as it was sent, whatever type
/// the driver gives a `null`.
async fn nulls_in_a_list(site: &mut Site) {
    let name = site.table("amounts");
    let statement = match site.kind {
        "POSTGRE_SQL_DB" => format!(
            "CREATE TABLE {name} (id int PRIMARY KEY, title varchar(60), big bigint, amount numeric(18,6), ratio double precision, done int)"
        ),
        _ => format!(
            "CREATE TABLE {name} (id int PRIMARY KEY, title varchar(60), big bigint, amount decimal(18,6), ratio double, done int)"
        ),
    };
    site.ran(&site.instance, &statement)
        .await
        .unwrap_or_else(|thrown| panic!("{} : {statement} : {thrown:?}", site.kind));
    let schema = doc! {
        "user": site.account, "active": true, "instanceName": "db", "databaseName": &site.database, "collectionName": &name,
        "calculated": { "primaryKey": "id" },
        "properties": {
            "id": { "__type": "number", "isPrimaryKey": true },
            "title": "string", "big": "number", "amount": "number", "ratio": "number", "done": "number",
        },
    };
    site.store(collection::SCHEMAS, vec![schema]).await;
    let none = |id: i32| bson!({ "id": id, "title": Bson::Null, "big": Bson::Null, "amount": Bson::Null, "ratio": Bson::Null, "done": Bson::Null });
    let full = |id: i32| bson!({ "id": id, "title": "a lamp", "big": 9_007_199_254_740_991_i64, "amount": 1_234_567.891_234, "ratio": 123_456_789.123, "done": 1 });
    let of_a_row = |said: &Said, id: i32| -> Option<String> {
        let rows: Vec<&Document> = said.data.as_array().into_iter().flatten().filter_map(Bson::as_document).collect();
        let row = rows
            .into_iter()
            .find(|row| row.get("id").is_some_and(|known| am_value::js::value::to_text(known).parse() == Ok(id)))?;
        let values = ["title", "big", "amount", "ratio", "done"]
            .map(|name| am_value::js::value::to_text(row.get(name).unwrap_or(&Bson::Null)));
        Some(values.join(" "))
    };
    // The first row decides nothing for the others.
    for (at, rows) in
        [bson!([full(1)]), bson!([none(2), full(3)]), bson!([full(4), none(5), full(6)])].into_iter().enumerate()
    {
        let said = site.ask("nobody", "amounts", api(K::BulkInsert), (None, Document::new(), rows)).await;
        site.check(
            "save a list with nulls",
            said.status == 201,
            &format!("{at} : {} {} {}", said.status, said.data, said.message),
        );
    }
    let said = site
        .ask("nobody", "amounts", api(K::Query), (None, Document::new(), bson!({ "find": {}, "sort": { "id": 1 } })))
        .await;
    for id in 1..=6 {
        let whole = "a lamp 9007199254740991 1234567.891234 123456789.123 1";
        let wanted = if matches!(id, 2 | 5) { "null null null null null" } else { whole };
        let read = of_a_row(&said, id);
        site.check("a row of a list with nulls", read.as_deref() == Some(wanted), &format!("{id} : {read:?}"));
    }
    // A number is found by itself, in a column of decimals and in one of floats, and by no number beside it.
    for (find, wanted) in [
        (bson!({ "amount": 1_234_567.891_234 }), 4),
        (bson!({ "ratio": 123_456_789.123 }), 4),
        (bson!({ "amount": { "$gt": 1_234_567.891_233, "$lt": 1_234_567.891_235 } }), 4),
        (bson!({ "amount": 1_234_567.891_235 }), 0),
        (bson!({ "ratio": { "$gt": 123_456_789.123 } }), 0),
    ] {
        let said = site
            .ask("nobody", "amounts", api(K::Query), (None, Document::new(), bson!({ "find": find.clone() })))
            .await;
        let count = said.data.as_array().map_or(0, Vec::len);
        site.check("rows by a number", count == wanted, &format!("{find} {count} {}", said.message));
    }
}

macro_rules! on_each {
    ($($name:ident, $run:ident, $kind:literal, $variable:literal;)*) => {
        $(
            #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
            async fn $name() {
                let Some(mut site) = Box::pin(Site::open(stringify!($name), $kind, $variable)).await else { return };
                Box::pin($run(&mut site)).await;
                let wrong = std::mem::take(&mut site.wrong);
                site.close().await;
                assert!(wrong.is_empty(), "{} wrong :\n{}\n", wrong.len(), wrong.join("\n"));
            }
        )*
    };
}

on_each! {
    free_data_mongo, free_data, "MONGO_DB", "AM_TEST_MONGODB";
    free_data_mysql, free_data, "MYSQL_DB", "AM_TEST_MYSQL";
    free_data_percona, free_data, "MYSQL_DB", "AM_TEST_PERCONA";
    free_data_tidb, free_data, "MYSQL_DB", "AM_TEST_TIDB";
    free_data_maria, free_data, "MARIA_DB", "AM_TEST_MARIADB";
    free_data_pg, free_data, "POSTGRE_SQL_DB", "AM_TEST_POSTGRESQL";
    nulls_in_a_list_mysql, nulls_in_a_list, "MYSQL_DB", "AM_TEST_MYSQL";
    nulls_in_a_list_percona, nulls_in_a_list, "MYSQL_DB", "AM_TEST_PERCONA";
    nulls_in_a_list_tidb, nulls_in_a_list, "MYSQL_DB", "AM_TEST_TIDB";
    nulls_in_a_list_maria, nulls_in_a_list, "MARIA_DB", "AM_TEST_MARIADB";
    nulls_in_a_list_pg, nulls_in_a_list, "POSTGRE_SQL_DB", "AM_TEST_POSTGRESQL";
}
