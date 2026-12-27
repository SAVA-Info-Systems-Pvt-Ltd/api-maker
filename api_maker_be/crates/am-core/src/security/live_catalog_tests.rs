use super::*;

fn orders() -> LiveTables {
    let column = |table: &str, name: &str, required: i32, kind: &str| {
        doc! { "of_schema": "public", "of_table": table, "name": name, "required": required, "type": kind }
    };
    let key = |table: &str, name: &str, kind: &str, of_key: &str, to: Option<&str>| {
        let mut row = doc! { "of_schema": "public", "of_table": table, "name": name, "kind": kind, "of_key": of_key };
        if let Some(to) = to {
            row.extend(doc! { "to_schema": "public", "to_table": to });
        }
        row
    };
    tables_from(
        &[
            column("orders", "id", 1, "INTEGER"),
            column("orders", "customer_id", 1, "integer"),
            column("orders", "number", 0, "text"),
            column("customers", "id", 1, "integer"),
            column("customers", "email", 1, "text"),
            column("shares", "order_id", 1, "integer"),
            column("shares", "customer_id", 1, "integer"),
        ],
        &[
            key("orders", "id", "P", "1", None),
            key("orders", "customer_id", "R", "2", Some("customers")),
            key("orders", "customer_id", "I", "3", None),
            key("customers", "email", "U", "4", None),
            // A key of two columns makes none of them unique.
            key("shares", "order_id", "P", "5", None),
            key("shares", "customer_id", "P", "5", None),
            key("hidden", "id", "P", "6", None),
        ],
    )
}

#[test]
fn the_rows_of_a_catalog_become_its_tables() {
    let tables = orders();
    assert_eq!(tables.len(), 3, "a table whose columns are not told is none");
    let texts = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect::<Vec<_>>();
    let orders = &tables["public.orders"];
    assert_eq!(orders.columns, texts(&["id", "customer_id", "number"]));
    assert_eq!(orders.required, texts(&["id", "customer_id"]));
    assert_eq!((orders.primary_key.as_deref(), &orders.unique), (Some("id"), &texts(&["id"])));
    assert_eq!(orders.indexed, texts(&["id", "customer_id"]));
    assert_eq!(orders.relations, [("customer_id".to_owned(), "public.customers".to_owned())]);
    assert_eq!(orders.types[0], ("id".to_owned(), "integer".to_owned()));
    assert_eq!(tables["public.customers"].unique, texts(&["email"]));
    let shares = &tables["public.shares"];
    assert!(shares.unique.is_empty() && shares.primary_key.is_none());
}

/// A collection without a schema gets all of it ; one with a schema keeps what the schema says, and gets the relation it
/// leaves out.
#[test]
fn a_collection_is_completed_by_its_database() {
    let tables = orders();
    let mut without = doc! { "collectionName": "public.orders", "hasSchema": false, "columns": [], "relations": [] };
    complete(&mut without, &tables["public.orders"]);
    let known = super::super::rules::Collection::of(&without);
    assert_eq!(known.columns.len(), 3);
    assert_eq!(known.primary_key.as_deref(), Some("id"));
    assert_eq!(known.relations, [("customer_id".to_owned(), "public.customers".to_owned())]);
    assert_eq!((known.required.len(), known.indexed.len(), known.links.len()), (2, 2, 1));
    // The schema calls its key otherwise, and knows no column `number` : what it says stays.
    let mut with = doc! {
        "collectionName": "public.orders", "hasSchema": true, "columns": ["id", "customer_id"], "primaryKey": "customer_id",
        "relations": [], "links": [], "uniqueColumns": ["customer_id"],
    };
    complete(&mut with, &tables["public.orders"]);
    let known = super::super::rules::Collection::of(&with);
    assert_eq!((known.columns.len(), known.primary_key.as_deref()), (2, Some("customer_id")));
    assert_eq!(known.relations, [("customer_id".to_owned(), "public.customers".to_owned())]);
    assert_eq!(known.unique, ["customer_id", "id"]);
    // A relation the schema has already is not told twice.
    let mut told = doc! {
        "collectionName": "public.orders", "hasSchema": true, "columns": ["customer_id"],
        "relations": [{ "column": "customer_id", "targetCollection": "clients" }],
        "links": [{ "field": "customer_id", "isVirtual": false, "targetCollection": "clients" }],
    };
    complete(&mut told, &tables["public.orders"]);
    let known = super::super::rules::Collection::of(&told);
    assert_eq!(known.relations, [("customer_id".to_owned(), "clients".to_owned())]);
}

