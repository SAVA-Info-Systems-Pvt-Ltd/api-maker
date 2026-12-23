//! Kept answers which hold rows of other tables ([`crate::cache`]) : the rows `deep` brings, the ones a search by a column
//! of another table goes by, and the ones the stages of an aggregation read. Whoever writes one of these tables, by
//! whichever API, what is answered next is what the database holds by then.
//!
//! The tests need a MongoDB for the tables (`AM_TEST_MONGODB`) and a Redis (`AM_TEST_REDIS`) : else they do nothing.
//!
//! ```sh
//! AM_TEST_MONGODB='mongodb://127.0.0.1:27117/am_core_test?replicaSet=rs0' AM_TEST_REDIS=127.0.0.1:6391 \
//! CARGO_PROFILE_DEV_CODEGEN_BACKEND=llvm cargo test -p am-core --lib instance::kept_deep_tests
//! ```

use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use bson::oid::ObjectId;
use bson::{Bson, Document, bson, doc};
use futures_util::future::join_all;
use mongodb::options::{DatabaseOptions, WriteConcern};

use crate::app::{App, collection};
use crate::cache::{Kept, Looked, Making};
use crate::consts::{InstanceApi, InstanceApiKind as K, path, text};
use crate::request::{ApiRequest, Internals};
use crate::system::SystemApi;

/// The tables of the shop : an order refers to its customer, a customer to its city, a city to its country. The orders of
/// a customer are a virtual field of it. Nothing refers to a note.
const TABLES: [&str; 5] = ["countries", "cities", "customers", "orders", "notes"];

/// The column of a table which refers to another one, and that one.
fn refers_to(table: &str) -> Option<(&'static str, &'static str)> {
    match table {
        "cities" => Some(("country_id", "countries")),
        "customers" => Some(("city_id", "cities")),
        "orders" => Some(("customer_id", "customers")),
        _ => None,
    }
}

/// The rows of a table at first. The row 1 is the `first` of each, and something refers to a row 9 which nobody has yet.
fn rows_of(table: &str) -> Vec<Document> {
    let ids: &[i32] = match table {
        "countries" | "notes" => return vec![doc! { "_id": 1, "name": "first", "tags": [] }],
        "cities" => &[1, 9],
        "customers" => &[1, 2, 9],
        _ => &[1, 2, 3, 9],
    };
    let (column, _) = refers_to(table).expect("a table which refers to another one");
    let names = ["first", "second", "third", "fourth"];
    let rows = ids.iter().zip(1..).zip(names);
    rows.map(|((to, id), name)| doc! { "_id": id, "name": name, "tags": [], column: *to }).collect()
}

/// The schema of a table, as the panel keeps it.
fn schema_of(table: &str) -> Document {
    let mut properties = doc! {
        "_id": { "__type": "number", "isPrimaryKey": true }, "name": { "__type": "string" },
        "tags": [{ "__type": "string" }],
    };
    if let Some((column, other)) = refers_to(table) {
        properties.insert(column, doc! { "__type": "number", "collection": other });
    }
    if table == "customers" {
        let orders = doc! {
            "__type": "number", "isVirtualField": true, "collection": "orders", "s_columnVirtualLinker": "_id",
            "t_columnVirtualLinker": "customer_id",
        };
        properties.insert("orders", orders);
    }
    properties
}

/// Whose answers are kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Keeping {
    /// Every table by its own settings.
    EachTable,
    /// The tables which are asked, and not the ones they refer to.
    OnlyThe(&'static str),
    /// The whole database by its settings.
    TheDatabase,
}

/// A question whose answer holds rows of other tables, or was looked for by them.
#[derive(Debug)]
struct Question {
    says: &'static str,
    table: &'static str,
    api: InstanceApi,
    /// What the address asks for.
    query: Document,
    body: Bson,
    /// The other tables.
    of: &'static [&'static str],
}

pub(crate) const fn schema(kind: K) -> InstanceApi {
    InstanceApi { kind, schema: true }
}

pub(crate) const fn plain(kind: K) -> InstanceApi {
    InstanceApi { kind, schema: false }
}

/// A stage which puts the rows of a table in the place of the column which refers to them, with stages for these rows.
fn lookup(from: &str, column: &str, stages: Vec<Bson>) -> Bson {
    let mut lookup = doc! { "from": from, "localField": column, "foreignField": "_id", "as": column };
    if !stages.is_empty() {
        lookup.insert("pipeline", stages);
    }
    bson!({ "$lookup": lookup })
}

/// The questions whose answers are made of more than one collection by MongoDB itself, in every form it has for that.
fn aggregations() -> Vec<Question> {
    let of_orders = |says, api, body, of| Question { says, table: "orders", api, query: Document::new(), body, of };
    // (An order and a customer can have the same id in one list : the one with a customer comes second.)
    let sort = || bson!({ "$sort": { "_id": 1, "customer_id": 1 } });
    let countries = lookup("countries", "country_id", Vec::new());
    let of_a_country = lookup("customers", "customer_id", vec![lookup("cities", "city_id", vec![countries])]);
    vec![
        of_orders(
            "orders aggregated with their customers",
            plain(K::Aggregate),
            bson!([sort(), lookup("customers", "customer_id", Vec::new())]),
            &["customers"],
        ),
        of_orders(
            "orders aggregated with their customers, the cities and the countries of these",
            schema(K::Aggregate),
            bson!([sort(), of_a_country]),
            &["customers", "cities", "countries"],
        ),
        of_orders(
            "orders aggregated with their customers, and all cities, side by side",
            plain(K::Aggregate),
            bson!([{ "$facet": {
                "orders": [sort(), lookup("customers", "customer_id", Vec::new())],
                "cities": [{ "$limit": 1 }, { "$lookup": { "from": "cities", "pipeline": [sort()], "as": "all" } }],
            } }]),
            &["customers", "cities"],
        ),
        of_orders(
            "orders and customers in one list",
            schema(K::Aggregate),
            bson!([{ "$unionWith": "customers" }, sort()]),
            &["customers"],
        ),
        of_orders(
            "orders, and customers with their cities, in one list",
            plain(K::Aggregate),
            bson!([
                { "$unionWith": { "coll": "customers", "pipeline": [lookup("cities", "city_id", Vec::new())] } }, sort(),
            ]),
            &["customers", "cities"],
        ),
        of_orders(
            "orders with all orders of the same customer",
            schema(K::Aggregate),
            bson!([sort(), { "$lookup": {
                "from": "orders", "localField": "customer_id", "foreignField": "customer_id", "as": "together",
            } }]),
            &["orders"],
        ),
        of_orders(
            "orders with every customer one reaches from theirs",
            plain(K::Aggregate),
            bson!([sort(), { "$graphLookup": {
                "from": "customers", "startWith": "$customer_id", "connectFromField": "_id", "connectToField": "_id",
                "as": "reached",
            } }]),
            &["customers"],
        ),
    ]
}

