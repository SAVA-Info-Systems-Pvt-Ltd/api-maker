//! The users which were read for the tokens of an account ([`crate::db_tokens`]) are read again once a write reaches the table
//! they were read from, however it gets there : through a view, by a trigger, with a row it refers to, by a stage of an
//! aggregation, by a statement somebody wrote, by an endpoint of Supabase.
//!
//! The tests need what the ones of [`super::kept_follow_tests`] need.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use bson::oid::ObjectId;
use bson::{Document, bson, doc};

use super::kept_deep_tests::{Keeping, Shop, plain};
use super::kept_follow_tests::on_every_server;
use crate::app::{App, collection};
use crate::consts::InstanceApiKind as K;
use crate::db_tokens;
use crate::system::SystemApi;

/// Tables of an instance users of tokens are read from, each by a provider of its own.
pub(crate) struct Sources<'a> {
    app: &'a Arc<App>,
    keys: Vec<(String, db_tokens::Key)>,
}

impl<'a> Sources<'a> {
    pub(crate) async fn of(
        app: &'a Arc<App>,
        account: ObjectId,
        instance: &str,
        database: &str,
        tables: &[&str],
    ) -> Self {
        let providers = tables.iter().map(|table| {
            doc! {
                "user": account, "name": *table, "generatorType": "DB_TOKEN_GENERATOR", "instance": instance,
                "database": database, "collection": *table,
            }
        });
        let stored = app.meta.database().collection::<Document>(collection::AUTH_PROVIDERS);
        stored.insert_many(providers).await.expect("stored");
        app.meta.cache().invalidate(collection::AUTH_PROVIDERS);
        let keys = tables.iter().map(|named| {
            let table = db_tokens::table_key(&account.to_hex(), instance, named).expect("a table");
            ((*named).to_owned(), db_tokens::Key { table, lookup: format!("a user of {named}") })
        });
        Self { app, keys: keys.collect() }
    }

    /// The users of each table are read, and kept.
    pub(crate) async fn read(&self) {
        for (_, key) in &self.keys {
            let users = self.app.db_tokens.users(Some(key.clone()), async || Ok(Vec::new())).await;
            users.expect("the users of the token");
        }
        assert_eq!(self.gone().await, [""; 0], "all of them are kept");
    }