#[test]
fn only_the_databases_a_group_reaches_are_asked() {
    let group = |flags: Document, lists: Document| doc! { "apisRegex": flags, "queryParams": lists };
    let of_shop = [group(doc! {}, doc! { "instanceNames": ["sql"], "databaseNames": ["sql:shop"] })];
    assert!(is_reached(&of_shop, "sql", "shop"));
    assert!(!is_reached(&of_shop, "sql", "archive") && !is_reached(&of_shop, "other", "shop"));
    let of_instance = [group(doc! { "allDatabases": true }, doc! { "instanceNames": ["sql"] })];
    assert!(is_reached(&of_instance, "sql", "archive") && !is_reached(&of_instance, "other", "shop"));
    assert!(is_reached(&[group(doc! { "allInstances": true }, doc! {})], "any", "db"));
    assert!(!is_reached(&[], "sql", "shop"));
}

#[test]
fn every_kind_of_database_in_sql_is_asked_and_mongodb_is_not() {
    for kind in ["POSTGRE_SQL_DB", "MYSQL_DB", "MARIA_DB"] {
        let asked = questions(kind, "sh'op").unwrap_or_else(|| panic!("{kind}"));
        assert_eq!(asked.keys.len(), 2, "{kind}");
        // The name of a database is a value of the statement, never a part of it.
        assert!(!format!("{} {}", asked.columns, asked.keys.join(" ")).contains("sh'op"), "{kind}");
    }
    assert!(questions("MONGO_DB", "shop").is_none());
}

#[test]
fn the_databases_of_a_server_itself_are_told_apart() {
    for (kind, own, of_persons) in [
        ("MONGO_DB", "admin", "shop"),
        ("POSTGRE_SQL_DB", "template1", "postgres"),
        ("MYSQL_DB", "INFORMATION_SCHEMA", "mysql_shop"),
        ("MARIA_DB", "sys", "test"),
    ] {
        assert!(is_of_the_server(kind, own) && !is_of_the_server(kind, of_persons), "{kind}");
    }
    assert!(!is_of_the_server("POSTGRE_SQL_DB", "sys"));
}

/// A table no schema describes, in a real database of each kind : its foreign key says whose the rows are, and the fix the
/// report suggests goes by that column.
async fn a_table_without_a_schema(name: &str, kind: &'static str, variable: &str) {
    use crate::instance::row_owner_live_tests::Site;
    let Some(site) = Box::pin(Site::open(name, kind, variable)).await else { return };
    site.without_schemas().await;
    let user = site
        .app
        .find_one(crate::app::collection::USERS, doc! { "_id": site.account })
        .await
        .expect("read")
        .expect("the account");
    let report = Box::pin(super::super::scan::scan(&site.app, &user, "tester", None, Vec::new(), &doc! {})).await;
    let report = report.expect("a scan").report;
    let text = |document: &Document, name: &str| document.get_str(name).unwrap_or_default().to_owned();
    let findings: Vec<&Document> =
        report.get_array("findings").expect("findings").iter().filter_map(Bson::as_document).collect();
    let about = |table: &str| {
        let is_of = |finding: &&&Document| {
            finding.get_document("target").is_ok_and(|target| text(target, "collectionName") == table)
                && text(finding, "type") == "ROW_SCOPE_MISSING"
        };
        findings.iter().find(is_of).map(|finding| (*finding).clone())
    };
    let shown: Vec<String> =
        findings.iter().map(|finding| format!("{} {}", text(finding, "severity"), text(finding, "key"))).collect();
    let listed: Vec<String> = report
        .get_document("scope")
        .and_then(|scope| scope.get_array("instances"))
        .expect("the instances")
        .iter()
        .filter_map(|instance| instance.as_document()?.get_array("databases").ok())
        .flat_map(|databases| databases.iter().map(to_text))
        .collect();
    assert!(listed.contains(&site.database), "{kind} : {listed:?}");
    assert!(!listed.iter().any(|database| is_of_the_server(kind, database)), "{kind} : {listed:?}");
    let orders = about(&site.table("orders"))
        .unwrap_or_else(|| panic!("{kind} : {shown:?} {:?} {:?}", report.get("warnings"), report.get("scope")));
    let database = site.database.clone();
    site.close().await;
    assert_eq!(text(&orders, "severity"), "CRITICAL", "{kind} {database} : {orders}");
    let owner = |action: &Document| {
        action.get_document("params").ok().and_then(|params| params.get_str("ownerColumn").ok()).map(str::to_owned)
    };
    let suggested: Vec<String> =
        orders.get_array("actions").expect("actions").iter().filter_map(Bson::as_document).filter_map(owner).collect();
    assert!(!suggested.is_empty() && suggested.iter().all(|column| column == "customer_id"), "{kind} : {orders}");
}