fn questions() -> Vec<Question> {
    let of_a_query = |says, table, api, body, of| Question { says, table, api, query: Document::new(), body, of };
    let sort = bson!({ "_id": 1 });
    let mut questions = vec![
        of_a_query(
            "orders with their customers",
            "orders",
            schema(K::Query),
            bson!({ "deep": ["customer_id"], "sort": sort.clone() }),
            &["customers"],
        ),
        of_a_query(
            "orders with their customers, a table the item names",
            "orders",
            plain(K::Query),
            bson!({ "deep": [{ "s_key": "customer_id", "t_col": "customers" }], "sort": sort.clone() }),
            &["customers"],
        ),
        Question {
            says: "all orders with their customers",
            table: "orders",
            api: schema(K::GetAll),
            query: doc! { "deep": "customer_id", "sort": "_id" },
            body: Bson::Undefined,
            of: &["customers"],
        },
        Question {
            says: "one order with its customer",
            table: "orders",
            api: schema(K::GetById),
            query: doc! { "deep": "customer_id" },
            body: Bson::Undefined,
            of: &["customers"],
        },
        of_a_query(
            "orders, their customers, the cities and the countries of these",
            "orders",
            schema(K::Query),
            bson!({
                "deep": [{ "s_key": "customer_id", "deep": [{ "s_key": "city_id", "deep": ["country_id"] }] }],
                "sort": sort.clone(),
            }),
            &["customers", "cities", "countries"],
        ),
        of_a_query(
            "orders, their customers, the cities and the countries of these, tables the items name",
            "orders",
            plain(K::Query),
            bson!({
                "deep": [{ "s_key": "customer_id", "t_col": "customers", "deep": [{
                    "s_key": "city_id", "t_col": "cities", "deep": [{ "s_key": "country_id", "t_col": "countries" }],
                }] }],
                "sort": sort.clone(),
            }),
            &["customers", "cities", "countries"],
        ),
        of_a_query(
            "customers with their orders, a virtual field",
            "customers",
            schema(K::Query),
            bson!({ "deep": ["orders"], "sort": sort.clone() }),
            &["orders"],
        ),
        of_a_query(
            "customers with their orders, a list the item names",
            "customers",
            plain(K::Query),
            bson!({
                "deep": [{
                    "s_key": "_id", "t_col": "orders", "t_key": "customer_id", "isMultiple": true,
                    "select": { "name": 1 }, "sort": sort.clone(),
                }],
                "sort": sort.clone(),
            }),
            &["orders"],
        ),
        of_a_query(
            "orders looked for by the name of their customer",
            "orders",
            schema(K::Query),
            bson!({ "find": { "customer_id.name": "first" }, "sort": sort.clone() }),
            &["customers"],
        ),
        of_a_query(
            "orders looked for by the country of the city of their customer",
            "orders",
            schema(K::Query),
            bson!({ "find": { "customer_id.city_id.country_id.name": "first" }, "sort": sort.clone() }),
            &["customers", "cities", "countries"],
        ),
        of_a_query(
            "how many orders the customers of a name have",
            "orders",
            schema(K::Count),
            bson!({ "find": { "customer_id.name": "first" } }),
            &["customers"],
        ),
        of_a_query(
            "orders grouped, looked for by the name of their customer",
            "orders",
            schema(K::Aggregate),
            bson!([{ "$match": { "customer_id.name": "first" } }, { "$group": { "_id": 1, "orders": { "$push": "$name" } } }]),
            &["customers"],
        ),
        of_a_query(
            "orders with their customers of a city of a name",
            "orders",
            schema(K::Query),
            bson!({ "deep": [{ "s_key": "customer_id", "find": { "city_id.name": "first" } }], "sort": sort }),
            &["customers", "cities"],
        ),
    ];
    questions.extend(aggregations());
    questions
}

/// Every API which writes a table, with its schema and without it.
fn writes() -> Vec<InstanceApi> {
    let kinds = [
        K::UpdateById,
        K::UpdateMany,
        K::ReplaceById,
        K::ArrayOperations,
        K::BulkInsert,
        K::DeleteById,
        K::QueryDelete,
    ];
    kinds.into_iter().flat_map(|kind| [plain(kind), schema(kind)]).chain([schema(K::MasterSave)]).collect()
}

/// An account with the tables, on a MongoDB of the test.
pub(crate) struct Shop {
    pub(crate) app: Arc<App>,
    pub(crate) account: ObjectId,
    /// The database of the tables.
    pub(crate) rows: mongodb::Database,
    _root: Option<tempfile::TempDir>,
}

impl Shop {
    async fn open(name: &str, keeping: Keeping) -> Option<Self> {
        Self::open_with(name, keeping, &[]).await
    }