    /// Waits until it is known what goes with a write of a table which has to do with none of them. (The first write of a
    /// database finds out how its tables hang together : everything is read again meanwhile.)
    pub(crate) async fn settle(&self, write: impl AsyncFn()) {
        for _ in 0..200 {
            self.read().await;
            write().await;
            if self.gone().await.is_empty() {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        panic!("a write of another table is taken for one of theirs");
    }

    /// The tables whose users are read again when somebody asks.
    pub(crate) async fn gone(&self) -> Vec<&str> {
        let mut gone = Vec::new();
        for (table, key) in &self.keys {
            let is_read = Arc::new(AtomicBool::new(false));
            let noted = Arc::clone(&is_read);
            let read = || async move {
                noted.store(true, Ordering::Relaxed);
                Ok(Vec::new())
            };
            self.app.db_tokens.users(Some(key.clone()), read).await.expect("the users of the token");
            if is_read.load(Ordering::Relaxed) {
                gone.push(table.as_str());
            }
        }
        gone
    }
}

/// Users are read from a view, from a table a trigger writes and from one which is written by a trigger of that one : an API
/// and a statement somebody wrote reach them all, and what has to do with none reaches none. It is the same when no answer is
/// kept of any table.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_the_users_of_tokens_are_read_again_once_a_write_reaches_their_table() {
    on_every_server("sources", async |place| {
        let kind = place.server.kind;
        let all = ["short_orders", "changes", "totals"];
        let (app, account) = (&place.shop.app, place.shop.account);
        let sources = Sources::of(app, account, "sql", &place.server.database, &all).await;
        let mut wrong = Vec::new();
        for keeps_answers in [true, false] {
            let settings = place.shop.app.meta.database().collection::<Document>(collection::INSTANCE_API_SETTINGS);
            let keeping = doc! { "$set": { "enableCaching": keeps_answers } };
            settings.update_many(doc! { "user": place.shop.account }, keeping).await.expect("the settings");
            place.shop.app.meta.cache().invalidate(collection::INSTANCE_API_SETTINGS);
            let write = async || drop(place.call("notes", plain(K::UpdateById), bson!({ "name": "new" })).await);
            sources.settle(write).await;
            let writes: [(&str, bool, &[&str]); 6] = [
                ("orders", true, &all),
                ("orders", false, &all),
                ("customers", true, &all),
                ("customers", false, &all),
                ("notes", true, &[]),
                ("notes", false, &[]),
            ];
            for (table, by_api, wanted) in writes {
                sources.read().await;
                // (Whoever removes a customer removes its orders.)
                match (table, by_api) {
                    ("customers", true) => drop(place.call(table, plain(K::DeleteById), bson::Bson::Undefined).await),
                    ("customers", false) => drop(place.execute("DELETE FROM customers WHERE id = 1").await),
                    (_, true) => drop(place.call(table, plain(K::UpdateById), bson!({ "name": "new" })).await),
                    (_, false) => {
                        drop(place.execute(&format!("UPDATE {table} SET name = 'new' WHERE id = 1")).await);
                    }
                }
                let gone = sources.gone().await;
                if gone != wanted {
                    wrong.push(format!(
                        "{kind} : {table} written by an API : {by_api}, answers are kept : {keeps_answers} : {gone:?}"
                    ));
                }
                place.fill().await;
            }
        }
        place.close().await;
        wrong
    })
    .await;
}

/// The stages of MongoDB which write, a view and a command somebody wrote.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_users_of_tokens_are_read_again_once_a_stage_or_a_command_writes_their_collection() {
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Some(shop) = Shop::open_with("kept_sources", Keeping::EachTable, &[]).await else { return };
    let database = shop.rows.name().to_owned();
    // (The people are a view of the cities.)
    let names = vec![doc! { "$project": { "name": 1 } }];
    shop.rows.create_collection("people").view_on("cities").pipeline(names).await.expect("a view");
    let open = doc! {
        "user": shop.account, "apiId": SystemApi::ExecutePlainQuery.id(), "active": true, "apiAccessType": "IS_PUBLIC",
    };
    shop.store(collection::SYSTEM_API_SETTINGS, vec![open]).await;
    let sources = Sources::of(&shop.app, shop.account, "mongo", &database, &["customers", "countries", "people"]).await;

    let merge = |into: &str| bson!({ "$merge": { "into": into } });
    let one = || bson!({ "$project": { "name": "new" } });
    let rename = |table: &str| {
        doc! { "update": table, "updates": [{ "q": { "_id": 1 }, "u": { "$set": { "name": "new" } } }] }
    };
    let aggregate = |stages: bson::Bson| doc! { "aggregate": "notes", "pipeline": stages, "cursor": {} };
    let stages: [(bson::Bson, &[&str]); 5] = [
        (bson!([one(), merge("customers")]), &["customers"]),
        (bson!([one(), { "$out": "countries" }]), &["countries"]),
        (bson!([one(), merge("cities")]), &["people"]),
        (bson!([one(), { "$out": "orders" }]), &[]),
        (bson!([one()]), &[]),
    ];
    let write = async || shop.write("notes", plain(K::UpdateById)).await;
    sources.settle(write).await;
    let mut wrong = Vec::new();
    for (stages, wanted) in &stages {
        for by_api in [true, false] {
            sources.read().await;
            if by_api {
                shop.call("notes", plain(K::Aggregate), Document::new(), stages.clone()).await;
            } else {
                let body = bson!({ "instance": "mongo", "database": &database, "query": aggregate(stages.clone()) });
                drop(shop.ask_system(SystemApi::ExecutePlainQuery, body).await);
            }
            let gone = sources.gone().await;
            if gone != *wanted {
                wrong.push(format!("{stages}, by an API : {by_api} : {gone:?}"));
            }
            for table in ["customers", "countries", "cities", "orders"] {
                shop.fill(table).await;
            }
        }
    }
    let commands: [(&str, &[&str]); 4] =
        [("customers", &["customers"]), ("countries", &["countries"]), ("cities", &["people"]), ("notes", &[])];
    for (table, wanted) in commands {
        sources.read().await;
        let body = bson!({ "instance": "mongo", "database": &database, "query": rename(table) });
        drop(shop.ask_system(SystemApi::ExecutePlainQuery, body).await);
        let gone = sources.gone().await;
        if gone != wanted {
            wrong.push(format!("a command renames in {table} : {gone:?}"));
        }
        shop.fill(table).await;
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    shop.close().await;
}