macro_rules! in_each {
    ($($test:ident $kind:literal $variable:literal),* $(,)?) => {
        $(#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
        async fn $test() {
            Box::pin(a_table_without_a_schema(stringify!($test), $kind, $variable)).await;
        })*
    };
}

in_each! {
    no_schema_mysql "MYSQL_DB" "AM_TEST_MYSQL",
    no_schema_percona "MYSQL_DB" "AM_TEST_PERCONA",
    no_schema_tidb "MYSQL_DB" "AM_TEST_TIDB",
    no_schema_maria "MARIA_DB" "AM_TEST_MARIADB",
    no_schema_pg "POSTGRE_SQL_DB" "AM_TEST_POSTGRESQL",
}

/// A server with a database the login of an instance may not open : PostgreSQL leaves it out of its list, as nobody reaches it
/// through this instance. The others are listed, and their tables looked at.
async fn beside_a_closed_database(name: &str, kind: &'static str, variable: &str) {
    use crate::instance::row_owner_live_tests::Site;
    let Some(mut site) = Box::pin(Site::open(name, kind, variable)).await else { return };
    site.without_schemas().await;
    let closed = site.reads_beside_a_closed_database().await;
    let user = site
        .app
        .find_one(crate::app::collection::USERS, doc! { "_id": site.account })
        .await
        .expect("read")
        .expect("the account");
    let report = Box::pin(super::super::scan::scan(&site.app, &user, "tester", None, Vec::new(), &doc! {})).await;
    let (database, orders) = (site.database.clone(), site.table("orders"));
    // The databases as the panel lists them, with their sizes.
    let instance = site
        .app
        .find_one(crate::app::collection::INSTANCES, doc! { "user": site.account, "name": "db" })
        .await
        .expect("read")
        .expect("the instance");
    let reached = crate::sites::instances::reach(&site.app, &user, instance, "", "").await;
    let (am, engine) = reached.expect("the server");
    let sized = engine.catalog().databases_with_stats(&site.app, &am).await;
    site.close().await;
    let sized = sized.expect("the databases with their sizes");
    let size_of = |name: &str| {
        sized.iter().find(|found| found.get_str("db").ok() == Some(name)).and_then(|found| found.get("storageSize"))
    };
    assert!(size_of(&database).and_then(Bson::as_str).is_some_and(|size| size.ends_with('B')), "{kind} : {sized:?}");
    assert_eq!(size_of(&closed), None, "{kind} : {sized:?}");
    let report = report.expect("a scan").report;
    let scope = report.get_document("scope").expect("a scope");
    let texts = |of: &Document, name: &str| -> Vec<String> {
        of.get_array(name).map(|items| items.iter().map(to_text).collect()).unwrap_or_default()
    };
    let warnings = texts(scope, "warnings");
    let instance = scope.get_array("instances").expect("the instances")[0].as_document().expect("the instance");
    let listed = texts(instance, "databases");
    assert!(listed.contains(&database) && !listed.contains(&closed), "{kind} : {listed:?} {warnings:?}");
    assert_eq!(instance.get_bool("reachable").ok(), Some(true), "{kind} : {instance}");
    assert!(!warnings.iter().any(|warning| warning.contains(&closed)), "{kind} : {warnings:?}");
    let is_found =
        report.get_array("findings").expect("findings").iter().filter_map(Bson::as_document).any(|finding| {
            finding.get_str("type").ok() == Some("ROW_SCOPE_MISSING")
                && finding.get_document("target").is_ok_and(|target| {
                    target.get_str("databaseName").ok() == Some(database.as_str())
                        && target.get_str("collectionName").ok() == Some(orders.as_str())
                })
        });
    assert!(is_found, "{kind} : the table of the open database is looked at : {report}");
}

macro_rules! in_each_beside_a_closed_one {
    ($($test:ident $kind:literal $variable:literal),* $(,)?) => {
        $(#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
        async fn $test() {
            Box::pin(beside_a_closed_database(stringify!($test), $kind, $variable)).await;
        })*
    };
}

in_each_beside_a_closed_one! {
    closed_pg "POSTGRE_SQL_DB" "AM_TEST_POSTGRESQL",
}