    /// [`Shop::open`] with more variables of the environment.
    pub(crate) async fn open_with(name: &str, keeping: Keeping, more: &[(&str, &str)]) -> Option<Self> {
        let server = std::env::var("AM_TEST_MONGODB").ok()?;
        let redis = std::env::var("AM_TEST_REDIS").ok()?;
        let (host, port) = redis.split_once(':')?;
        let nodes = format!(r#"{{nodes: [{{port: {port}, host: "{host}", pass: ""}}]}}"#);
        let settings: Vec<_> =
            std::iter::once(("am__redisExternal", nodes.as_str())).chain(more.iter().copied()).collect();
        let (app, root) = crate::testing::installation_with(name, &settings).await?;
        // (An answer is kept the first time it is asked for, whatever tables it holds rows of.)
        app.answers.every_write_tells();
        let database = format!("am_{name}_{}", std::process::id());
        // (What the test writes itself is there at once for the APIs, which read from the same server.)
        let at_once = DatabaseOptions::builder().write_concern(WriteConcern::nodes(1)).build();
        let rows = crate::testing::mongodb_of_instances().await.database_with_options(&database, at_once);
        rows.drop().await.expect("the database of the test starts empty");
        let shop = Self { app, account: ObjectId::new(), rows, _root: Some(root) };

        let account = shop.account;
        let user = doc! {
            "_id": account, "name": name, "apiPath": "shop", "email": format!("{name}@kept.test"), "userType": "ADMIN",
            "active": true,
        };
        shop.store(collection::USERS, vec![user]).await;
        let instance = doc! {
            "user": account, "active": true, "name": "mongo", "type": "MONGO_DB", "connectionStringForTesting": server,
        };
        shop.store(collection::INSTANCES, vec![instance]).await;
        let schemas = TABLES.map(|table| {
            doc! {
                "user": account, "active": true, "instanceName": "mongo", "databaseName": &database,
                "collectionName": table, "properties": schema_of(table), "calculated": { "primaryKey": "_id" },
            }
        });
        shop.store(collection::SCHEMAS, schemas.into()).await;
        shop.keep(keeping).await;
        for table in TABLES {
            shop.fill(table).await;
        }
        Some(shop)
    }

    /// The same shop, as another server of its installation has it.
    pub(crate) fn on(&self, app: Arc<App>) -> Self {
        Self { app, account: self.account, rows: self.rows.clone(), _root: None }
    }

    pub(crate) async fn store(&self, collection: &str, documents: Vec<Document>) {
        let stored = self.app.meta.database().collection::<Document>(collection);
        stored.insert_many(documents).await.expect("stored");
        self.app.meta.cache().invalidate(collection);
    }

    /// The settings of the tables : everybody may call their APIs, and the answers of some are kept.
    async fn keep(&self, keeping: Keeping) {
        let stored = self.app.meta.database().collection::<Document>(collection::INSTANCE_API_SETTINGS);
        stored.delete_many(doc! { "user": self.account }).await.expect("removed");
        let of = |table: &str, api: &str, more: Document| {
            let mut settings = doc! {
                "user": self.account, "instanceName": "mongo", "databaseName": self.rows.name(),
                "collectionName": table, "apiId": api, "apiAccessType": "IS_PUBLIC",
            };
            settings.extend(more);
            settings
        };
        let settings = match keeping {
            Keeping::TheDatabase => {
                vec![of(text::DATABASE_SETTINGS, text::DATABASE_SETTINGS, doc! { "enableCaching": true })]
            }
            Keeping::EachTable => {
                TABLES.map(|table| of(table, text::COLLECTION_SETTINGS, doc! { "enableCaching": true })).into()
            }
            Keeping::OnlyThe(kept) => {
                let on = |table: &str| doc! { "enableCaching": table == kept };
                TABLES.map(|table| of(table, text::COLLECTION_SETTINGS, on(table))).into()
            }
        };
        self.store(collection::INSTANCE_API_SETTINGS, settings).await;
    }

    /// The rows of a table as they are at first. API Maker is told nothing.
    pub(crate) async fn fill(&self, table: &str) {
        let stored = self.rows.collection::<Document>(table);
        stored.delete_many(doc! {}).await.expect("emptied");
        stored.insert_many(rows_of(table)).await.expect("the rows");
    }

    /// The instance of the tables is reached by another connection string.
    pub(super) async fn reach_by(&self, connection_string: &str) {
        let stored = self.app.meta.database().collection::<Document>(collection::INSTANCES);
        let by = doc! { "$set": { "connectionStringForTesting": connection_string } };
        stored.update_one(doc! { "user": self.account, "name": "mongo" }, by).await.expect("the instance");
        self.app.meta.cache().invalidate(collection::INSTANCES);
    }

    /// Writes a row behind the back of API Maker, which is told nothing.
    pub(crate) async fn rename_unseen(&self, table: &str, id: i32, name: &str) {
        let stored = self.rows.collection::<Document>(table);
        let renamed = stored.update_one(doc! { "_id": id }, doc! { "$set": { "name": name } }).await.expect("renamed");
        assert_eq!(renamed.matched_count, 1, "{table} {id}");
    }

    /// Calls an API of a table, and gives its data as JSON : an answer which was kept and one which was made now look alike.
    pub(crate) async fn call(&self, table: &str, api: InstanceApi, query: Document, body: Bson) -> String {
        self.call_of(("mongo", self.rows.name(), table), api, query, body, Document::new()).await
    }

    /// [`Shop::call`] for a table of any instance and database, by their names, with headers.
    pub(crate) async fn call_of(
        &self,
        names: (&str, &str, &str),
        api: InstanceApi,
        query: Document,
        body: Bson,
        headers: Document,
    ) -> String {
        let request = ApiRequest { headers, ..Self::request(names, api, query, body) };
        let called = Box::pin(crate::instance::call(&self.app, request, api)).await;
        let envelope = called.unwrap_or_else(|thrown| panic!("{names:?} {api:?} : {thrown:?}"));
        assert_eq!(envelope.get("success"), Some(&Bson::Boolean(true)), "{names:?} {api:?} : {envelope}");
        am_value::json::to_string(envelope.get("data").unwrap_or(&Bson::Null))
    }

    /// The call of an API of a table, of the row 1 when it is one row, of its names when it is one column.
    pub(crate) fn request(
        (instance, database, table): (&str, &str, &str),
        api: InstanceApi,
        query: Document,
        body: Bson,
    ) -> ApiRequest {
        let method = match api.kind {
            K::GetAll | K::GetById => "GET",
            K::UpdateById | K::ReplaceById | K::UpdateMany | K::ArrayOperations => "PUT",
            K::DeleteById => "DELETE",
            _ => "POST",
        };
        let family = if api.schema { path::SCHEMA } else { path::GEN };
        ApiRequest {
            method: method.to_owned(),
            url: format!("{family}/shop/{instance}/{database}/{table}/{:?}", api.kind),
            params: doc! {
                "apiPath": "shop", "instanceName": instance, "database": database, "collection": table, "id": "1",
                "primaryKey": "_id", "field": "name",
            },
            query: Bson::Document(query),
            body,
            internals: Internals::default(),
            request_id: uuid::Uuid::new_v4().to_string(),
            ..ApiRequest::default()
        }
    }

    /// A write of a table which is refused before anything is sent : its id is no number.
    async fn write_refused(&self, table: &str) {
        let (api, new) = (schema(K::UpdateById), bson!({ "name": "new" }));
        let mut request = Self::request(("mongo", self.rows.name(), table), api, Document::new(), new);
        request.params.insert("id", "not-a-number");
        self.call_in_vain(request, api).await;
    }

    /// Calls a system API of the account.
    pub(crate) async fn ask_system(&self, api: SystemApi, body: Bson) -> crate::instance::Given {
        crate::system::call(&self.app, Self::system_request(api, body), api).await.expect("an answer")
    }

    /// Calls a system API which can not do what it is asked.
    pub(crate) async fn ask_system_in_vain(&self, api: SystemApi, body: Bson) {
        let asked = format!("{api:?} {body}");
        let given = crate::system::call(&self.app, Self::system_request(api, body), api).await;
        if let Ok(crate::instance::Given::Envelope(envelope)) = given {
            assert_eq!(envelope.get("success"), Some(&Bson::Boolean(false)), "{asked} : {envelope}");
        }
    }

    fn system_request(api: SystemApi, body: Bson) -> ApiRequest {
        ApiRequest {
            method: "POST".to_owned(),
            url: format!("/api/system-api/shop{}", api.path()),
            params: doc! { "apiPath": "shop" },
            body,
            request_id: uuid::Uuid::new_v4().to_string(),
            ..ApiRequest::default()
        }
    }

    /// The data a system API of the account answers with, as JSON.
    pub(crate) async fn system(&self, api: SystemApi, body: Bson) -> String {
        let asked = format!("{api:?} {body}");
        let crate::instance::Given::Envelope(envelope) = self.ask_system(api, body).await else { panic!("{asked}") };
        assert_eq!(envelope.get("success"), Some(&Bson::Boolean(true)), "{asked} : {envelope}");
        am_value::json::to_string(envelope.get("data").unwrap_or(&Bson::Null))
    }

    /// Everybody may call these system APIs, whose answers are kept.
    pub(crate) async fn keep_system(&self, apis: &[SystemApi]) {
        let stored = self.app.meta.database().collection::<Document>(collection::SYSTEM_API_SETTINGS);
        stored.delete_many(doc! { "user": self.account }).await.expect("removed");
        let of = |api: &SystemApi| {
            doc! {
                "user": self.account, "apiId": api.id(), "active": true, "apiAccessType": "IS_PUBLIC",
                "enableCaching": true,
            }
        };
        self.store(collection::SYSTEM_API_SETTINGS, apis.iter().map(of).collect()).await;
    }

    /// Calls an API which answers that it could not do what it was asked.
    async fn call_in_vain(&self, request: ApiRequest, api: InstanceApi) {
        let envelope = Box::pin(crate::instance::call(&self.app, request, api)).await.expect("an answer");
        assert_eq!(envelope.get("success"), Some(&Bson::Boolean(false)), "{api:?} : {envelope}");
    }

    /// Stores a custom API whose answers are kept until a table is written. Gives the key of an answer of it.
    pub(crate) async fn custom_api_of(&self, table: &str) -> String {
        let id = ObjectId::new();
        let custom_api = doc! {
            "_id": id, "user": self.account, "active": true, "name": id.to_hex(), "enableCaching": true,
            "resetCacheOnModificationOf": [table],
        };
        self.store(collection::CUSTOM_APIS, vec![custom_api]).await;
        format!("{}:custom-api:{}:asked", self.keys(), id.to_hex())
    }

    /// Makes the answer of a key, and keeps it, when none is kept.
    pub(crate) async fn make(&self, key: &str) {
        if let Looked::Nothing(making) = self.app.answers.look_up(key.to_owned(), false).await {
            self.put(&making).await;
        }
    }

    async fn put(&self, making: &Making) {
        let kept = Kept { body: "{}".to_owned(), status: Some(200), ..Kept::default() };
        self.app.answers.put(making, &kept).await;
    }

    pub(crate) async fn is_kept(&self, key: &str) -> bool {
        matches!(self.app.answers.look_up(key.to_owned(), false).await, Looked::Kept(_))
    }

    async fn ask(&self, question: &Question) -> String {
        self.call(question.table, question.api, question.query.clone(), question.body.clone()).await
    }

    /// Writes a table with one of its APIs : the row 1 becomes another one, or goes, or the row 9 comes.
    pub(super) async fn write(&self, table: &str, api: InstanceApi) {
        self.write_in(self.rows.name(), table, api).await;
    }

    /// [`Shop::write`] for a table of any database.
    async fn write_in(&self, database: &str, table: &str, api: InstanceApi) {
        let first = rows_of(table).swap_remove(0);
        let with = |name: &str, id: Option<i32>| {
            let mut row = first.clone();
            row.insert("name", name);
            match id {
                Some(id) => row.insert("_id", id),
                None => row.remove("_id"),
            };
            Bson::Document(row)
        };
        let body = match api.kind {
            K::UpdateById => bson!({ "name": "new" }),
            K::ReplaceById => with("new", None),
            K::UpdateMany => bson!({ "find": { "_id": 1 }, "updateData": { "name": "new" } }),
            K::ArrayOperations => bson!({
                "find": { "_id": 1 }, "operations": [{ "operation": "push", "path": "tags", "dataToPush": ["new"] }],
            }),
            K::MasterSave => Bson::Array(vec![with("new", Some(1))]),
            K::BulkInsert => Bson::Array(vec![with("first", Some(9))]),
            K::DeleteById => Bson::Undefined,
            K::QueryDelete => bson!({ "find": { "_id": 1 } }),
            other => panic!("{other:?} writes nothing"),
        };
        self.call_of(("mongo", database, table), api, Document::new(), body, Document::new()).await;
    }

    /// What every key starts with under which an answer of the account is kept.
    fn keys(&self) -> String {
        format!("AM:temp:user:{}", self.account.to_hex())
    }

    /// Drops every answer of the account.
    pub(crate) async fn forget(&self) {
        self.app.answers.remove(&format!("{}:*", self.keys())).await;
    }

    /// The tables which have a kept answer.
    async fn kept(&self) -> BTreeSet<&'static str> {
        let keys = self.app.answers.listed(&format!("{}:*", self.keys())).await.expect("Redis");
        let of = |table: &str| format!("{}:instance-api:mongo:{}:{table}:", self.keys(), self.rows.name());
        TABLES.into_iter().filter(|table| keys.iter().any(|key| key.starts_with(&of(table)))).collect()
    }

