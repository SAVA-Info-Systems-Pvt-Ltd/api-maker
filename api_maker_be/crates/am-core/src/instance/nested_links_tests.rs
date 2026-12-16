//! Which columns a master save links the rows of a virtual field to their row by, when the schema of the field names
//! less than both : the primary key of the table of the row, and the one column of the table of the rows which refers
//! back to that table, as `deep` reads the rows back. A column which can not be found is an error for the client which
//! says what to name, and nothing is saved.
//!
//! The schemas are kept in API Maker's own database, as the panel keeps them, and no table is read : the test needs
//! `AM_TEST_MONGODB`, and passes without doing anything without it.
//!
//! ```sh
//! AM_TEST_MONGODB='mongodb://127.0.0.1:27197/am_test_all?replicaSet=rs0&directConnection=true' \
//! CARGO_PROFILE_DEV_CODEGEN_BACKEND=llvm cargo test -p am-core --lib instance::nested::links_tests
//! ```

use bson::{Document, doc};

use super::*;
use crate::instance::deep::keys_tests::{Kept, account, request_for};
use crate::saving::Transactions;

/// The tables of a shop : orders in MongoDB with the fields of their other rows, categories under categories, and
/// customers in MySQL whose key has a name of its own.
fn shop() -> Vec<Kept> {
    let id = || doc! { "__type": "objectId", "isPrimaryKey": true };
    let to = |table: &str| doc! { "__type": "objectId", "collection": table };
    let virtual_of = |table: &str| doc! { "__type": "objectId", "isVirtualField": true, "collection": table };
    vec![
        (
            "mongo",
            "shop",
            "orders",
            doc! {
                "_id": id(),
                "number": { "__type": "number" },
                "customer": to("customers"),
                // Nothing named : the key of the order, and the one column of the items which refers to the orders.
                "items": virtual_of("order_items"),
                // Both named.
                "notes": {
                    "__type": "number", "isVirtualField": true, "collection": "order_notes",
                    "s_columnVirtualLinker": "number", "t_columnVirtualLinker": "order_number",
                },
                // One named : the other one is found.
                "tags": {
                    "__type": "objectId", "isVirtualField": true, "collection": "order_tags",
                    "t_columnVirtualLinker": "of_order",
                },
                "codes": {
                    "__type": "number", "isVirtualField": true, "collection": "order_items",
                    "s_columnVirtualLinker": "number",
                },
                // Two columns of the rows refer to the orders, or none : not known.
                "history": virtual_of("order_history"),
                "strays": virtual_of("strays"),
                // The rows have no schema : not known.
                "unknown": virtual_of("nowhere"),
                // The rows are in another database.
                "archived": {
                    "__type": "objectId", "isVirtualField": true, "database": "archive", "collection": "order_items",
                },
                // Below an object of the row.
                "delivery": { "stops": virtual_of("order_stops") },
            },
        ),
        ("mongo", "shop", "order_items", doc! { "_id": id(), "name": { "__type": "string" }, "order": to("orders") }),
        ("mongo", "shop", "order_notes", doc! { "_id": id(), "order_number": { "__type": "number" } }),
        // The column the field names, and a column which refers to the orders : the field says which.
        (
            "mongo",
            "shop",
            "order_tags",
            doc! { "_id": id(), "of_order": { "__type": "objectId" }, "order": to("orders") },
        ),
        ("mongo", "shop", "order_history", doc! { "_id": id(), "order": to("orders"), "previous_order": to("orders") }),
        ("mongo", "shop", "strays", doc! { "_id": id(), "customer": to("customers") }),
        (
            "mongo",
            "shop",
            "order_stops",
            // A virtual field which names the orders is no column which refers to them.
            doc! { "_id": id(), "order": to("orders"), "same": virtual_of("orders") },
        ),
        (
            "mongo",
            "archive",
            "order_items",
            doc! { "_id": id(), "order": { "__type": "objectId", "database": "shop", "collection": "orders" } },
        ),
        // A table of the same name in another database is another table.
        ("mongo", "archive", "orders", doc! { "_id": id() }),
        (
            "mongo",
            "shop",
            "categories",
            doc! { "_id": id(), "name": { "__type": "string" }, "parent": to("categories"), "children": virtual_of("categories") },
        ),
        (
            "mysql",
            "sales",
            "customers",
            doc! {
                "customer_code": { "__type": "string", "isPrimaryKey": true },
                "name": { "__type": "string" },
                "orders": { "__type": "string", "isVirtualField": true, "table": "orders" },
            },
        ),
        (
            "mysql",
            "sales",
            "orders",
            doc! { "order_id": { "__type": "number", "isPrimaryKey": true }, "customer": { "__type": "string", "table": "customers" } },
        ),
        // A table without a key.
        (
            "mysql",
            "sales",
            "logs",
            doc! { "message": { "__type": "string" }, "entries": { "__type": "number", "isVirtualField": true, "table": "orders" } },
        ),
    ]
}

