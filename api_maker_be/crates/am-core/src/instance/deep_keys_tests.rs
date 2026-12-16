//! Which table, and which column of it, an item of `deep` reads its rows by when the item and the schema say less than
//! all of it : the primary key of the table a reference refers to, whatever path leads to the reference (references,
//! objects, lists), the columns a virtual field links its rows by, and the table the paths through an item go on in.
//!
//! The schemas are kept in API Maker's own database, as the panel keeps them, and the tables are never read : the tests
//! which look schemas up need `AM_TEST_MONGODB`, and pass without doing anything without it.
//!
//! ```sh
//! AM_TEST_MONGODB='mongodb://127.0.0.1:27197/am_test_all?replicaSet=rs0&directConnection=true' \
//! CARGO_PROFILE_DEV_CODEGEN_BACKEND=llvm cargo test -p am-core --lib instance::deep::keys_tests
//! ```

use std::sync::Arc;

use bson::oid::ObjectId;
use bson::{Bson, Document, bson, doc};

use super::*;
use crate::app::collection;

/// The path of the account of the tests.
const API_PATH: &str = "shop";

/// A table of the account : its instance, its database, its name and the properties of its schema.
pub(in crate::instance) type Kept = (&'static str, &'static str, &'static str, Document);

/// Keeps the account of the tests, its two instances (`mongo`, `mysql`) and the schemas of its tables in the database of
/// `app`, as the panel keeps them : the primary key of each is noted in `calculated`. (The tests of the links of a
/// master save keep theirs with it too.)
pub(in crate::instance) async fn account(app: &App, tables: Vec<Kept>) -> Arc<Document> {
    let database = app.meta.database();
    let user = ObjectId::new();
    let account = doc! { "_id": user, "apiPath": API_PATH, "active": true };
    database.collection::<Document>(collection::USERS).insert_one(&account).await.expect("the account");
    for (name, kind) in [("mongo", "MONGO_DB"), ("mysql", "MYSQL_DB")] {
        let instance = doc! { "name": name, "type": kind, "user": user, "active": true };
        database.collection::<Document>(collection::INSTANCES).insert_one(instance).await.expect("an instance");
    }
    for (instance, name, table, properties) in tables {
        let key = properties
            .iter()
            .find(|(_, property)| matches!(property, Bson::Document(property) if property.get_bool("isPrimaryKey").unwrap_or(false)))
            .map(|(name, _)| name.clone());
        let schema = doc! {
            "instanceName": instance, "databaseName": name, "collectionName": table, "user": user,
            "properties": properties, "calculated": { "primaryKey": key.map_or(Bson::Null, Bson::String) },
        };
        database.collection::<Document>(collection::SCHEMAS).insert_one(schema).await.expect("a schema");
    }
    Arc::new(account)
}

/// A query below `/api/schema` of a table of the account, with the schema the table has.
pub(in crate::instance) async fn request_for(
    app: &App,
    account: &Arc<Document>,
    instance: &str,
    database: &str,
    table: &str,
) -> AmData {
    let schema = context::schema(app, API_PATH, instance, database, table)
        .await
        .expect("the schema is read")
        .expect("the table has a schema");
    request_with(Arc::clone(account), instance, database, table, Some(schema))
}

fn request_with(
    account: Arc<Document>,
    instance: &str,
    database: &str,
    table: &str,
    schema: Option<Arc<Document>>,
) -> AmData {
    let mut common = crate::request::Common::of_account(account);
    common.base_params =
        doc! { "apiPath": API_PATH, "instanceName": instance, "dbEnvironment": database, "collection": table };
    common.api.schema_type = "SCHEMA";
    AmData {
        common,
        kind: InstanceApi { kind: InstanceApiKind::Query, schema: true },
        schema,
        instance: Arc::new(doc! { "name": instance }),
        engine: Arc::new(crate::engine::mongo::MongoDb::default()),
        deep_errors: Vec::new(),
        to_caller: false,
        to_code: false,
        rendered: None,
        fills: Fills::default(),
    }
}

/// An item made ready below `initial_key`, which has to be found clean : the item as it was left, and its table.
async fn prepared(app: &App, am: &AmData, mut item: Document, initial_key: Option<&str>) -> (Document, Target) {
    let ready = prepare(app, am, &mut item, initial_key).await;
    assert!(ready.reported.is_empty(), "{item} : {:?}", ready.reported);
    if let Err(thrown) = &ready.checked {
        panic!("{item} : {thrown:?}");
    }
    match ready.target {
        Ok(Some(target)) => (item, target),
        other => panic!("{item} : a table, not {other:?}"),
    }
}

/// The column an item reads its rows by, as it was noted in it.
fn key(item: &Document) -> Option<&str> {
    item.get_str("t_key").ok()
}

/// The name of the table the column of an item is in, as its target says it.
fn source(target: &Target) -> Option<&str> {
    target.source.as_deref().and_then(|schema| schema.get_str("collectionName").ok())
}

/// The tables of places, in MySQL : a city is in a state, a state in a country. Each primary key has a name of its own,
/// and no reference names the column it refers to, but `capital`.
fn places() -> Vec<Kept> {
    vec![
        (
            "mysql",
            "geo",
            "countries",
            doc! { "iso": { "__type": "string", "isPrimaryKey": true }, "name": { "__type": "string" } },
        ),
        (
            "mysql",
            "geo",
            "states",
            doc! {
                "state_code": { "__type": "string", "isPrimaryKey": true },
                "name": { "__type": "string" },
                "country": { "__type": "string", "table": "countries" },
                "capital": { "__type": "string", "table": "cities", "column": "city_name" },
            },
        ),
        (
            "mysql",
            "geo",
            "cities",
            doc! {
                "city_id": { "__type": "number", "isPrimaryKey": true },
                "city_name": { "__type": "string" },
                "state": { "__type": "string", "table": "states" },
                "address": { "street": { "__type": "string" }, "state": { "__type": "string", "table": "states" } },
                "stops": [{ "minutes": { "__type": "number" }, "state": { "__type": "string", "table": "states" } }],
                "ghost": { "__type": "string", "table": "nowhere" },
            },
        ),
    ]
}

/// The tables of a shop, in MongoDB : categories under categories, the products of a category, the offers whose two
/// columns refer to the categories, and the ads which refer to the categories of another database.
fn shop() -> Vec<Kept> {
    let id = || doc! { "__type": "objectId", "isPrimaryKey": true };
    let to = |table: &str| doc! { "__type": "objectId", "collection": table };
    let virtual_of = |table: &str| doc! { "__type": "objectId", "isVirtualField": true, "collection": table };
    vec![
        (
            "mongo",
            "shop",
            "categories",
            doc! {
                "_id": id(),
                "name": { "__type": "string" },
                "parent_category": to("categories"),
                "children": virtual_of("categories"),
                "products": virtual_of("products"),
                "offers": virtual_of("offers"),
                "ads": virtual_of("ads"),
                "linked": {
                    "__type": "objectId", "isVirtualField": true, "collection": "offers",
                    "s_columnVirtualLinker": "name", "t_columnVirtualLinker": "from_category",
                },
            },
        ),
        (
            "mongo",
            "shop",
            "products",
            // A virtual field which names the categories is no column of the rows which refers to them.
            doc! { "_id": id(), "name": { "__type": "string" }, "category": to("categories"), "same": virtual_of("categories") },
        ),
        (
            "mongo",
            "shop",
            "offers",
            doc! { "_id": id(), "category": to("categories"), "from_category": to("categories") },
        ),
        (
            "mongo",
            "shop",
            "ads",
            doc! { "_id": id(), "category": { "__type": "objectId", "database": "elsewhere", "collection": "categories" } },
        ),
        ("mongo", "elsewhere", "categories", doc! { "_id": id() }),
    ]
}

#[tokio::test]
async fn a_reference_at_the_end_of_a_path_is_read_by_the_primary_key_of_the_table_it_refers_to() {
    let Some((app, _root)) = crate::testing::app_on_store_with("deep_keys_of_paths", &[]).await else { return };
    let account = account(&app, places()).await;
    let am = request_for(&app, &account, "mysql", "geo", "cities").await;

    // The first level : the key of the states, found when their rows are asked for.
    let (mut item, target) = prepared(&app, &am, doc! { "s_key": "state" }, None).await;
    assert_eq!((target.collection.as_str(), key(&item), source(&target)), ("states", None, Some("cities")));
    let asking = asking_of(&app, &am, &Document::new(), &mut item, &target, None).await.expect("asked");
    assert_eq!((asking.column.as_str(), key(&item)), ("state_code", Some("state_code")));

    // The country of the state, below the item of the state or by a path of two steps : the key of the countries. (It
    // was the key of the table the reference is in, the states : a column the countries do not have, `AM_00066`.)
    for (initial_key, source_key) in [(Some("state"), "country"), (None, "state.country")] {
        let (mut item, target) = prepared(&app, &am, doc! { "s_key": source_key }, initial_key).await;
        assert_eq!(
            (target.collection.as_str(), key(&item), source(&target)),
            ("countries", Some("iso"), Some("states")),
            "{initial_key:?} {source_key}"
        );
        assert_eq!(item.get_str("lastSuccessfulPath").ok(), Some("state"));
        let asking = asking_of(&app, &am, &Document::new(), &mut item, &target, None).await.expect("asked");
        assert_eq!(asking.column, "iso");
        // The key is read with the rows.
        let select = asking.body.get_document("select").expect("a select");
        assert!(select.contains_key("iso"), "{select}");
    }

    // Through an object of the row, and through the objects of a list : the key of the states.
    for source_key in ["address.state", "stops.state"] {
        let (item, target) = prepared(&app, &am, doc! { "s_key": source_key }, None).await;
        assert_eq!(
            (target.collection.as_str(), key(&item), source(&target)),
            ("states", Some("state_code"), Some("cities")),
            "{source_key}"
        );
    }

    // Three steps, back to the table of the request on the way : the key of the states again.
    let (item, target) = prepared(&app, &am, doc! { "s_key": "state.capital.state" }, None).await;
    assert_eq!(
        (target.collection.as_str(), key(&item), source(&target)),
        ("states", Some("state_code"), Some("cities"))
    );
    assert_eq!(item.get_str("lastSuccessfulPath").ok(), Some("state.capital"));

    // The column the schema names counts before the key, and the one the item names before both.
    let (item, _) = prepared(&app, &am, doc! { "s_key": "capital" }, Some("state")).await;
    assert_eq!(key(&item), Some("city_name"));
    let (item, _) = prepared(&app, &am, doc! { "s_key": "capital", "t_key": "city_id" }, Some("state")).await;
    assert_eq!(key(&item), Some("city_id"));
    let (item, _) = prepared(&app, &am, doc! { "s_key": "country", "t_key": "name" }, Some("state")).await;
    assert_eq!(key(&item), Some("name"));
    // A column the table does not have is an error for the client.
    let mut item = doc! { "s_key": "country", "t_key": "nope" };
    let ready = prepare(&app, &am, &mut item, Some("state")).await;
    let Err(Thrown::Errors(errors)) = ready.checked else { panic!("a column the countries do not have is refused") };
    assert_eq!(errors[0].get_str("field").ok(), Some("nope"));

    // What an item names of its table counts : the path is not followed.
    let given = doc! { "s_key": "country", "t_instance": "mysql", "t_db": "geo", "t_col": "states" };
    let (item, target) = prepared(&app, &am, given, Some("state")).await;
    assert_eq!((target.collection.as_str(), key(&item)), ("states", None));

    crate::testing::drop_database(&app).await;
}

#[tokio::test]
async fn a_virtual_field_links_its_rows_by_the_primary_key_and_the_one_column_which_refers_back() {
    let Some((app, _root)) = crate::testing::app_on_store_with("deep_keys_of_virtual_fields", &[]).await else {
        return;
    };
    let account = account(&app, shop()).await;
    let am = request_for(&app, &account, "mongo", "shop", "categories").await;
    let owned = |found: (Option<&str>, Option<&str>)| (found.0.map(str::to_owned), found.1.map(str::to_owned));

    // Nothing names the columns : the key of the category, and the one column of the other table which refers to it.
    // Two columns which refer to it, or a column which refers to the categories of another database : not known.
    let fields =
        [("children", Some("parent_category")), ("products", Some("category")), ("offers", None), ("ads", None)];
    for (field, linker) in fields {
        let (mut item, target) = prepared(&app, &am, doc! { "s_key": field }, None).await;
        assert!(is_virtual(&target), "{field}");
        let found = virtual_linkers(&app, &mut item, &target).await;
        assert_eq!(found, owned((Some("_id"), linker)), "{field}");
        // What was found is noted in the item, for the next bunch of rows of a stream.
        assert_eq!(item.get_str("s_keyColumnVirtualLinker").ok(), Some("_id"), "{field}");
        assert_eq!(item.get_str("t_keyColumnVirtualLinker").ok(), linker, "{field}");
    }

    // What the schema names counts first, and what the item names before it : nothing is noted then.
    let (mut item, target) = prepared(&app, &am, doc! { "s_key": "linked" }, None).await;
    assert_eq!(virtual_linkers(&app, &mut item, &target).await, owned((Some("name"), Some("from_category"))));
    assert!(!item.contains_key("s_keyColumnVirtualLinker") && !item.contains_key("t_keyColumnVirtualLinker"));
    let given = doc! { "s_key": "offers", "s_keyColumnVirtualLinker": "name", "t_keyColumnVirtualLinker": "category" };
    let (mut item, target) = prepared(&app, &am, given, None).await;
    assert_eq!(virtual_linkers(&app, &mut item, &target).await, owned((Some("name"), Some("category"))));
    let given = doc! { "s_key": "offers", "t_keyColumnVirtualLinker": "from_category" };
    let (mut item, target) = prepared(&app, &am, given, None).await;
    assert_eq!(virtual_linkers(&app, &mut item, &target).await, owned((Some("_id"), Some("from_category"))));

    // A virtual field below a reference : the table it is in is the one the reference refers to.
    for (initial_key, source_key) in [(Some("parent_category"), "children"), (None, "parent_category.children")] {
        let (mut item, target) = prepared(&app, &am, doc! { "s_key": source_key }, initial_key).await;
        assert!(is_virtual(&target), "{source_key}");
        assert_eq!(
            (source(&target), item.get_str("lastSuccessfulPath").ok()),
            (Some("categories"), Some("parent_category"))
        );
        let found = virtual_linkers(&app, &mut item, &target).await;
        assert_eq!(found, owned((Some("_id"), Some("parent_category"))), "{source_key}");
    }
    // The products of the category of a product.
    let of_products = request_for(&app, &account, "mongo", "shop", "products").await;
    let (mut item, target) = prepared(&app, &of_products, doc! { "s_key": "category.products" }, None).await;
    assert_eq!(source(&target), Some("categories"));
    assert_eq!(virtual_linkers(&app, &mut item, &target).await, owned((Some("_id"), Some("category"))));

    crate::testing::drop_database(&app).await;
}

#[tokio::test]
async fn the_paths_through_an_item_go_on_in_the_table_it_refers_to() {
    let Some((app, _root)) = crate::testing::app_on_store_with("deep_keys_of_selects", &[]).await else { return };
    let account = account(&app, places()).await;
    let am = request_for(&app, &account, "mysql", "geo", "cities").await;
    let cities = am.schema.clone().expect("a schema");

    // `state.country` after `state`, which selects some columns of the states : `country` is a column of the states.
    // (It was looked for among the columns of the cities, and the states were read without it.)
    let state = doc! { "s_key": "state", "select": "name" };
    assert_eq!(path_in_schema(&app, &am, Some(&state), &cities, "country").await.expect("found"), "country");
    // A path which goes on further keeps the column of the states.
    assert_eq!(path_in_schema(&app, &am, Some(&state), &cities, "capital.state").await.expect("found"), "capital");
    // An item which names its table : that one.
    let named = doc! { "s_key": "state", "t_col": "countries" };
    assert_eq!(path_in_schema(&app, &am, Some(&named), &cities, "iso").await.expect("found"), "iso");
    // A reference to a table without a schema : the table of the item itself, as before. Its turn says what is wrong.
    let ghost = doc! { "s_key": "ghost" };
    assert_eq!(path_in_schema(&app, &am, Some(&ghost), &cities, "city_name").await.expect("found"), "city_name");

    // The query of the cities : the item of the state notes what the item after it reads, and its rows are read with it.
    let mut query = doc! { "deep": [{ "s_key": "state", "select": "name" }, "state.country"] };
    let mut projection = doc! { "city_name": 1 };
    select_for_deep(&app, &am, Some(&*cities), &mut query, &mut projection).await.expect("selected");
    assert!(projection.contains_key("state"), "{projection}");
    let mut first = query
        .get_array("deep")
        .ok()
        .and_then(|items| items.first())
        .and_then(Bson::as_document)
        .cloned()
        .expect("the item of the state");
    assert_eq!(first.get_document("selectFromNextDeep").ok(), Some(&doc! { "country": 1 }));
    let states = context::schema(&app, API_PATH, "mysql", "geo", "states").await.expect("read").expect("a schema");
    let select = select_of(&app, &am, &mut first, Some(&*states), Some(Family::Sql), Some("state_code")).await;
    let Ok(Bson::Document(select)) = select else { panic!("a select : {select:?}") };
    let mut selected: Vec<&str> = select.keys().map(String::as_str).collect();
    selected.sort_unstable();
    assert_eq!(selected, ["country", "name", "state_code"]);

    // A query which selects nothing of its own : the first level of its `deep` is noted all the same.
    let mut deep = bson!([{ "s_key": "state", "select": "name" }, "state.country", { "s_key": "address.state" }]);
    note_selected_through(&app, &am, &mut deep).await;
    assert_eq!(
        deep,
        bson!([
            { "s_key": "state", "select": "name", "selectFromNextDeep": { "country": 1 } },
            "state.country",
            { "s_key": "address.state", "selectFromNextDeep": {} },
        ])
    );
    // Again, as for the next bunch of rows of a stream : the same.
    let noted = deep.clone();
    note_selected_through(&app, &am, &mut deep).await;
    assert_eq!(deep, noted);
    // Nothing to note : an item which selects everything, names, an item which nothing goes through.
    for asked in [
        bson!([{ "s_key": "state" }, "state.country"]),
        bson!("state, state.country"),
        bson!([{ "s_key": "state", "select": "name" }, "address.state", "stateless.country"]),
    ] {
        let mut deep = asked.clone();
        note_selected_through(&app, &am, &mut deep).await;
        assert_eq!(deep, asked);
    }

    crate::testing::drop_database(&app).await;
}

#[test]
fn a_table_is_the_same_by_its_schema_or_by_its_names() {
    assert_eq!((plain_table("dbo.orders"), plain_table("orders")), ("orders", "orders"));
    let named = |database: &str, table: &str| {
        doc! { "instanceName": "mysql", "databaseName": database, "collectionName": table }
    };
    // The name of a database is found in any case, as a schema is looked up.
    assert!(is_same_table(&named("Shop", "orders"), &named("shop", "orders")));
    assert!(!is_same_table(&named("shop", "orders"), &named("shop", "Orders")));
    assert!(!is_same_table(&named("shop", "orders"), &named("other", "orders")));
    // Two schemas kept : the same one by its id.
    let kept = |id: ObjectId| {
        let mut schema = named("shop", "orders");
        schema.insert("_id", id);
        schema
    };
    let id = ObjectId::new();
    assert!(is_same_table(&kept(id), &kept(id)));
    assert!(!is_same_table(&kept(id), &kept(ObjectId::new())));
}

#[tokio::test]
async fn a_virtual_field_whose_tables_are_not_known_is_not_linked() {
    // No database : nothing here asks for a schema.
    let (app, _root) = crate::testing::app().await;
    let property = bson!({ "__type": "number", "isVirtualField": true, "collection": "orders" });
    let target = Target {
        api_path: API_PATH.to_owned(),
        instance: "mongo".to_owned(),
        database: "shop".to_owned(),
        collection: "orders".to_owned(),
        column: None,
        schema: None,
        property: Some(property),
        source: None,
    };
    let mut item = doc! { "s_key": "orders" };
    assert_eq!(virtual_linkers(&app, &mut item, &target).await, (None, None));
    assert_eq!(item, doc! { "s_key": "orders" });

    // The table of the field is known : its key. The rows of the field have no schema : the column which refers back
    // is not known.
    let customers = doc! {
        "instanceName": "mongo", "databaseName": "shop", "collectionName": "customers",
        "properties": { "code": { "__type": "string", "isPrimaryKey": true } },
    };
    let target = Target { source: Some(Arc::new(customers)), ..target };
    assert_eq!(virtual_linkers(&app, &mut item, &target).await, (Some("code".to_owned()), None));
    // A schema of the rows without a column which names the customers : nothing is looked up.
    let orders = doc! {
        "instanceName": "mongo", "databaseName": "shop", "collectionName": "orders",
        "properties": { "_id": { "__type": "objectId" }, "buyer": { "__type": "string", "collection": "people" } },
    };
    let target = Target { schema: Some(Arc::new(orders)), ..target };
    let mut item = doc! { "s_key": "orders" };
    assert_eq!(virtual_linkers(&app, &mut item, &target).await, (Some("code".to_owned()), None));
}