    pub(crate) async fn close(self) {
        self.forget().await;
        self.rows.drop().await.expect("the database of the test goes");
        crate::testing::drop_database(&self.app).await;
    }
}

/// Every question whose answer holds rows of another table, and every API which writes that table : what is answered after
/// the write is what the database holds. Whether the answers of the other table are kept too or not, and whether they are
/// kept by the settings of the tables or of the database.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_answer_is_made_anew_once_a_table_whose_rows_it_holds_is_written() {
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    // (An account for each question : they are asked at the same time.)
    let found = join_all(questions().into_iter().enumerate().map(|(n, question)| old_after_writes(n, question))).await;
    let Some(found) = found.into_iter().collect::<Option<Vec<_>>>() else { return };
    let tried: usize = found.iter().map(|(tried, _)| tried).sum();
    let old: Vec<String> = found.into_iter().flat_map(|(_, old)| old).collect();
    assert_eq!(tried, 651);
    assert!(old.is_empty(), "{} of {tried} answers were old : {old:#?}", old.len());
}

/// Asks a question, writes a table of its answer, and asks again : how often that was tried, and what was answered as before
/// though the database holds something else.
async fn old_after_writes(n: usize, question: Question) -> Option<(usize, Vec<String>)> {
    let shop = Shop::open(&format!("kept_deep_{n}"), Keeping::EachTable).await?;
    let (mut tried, mut old) = (0, Vec::new());
    for keeping in [Keeping::EachTable, Keeping::OnlyThe(question.table), Keeping::TheDatabase] {
        shop.keep(keeping).await;
        // Every API which writes once, then one of each kind of change.
        let writes = if keeping == Keeping::EachTable {
            writes()
        } else {
            [K::UpdateById, K::BulkInsert, K::DeleteById].map(plain).into()
        };
        for table in question.of {
            let mut seen = 0;
            for write in &writes {
                shop.forget().await;
                let first = shop.ask(&question).await;
                assert!(shop.kept().await.contains(question.table), "{} : kept", question.says);
                shop.write(table, *write).await;
                let next = shop.ask(&question).await;
                shop.forget().await;
                let truth = shop.ask(&question).await;
                seen += usize::from(truth != first);
                tried += 1;
                if next != truth {
                    old.push(format!("{} : {} of {table}, {keeping:?}", question.says, write.id()));
                }
                shop.fill(table).await;
            }
            // (One which looks for a name does not see what else a row holds, one of a row no other row.)
            assert!(seen * 3 >= writes.len(), "{} shows {seen} writes of the {table}", question.says);
        }
    }
    shop.close().await;
    Some((tried, old))
}