/// What the schema of a request says about a field, at a path of names.
fn property_of(am: &AmData, path: &str) -> Document {
    let mut node = am.schema.as_deref().and_then(|schema| schema.get_document("properties").ok()).cloned();
    for name in path.split('.') {
        node = node.and_then(|properties| properties.get_document(name).ok().cloned());
    }
    node.unwrap_or_else(|| panic!("no field {path}"))
}

/// The columns the rows of a field of the table of `am` link by, or the message of the error.
async fn linked(app: &Arc<App>, am: &AmData, field: &str) -> Result<(String, String), String> {
    let (headers, query) = (Document::new(), Document::new());
    let transactions = Arc::new(Transactions::default());
    let saving = Saving { app, am, headers: &headers, query: &query, transactions: &transactions, saved: None };
    match linkers(&saving, field, &property_of(am, field)).await {
        Ok(columns) => Ok(columns),
        Err(Thrown::Errors(errors)) => {
            assert_eq!(errors.len(), 1, "{errors:?}");
            assert_eq!(errors[0].get_str("field").ok(), Some(field), "{errors:?}");
            assert_eq!(errors[0].get_i32("code").ok(), Some(status::BAD_REQUEST), "{errors:?}");
            Err(errors[0].get_str("message").unwrap_or_default().to_owned())
        }
        Err(other) => panic!("{field} : {other:?}"),
    }
}

#[tokio::test]
async fn the_rows_of_a_virtual_field_are_linked_by_what_the_schema_names_else_as_deep_reads_them() {
    let Some((app, _root)) = crate::testing::app_on_store_with("nested_virtual_links", &[]).await else { return };
    let account = account(&app, shop()).await;
    let orders = request_for(&app, &account, "mongo", "shop", "orders").await;
    let both = |by: &str, to: &str| Ok((by.to_owned(), to.to_owned()));

    // Nothing named : the key of the order, and the column of the items which refers to the orders.
    assert_eq!(linked(&app, &orders, "items").await, both("_id", "order"));
    // What the schema names counts, alone or with what is found.
    assert_eq!(linked(&app, &orders, "notes").await, both("number", "order_number"));
    assert_eq!(linked(&app, &orders, "tags").await, both("_id", "of_order"));
    assert_eq!(linked(&app, &orders, "codes").await, both("number", "order"));
    // In another database : the column which refers to the orders of this one.
    assert_eq!(linked(&app, &orders, "archived").await, both("_id", "order"));
    // Below an object of the row : the same.
    assert_eq!(linked(&app, &orders, "delivery.stops").await, both("_id", "order"));

    // Two columns which refer to the orders, none, or no schema of the rows : the column to name is said.
    let history = linked(&app, &orders, "history").await.expect_err("two columns refer to the orders");
    assert_eq!(
        history,
        "The rows of the virtual field 'history' can not be linked to their row of 'orders' : it is not known which \
         column of 'order_history' holds the '_id' of 'orders'. Name it with 't_columnVirtualLinker'."
    );
    for (field, table) in [("strays", "strays"), ("unknown", "nowhere")] {
        let message = linked(&app, &orders, field).await.expect_err(field);
        assert!(message.contains(&format!("which column of '{table}' holds the '_id' of 'orders'")), "{message}");
    }

    // Categories under categories : the rows of the field go into the table of the row.
    let categories = request_for(&app, &account, "mongo", "shop", "categories").await;
    assert_eq!(linked(&app, &categories, "children").await, both("_id", "parent"));

    // A key with a name of its own, in MySQL.
    let customers = request_for(&app, &account, "mysql", "sales", "customers").await;
    assert_eq!(linked(&app, &customers, "orders").await, both("customer_code", "customer"));
    // A table without a key : the column of the row to link by is to be named.
    let logs = request_for(&app, &account, "mysql", "sales", "logs").await;
    let message = linked(&app, &logs, "entries").await.expect_err("no key");
    assert_eq!(
        message,
        "The rows of the virtual field 'entries' can not be linked to their row of 'logs' : 'logs' has no primary key. \
         Name the column of 'logs' they hold with 's_columnVirtualLinker'."
    );

    crate::testing::drop_database(&app).await;
}