/// An answer which holds rows of other tables is still kept, until one of them is written : a write of a table it holds no
/// row of, one which changes nothing and one which is refused leave it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_answer_with_rows_of_other_tables_is_kept_until_one_of_them_is_written() {
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let of_orders = questions().into_iter().filter(|question| question.table == "orders");
    join_all(of_orders.enumerate().map(|(n, question)| stays_until_written(n, question))).await;
}

async fn stays_until_written(n: usize, question: Question) {
    let Some(shop) = Shop::open(&format!("kept_deep_stays_{n}"), Keeping::EachTable).await else { return };
    for keeping in [Keeping::EachTable, Keeping::OnlyThe("orders"), Keeping::TheDatabase] {
        let what = format!("{}, {keeping:?}", question.says);
        shop.keep(keeping).await;
        shop.forget().await;
        let first = shop.ask(&question).await;
        // Nobody tells API Maker : what is kept is what is answered.
        for table in question.of {
            shop.rename_unseen(table, 1, "unseen").await;
        }
        assert_eq!(shop.ask(&question).await, first, "{what} : kept");
        for write in [plain(K::UpdateById), schema(K::BulkInsert), plain(K::DeleteById), schema(K::QueryDelete)] {
            shop.write("notes", write).await;
            shop.fill("notes").await;
        }
        for table in question.of {
            let nothing = bson!({ "find": { "_id": 77 }, "updateData": { "name": "nobody" } });
            shop.call(table, plain(K::UpdateMany), Document::new(), nothing).await;
            shop.write_refused(table).await;
        }
        assert_eq!(shop.ask(&question).await, first, "{what} : still kept");
        // A write of one of the tables, then : the answer is made anew, of everything.
        shop.write(question.of[0], plain(K::DeleteById)).await;
        let next = shop.ask(&question).await;
        assert_ne!(next, first, "{what} : made anew");
        // The new one is kept in turn.
        shop.fill(question.of[0]).await;
        assert_eq!(shop.ask(&question).await, next, "{what} : kept again");
        for table in TABLES {
            shop.fill(table).await;
        }
    }
    shop.close().await;
}

/// A table is written after its rows were read for an answer, and before that answer is kept : it is answered as it was
/// read, and never kept.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_answer_whose_other_table_is_written_while_it_is_made_is_not_kept() {
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Some(shop) = Shop::open("kept_deep_races", Keeping::EachTable).await else { return };
    // The cities are read last, and slowly : by then the customers were read, and the countries of a search.
    let slowly = || bson!({ "$where": "sleep(400) || true" });
    let of_schema = bson!({
        "find": { "_id": 1 }, "deep": [{ "s_key": "customer_id", "deep": [{ "s_key": "city_id", "find": slowly() }] }],
    });
    let of_items = bson!({
        "find": { "_id": 1 },
        "deep": [{ "s_key": "customer_id", "t_col": "customers", "deep": [{
            "s_key": "city_id", "t_col": "cities", "find": slowly(),
        }] }],
    });
    let deep = |says, api, body| Question { says, table: "orders", api, query: Document::new(), body, of: &[] };
    let asked = [deep("by the schema", schema(K::Query), of_schema), deep("by its items", plain(K::Query), of_items)];
    let mut old = Vec::new();
    for keeping in [Keeping::EachTable, Keeping::OnlyThe("orders")] {
        shop.keep(keeping).await;
        for question in &asked {
            for write in [plain(K::UpdateById), schema(K::UpdateById), plain(K::DeleteById)] {
                shop.forget().await;
                let overtakes = async {
                    let cities = format!("{}.cities", shop.rows.name());
                    let reads = vec![doc! { "$currentOp": {} }, doc! { "$match": { "ns": &cities, "op": "query" } }];
                    let admin = shop.rows.client().database("admin");
                    loop {
                        let mut found = admin.aggregate(reads.clone()).await.expect("what runs");
                        if found.advance().await.expect("what runs") {
                            break;
                        }
                        tokio::time::sleep(Duration::from_millis(5)).await;
                    }
                    shop.write("customers", write).await;
                };
                let (first, ()) = tokio::join!(shop.ask(question), overtakes);
                // (The row of the customer : the one of the order starts alike.)
                let customer = r#""name":"first","tags":[],"city_id""#;
                assert!(first.contains(customer), "{} : read before the write : {first}", question.says);
                let next = shop.ask(question).await;
                if next == first {
                    old.push(format!("{} : {}, {keeping:?}", question.says, write.id()));
                }
                shop.fill("customers").await;
            }
        }
    }
    shop.close().await;
    assert!(old.is_empty(), "the old answer was kept after : {old:#?}");
}

/// The same of an aggregation : a collection one of its stages read is written while the database still works on it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_aggregation_whose_other_table_is_written_while_it_runs_is_not_kept() {
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Some(shop) = Shop::open("kept_deep_stages", Keeping::EachTable).await else { return };
    let slow = bson!({ "$function": { "body": "function() { sleep(500); return 1; }", "args": [], "lang": "js" } });
    let question = Question {
        says: "an order aggregated with its customer, and with something which takes a while",
        table: "orders",
        api: plain(K::Aggregate),
        query: Document::new(),
        body: bson!([
            { "$match": { "_id": 1 } }, lookup("customers", "customer_id", Vec::new()), { "$addFields": { "slow": slow } },
        ]),
        of: &["customers"],
    };
    for keeping in [Keeping::EachTable, Keeping::OnlyThe("orders")] {
        shop.keep(keeping).await;
        for write in [plain(K::UpdateById), schema(K::UpdateById), plain(K::DeleteById)] {
            let what = format!("{}, {keeping:?}", write.id());
            let with_the_old_one = |shown: &str| shown.contains(r#""customer_id":[{"_id":1,"name":"first""#);
            let mut first = String::new();
            for _ in 0..8 {
                shop.fill("customers").await;
                shop.forget().await;
                let overtakes = async {
                    let orders = format!("{}.orders", shop.rows.name());
                    let runs = vec![doc! { "$currentOp": {} }, doc! { "$match": { "ns": orders, "op": "command" } }];
                    let admin = shop.rows.client().database("admin");
                    while !admin.aggregate(runs.clone()).await.expect("what runs").advance().await.expect("what runs") {
                        tokio::time::sleep(Duration::from_millis(5)).await;
                    }
                    tokio::time::sleep(Duration::from_millis(100)).await;
                    shop.write("customers", write).await;
                };
                (first, ()) = tokio::join!(shop.ask(&question), overtakes);
                // (Else the write came first, on a machine which is that slow : it is tried again.)
                if with_the_old_one(&first) {
                    break;
                }
            }
            assert!(with_the_old_one(&first), "{what} : read before the write : {first}");
            assert_ne!(shop.ask(&question).await, first, "{what} : the old answer was kept");
        }
    }
    shop.close().await;
}

/// Rows of other tables which were kept themselves : an answer made of them goes when the tables they are of are written,
/// though it never read those.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_answer_made_of_kept_rows_goes_with_the_tables_these_hold() {
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Some(shop) = Shop::open("kept_deep_of_kept", Keeping::EachTable).await else { return };
    // The customers of a city of a name : the query of the customers is kept, and was looked for by the cities.
    let of = |ids: Vec<i32>, limit: i32| Question {
        says: "orders with their customers of a city of a name",
        table: "orders",
        api: schema(K::Query),
        query: Document::new(),
        body: bson!({
            "find": { "_id": { "$in": ids } }, "limit": limit, "sort": { "_id": 1 },
            "deep": [{ "s_key": "customer_id", "find": { "city_id.name": "first" } }],
        }),
        of: &["customers", "cities"],
    };
    for (table, write) in
        [("cities", plain(K::UpdateById)), ("customers", plain(K::UpdateById)), ("cities", schema(K::DeleteById))]
    {
        shop.forget().await;
        // Another question of the orders, whose customers are the same ones.
        let before = shop.ask(&of(vec![1], 10)).await;
        assert!(shop.kept().await.contains("customers"), "the rows it holds are kept too");
        let question = of(vec![1], 20);
        assert_eq!(shop.ask(&question).await, before);
        shop.write(table, write).await;
        let next = shop.ask(&question).await;
        assert_ne!(next, before, "{} of {table}", write.id());
        shop.forget().await;
        assert_eq!(next, shop.ask(&question).await, "{} of {table}", write.id());
        shop.fill(table).await;
    }
    shop.close().await;
}

/// The rows are of a table of another database, of which nothing is kept at all : the answer goes with that one, and not with
/// the table of the same name beside its own.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_answer_goes_with_the_table_of_another_database_its_rows_are_of() {
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Some(shop) = Shop::open("kept_deep_elsewhere", Keeping::TheDatabase).await else { return };
    let elsewhere = shop.rows.client().database(&format!("{}_two", shop.rows.name()));
    elsewhere.drop().await.expect("the other database of the test starts empty");
    let customers = elsewhere.collection::<Document>("customers");
    let names = doc! { "user": shop.account, "instanceName": "mongo", "databaseName": elsewhere.name() };
    let with = |more: Document| {
        let mut names = names.clone();
        names.extend(more);
        names
    };
    let of_customers = doc! {
        "active": true, "collectionName": "customers", "properties": schema_of("customers"),
        "calculated": { "primaryKey": "_id" },
    };
    shop.store(collection::SCHEMAS, vec![with(of_customers)]).await;
    let item = bson!({ "s_key": "customer_id", "t_db": elsewhere.name(), "t_col": "customers" });
    let asked = [schema(K::Query), plain(K::Query)].map(|api| Question {
        says: "orders with the customers of another database",
        table: "orders",
        api,
        query: Document::new(),
        body: bson!({ "deep": [item.clone()], "sort": { "_id": 1 } }),
        of: &["customers"],
    });
    for keeping in [Keeping::TheDatabase, Keeping::OnlyThe("orders")] {
        shop.keep(keeping).await;
        let open = doc! {
            "collectionName": text::DATABASE_SETTINGS, "apiId": text::DATABASE_SETTINGS, "apiAccessType": "IS_PUBLIC",
        };
        shop.store(collection::INSTANCE_API_SETTINGS, vec![with(open)]).await;
        for question in &asked {
            for write in [plain(K::UpdateById), schema(K::UpdateById), plain(K::DeleteById), schema(K::QueryDelete)] {
                let what = format!("{:?}, {}, {keeping:?}", question.api, write.id());
                customers.delete_many(doc! {}).await.expect("emptied");
                customers.insert_many(rows_of("customers")).await.expect("the rows");
                shop.forget().await;
                let first = shop.ask(question).await;
                assert!(first.contains(r#""customer_id":{"_id":1,"name":"first""#), "{what} : {first}");
                let unseen = doc! { "$set": { "name": "unseen" } };
                customers.update_one(doc! { "_id": 1 }, unseen).await.expect("renamed");
                shop.write("customers", plain(K::UpdateById)).await;
                assert_eq!(shop.ask(question).await, first, "{what} : kept, the other customers are not its own");
                shop.write_in(elsewhere.name(), "customers", write).await;
                let next = shop.ask(question).await;
                assert!(!next.contains("unseen") && next != first, "{what} : {next}");
            }
        }
    }
    elsewhere.drop().await.expect("the other database of the test goes");
    shop.close().await;
}

/// An aggregation can write (`$out`, `$merge`). It is run each time it is called, though the answers of its table are kept,
/// and what is kept of the collection it wrote goes : the answers of that one, the ones which hold rows of it, and the ones
/// of the custom APIs which name it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_aggregation_which_writes_is_run_each_time_and_drops_what_is_kept_of_what_it_wrote() {
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Some(shop) = Shop::open("kept_deep_into", Keeping::TheDatabase).await else { return };
    let (own, elsewhere) = (shop.rows.name().to_owned(), format!("{}_two", shop.rows.name()));
    let two = shop.rows.client().database(&elsewhere);
    two.drop().await.expect("the other database of the test starts empty");
    let mut reports = Vec::new();
    for database in [&own, &elsewhere] {
        reports.push(shop.custom_api_of(&format!("DB:mongo:{database}:totals")).await);
    }

    let ask = async |database: &str, table: &str, api: InstanceApi, body: Bson| {
        shop.call_of(("mongo", database, table), api, Document::new(), body, Document::new()).await
    };
    let totals = || bson!([{ "$lookup": { "from": "totals", "pipeline": [], "as": "totals" } }]);
    let into = [
        (&own, bson!({ "$out": "totals" })),
        (&own, bson!({ "$out": { "db": &own, "coll": "totals" } })),
        (&own, bson!({ "$merge": "totals" })),
        (&own, bson!({ "$merge": { "into": "totals", "on": "_id", "whenMatched": "replace" } })),
        (&elsewhere, bson!({ "$out": { "db": &elsewhere, "coll": "totals" } })),
        (&elsewhere, bson!({ "$merge": { "into": { "db": &elsewhere, "coll": "totals" } } })),
    ];
    let (mut old, mut runs) = (Vec::new(), 0);
    // The answers of the table it reads are kept, or are not.
    for keeping in [Keeping::TheDatabase, Keeping::OnlyThe("notes")] {
        shop.keep(keeping).await;
        let of_totals = [&own, &elsewhere].map(|database| {
            doc! {
                "user": shop.account, "instanceName": "mongo", "databaseName": database, "collectionName": "totals",
                "apiId": text::COLLECTION_SETTINGS, "apiAccessType": "IS_PUBLIC", "enableCaching": true,
            }
        });
        shop.store(collection::INSTANCE_API_SETTINGS, of_totals.into()).await;
        for ((database, stage), api) in into.iter().flat_map(|into| [plain, schema].map(|of| (into, of(K::Aggregate))))
        {
            let what = format!("{stage}, {}, {keeping:?}", api.id());
            let writes = bson!([{ "$match": { "_id": 1 } }, { "$project": { "name": 1 } }, stage.clone()]);
            shop.forget().await;
            let notes = ask(&own, "notes", plain(K::Query), bson!({})).await;
            shop.rename_unseen("notes", 1, "unseen").await;
            for _ in 0..2 {
                // What is kept before : of the collection, of another one with its rows, of the custom APIs.
                ask(database, "totals", plain(K::Query), bson!({})).await;
                ask(&own, "notes", plain(K::Aggregate), totals()).await;
                for report in &reports {
                    shop.make(report).await;
                }
                runs += 1;
                let name = format!("run {runs}");
                shop.rename_unseen("orders", 1, &name).await;
                assert_eq!(ask(&own, "orders", api, writes.clone()).await, "[]", "{what}");
                let stored = two.client().database(database).collection::<Document>("totals");
                let is_written = stored.find_one(doc! { "name": &name }).await.expect("read").is_some();
                let shown = ask(database, "totals", plain(K::Query), bson!({})).await.contains(&name);
                let held = ask(&own, "notes", plain(K::Aggregate), totals()).await.contains(&name);
                let mut kept = Vec::new();
                for report in &reports {
                    kept.push(shop.is_kept(report).await);
                }
                let is_own = *database == &own;
                if (is_written, shown, held, &kept[..]) != (true, true, is_own, &[!is_own, is_own]) {
                    old.push(format!(
                        "{what} : written {is_written}, shown {shown}, held {held}, custom APIs {kept:?}"
                    ));
                }
            }
            assert_eq!(ask(&own, "notes", plain(K::Query), bson!({})).await, notes, "{what} : the notes are kept");
            shop.fill("notes").await;
        }
    }
    two.drop().await.expect("the other database of the test goes");
    shop.close().await;
    assert!(old.is_empty(), "{} of {runs} : {old:#?}", old.len());
}

/// An aggregation which writes into the collection it reads, and one which fails when a part of its rows is written.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_aggregation_which_writes_its_own_collection_or_fails_drops_what_is_kept_too() {
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Some(shop) = Shop::open("kept_deep_itself", Keeping::EachTable).await else { return };
    let query = plain(K::Query);
    let all = async |table: &str| shop.call(table, query, Document::new(), bson!({ "sort": { "_id": 1 } })).await;

    let orders = all("orders").await;
    let itself = bson!([{ "$match": { "_id": 1 } }, { "$set": { "name": "itself" } }, { "$merge": "orders" }]);
    shop.call("orders", plain(K::Aggregate), Document::new(), itself).await;
    assert_eq!(all("orders").await, orders.replacen("first", "itself", 1));

    // There are three customers, and an order more : the first ones are refused.
    let customers = all("customers").await;
    assert!(!customers.contains("fourth"), "{customers}");
    let fails = bson!([{ "$project": { "name": 1 } }, { "$merge": { "into": "customers", "whenMatched": "fail" } }]);
    let request = Shop::request(("mongo", shop.rows.name(), "orders"), plain(K::Aggregate), Document::new(), fails);
    shop.call_in_vain(request, plain(K::Aggregate)).await;
    let next = all("customers").await;
    assert_eq!(next, customers.replace("}]", r#"},{"_id":4,"name":"fourth"}]"#));
    shop.close().await;
}

/// What the code of a custom API writes with an aggregation, it wrote itself : its answer is kept, as after its other writes.
/// The answer of another one is not kept then.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_answer_whose_own_code_writes_with_an_aggregation_is_kept() {
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Some(shop) = Shop::open("kept_deep_own", Keeping::TheDatabase).await else { return };
    let report = shop.custom_api_of(&format!("DB:mongo:{}:totals", shop.rows.name())).await;
    for stage in [bson!({ "$merge": "totals" }), bson!({ "$out": "totals" })] {
        for is_own in [true, false] {
            shop.app.answers.remove(&report).await;
            let Looked::Nothing(making) = shop.app.answers.look_up(report.clone(), false).await else {
                panic!("nothing is kept yet");
            };
            let api = plain(K::Aggregate);
            let mut request =
                Shop::request(("mongo", shop.rows.name(), "orders"), api, Document::new(), bson!([stage.clone()]));
            request.internals.for_answers = is_own.then(|| Arc::from(making.id()));
            making.has_code();
            let envelope = Box::pin(crate::instance::call(&shop.app, request, api)).await.expect("an answer");
            assert_eq!(envelope.get("success"), Some(&Bson::Boolean(true)), "{envelope}");

            shop.put(&making).await;
            assert_eq!(shop.is_kept(&report).await, is_own, "{stage}, of its own code : {is_own}");
        }
    }
    shop.close().await;
}

/// Many ask while many write : once the writes are over, what is answered is what the database holds.
#[tokio::test(flavor = "multi_thread", worker_threads = 6)]
async fn what_is_answered_once_the_writes_are_over_is_never_old() {
    const ROUNDS: usize = 25;
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Some(shop) = Shop::open("kept_deep_crowd", Keeping::EachTable).await else { return };
    let asked: Vec<Question> = questions().into_iter().filter(|question| question.table == "orders").collect();
    let mut old = Vec::new();
    let from_cache = AtomicUsize::new(0);
    for round in 0..ROUNDS {
        shop.keep(if round % 2 == 0 { Keeping::EachTable } else { Keeping::OnlyThe("orders") }).await;
        let over = AtomicBool::new(false);
        let writer = |table: &'static str| {
            let shop = &shop;
            async move {
                for turn in 0..6 {
                    let new = bson!({ "name": format!("{round} {turn}") });
                    shop.call(table, plain(K::UpdateById), Document::new(), new).await;
                    tokio::time::sleep(Duration::from_millis(3)).await;
                }
            }
        };
        let writes = async {
            tokio::join!(writer("customers"), writer("cities"), writer("countries"));
            over.store(true, Ordering::Release);
        };
        let reader = |from: usize| {
            let (shop, asked, over) = (&shop, &asked, &over);
            async move {
                for at in from.. {
                    if over.load(Ordering::Acquire) {
                        break;
                    }
                    shop.ask(&asked[at % asked.len()]).await;
                }
            }
        };
        tokio::join!(writes, reader(0), reader(1), reader(3), reader(5));
        let mut answered = Vec::new();
        for question in &asked {
            answered.push(shop.ask(question).await);
        }
        from_cache.fetch_add(usize::from(shop.kept().await.contains("orders")), Ordering::Relaxed);
        shop.forget().await;
        for (question, answered) in asked.iter().zip(answered) {
            if shop.ask(question).await != answered {
                old.push(format!("{} : round {round}", question.says));
            }
        }
    }
    shop.close().await;
    assert_eq!(from_cache.load(Ordering::Relaxed), ROUNDS, "answers are kept in every round");
    assert!(old.is_empty(), "old answers : {old:#?}");
}

/// A connection string can send what is read to another server of a replica set, and that one can be behind the last write : an
/// answer which is to be kept is read where the writes go, with the rows of the other tables in it. Every other read goes
/// where the connection string says.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_answer_which_is_to_be_kept_is_read_where_the_writes_go() {
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Some(shop) = Shop::open("kept_primary", Keeping::OnlyThe("orders")).await else { return };
    let server = std::env::var("AM_TEST_MONGODB").expect("the MongoDB of the test");
    let more = if server.contains('?') { '&' } else { '?' };
    shop.reach_by(&format!("{server}{more}readPreference=secondaryPreferred")).await;
    // MongoDB writes down every command it is sent.
    shop.rows.run_command(doc! { "profile": 2 }).await.expect("the profiler");
    let deep = || bson!({ "deep": [{ "s_key": "customer_id", "t_col": "customers" }] });
    let questions = |table: &'static str| {
        let of_all = bson!([{ "$group": { "_id": "$name" } }]);
        let with_cities = bson!([{ "$lookup": {
            "from": "cities", "localField": "_id", "foreignField": "_id", "as": "cities",
        } }]);
        vec![
            (table, plain(K::GetAll), Document::new(), Bson::Undefined),
            (table, plain(K::GetById), Document::new(), Bson::Undefined),
            (table, plain(K::Query), Document::new(), bson!({ "find": { "name": "first" } })),
            (table, schema(K::Query), Document::new(), bson!({ "find": {} })),
            (table, plain(K::Count), Document::new(), bson!({ "find": {} })),
            (table, plain(K::Distinct), Document::new(), bson!({ "find": {} })),
            (table, plain(K::Aggregate), Document::new(), of_all),
            (table, schema(K::Aggregate), Document::new(), with_cities),
        ]
    };
    let mut wrong = Vec::new();
    for (table, api, query, body) in
        questions("orders").into_iter().chain([("orders", plain(K::Query), Document::new(), deep())])
    {
        shop.forget().await;
        let says = format!("{table} {} {body}", api.id());
        let preferred = shop.preferred(async || drop(shop.call(table, api, query, body).await)).await;
        if preferred.is_empty() || preferred.iter().any(|(_, by)| by != "primaryPreferred") {
            wrong.push(format!("{says} : {preferred:?}"));
        }
        if says.contains("t_col") && !preferred.iter().any(|(of, _)| of == "customers") {
            wrong.push(format!("{says} : the customers are read too : {preferred:?}"));
        }
    }
    for (table, api, query, body) in questions("customers") {
        let says = format!("{table} {} {body}", api.id());
        let preferred = shop.preferred(async || drop(shop.call(table, api, query, body).await)).await;
        if preferred.is_empty() || preferred.iter().any(|(_, by)| by != "secondaryPreferred") {
            wrong.push(format!("{says}, not kept : {preferred:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    shop.close().await;
}

impl Shop {
    /// What MongoDB is asked while something is done : the collections, with the server each question prefers.
    async fn preferred(&self, does: impl AsyncFnOnce()) -> Vec<(String, String)> {
        let written_down = self.rows.collection::<Document>("system.profile");
        // (What the test itself asks names no preference, and is not looked at.)
        let filter = doc! {
            "ns": { "$regex": "\\.(orders|customers|cities)$" }, "command.$readPreference": { "$exists": true },
        };
        let before = written_down.count_documents(filter.clone()).await.expect("counted");
        does().await;
        let found = written_down.find(filter).sort(doc! { "ts": 1 }).skip(before).await.expect("read");
        let found: Vec<Document> = futures_util::TryStreamExt::try_collect(found).await.expect("read");
        let of = |asked: &Document| {
            let table = asked.get_str("ns").unwrap_or_default().rsplit('.').next().unwrap_or_default().to_owned();
            let preference =
                asked.get_document("command").ok().and_then(|sent| sent.get_document("$readPreference").ok());
            (table, preference.and_then(|by| by.get_str("mode").ok()).unwrap_or_default().to_owned())
        };
        found.iter().map(of).collect()
    }
}
