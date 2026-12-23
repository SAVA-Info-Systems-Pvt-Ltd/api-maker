//! Kept answers which hold what the code of a hook read : an answer goes once a table that code read is written, as it does
//! with the tables its own rows are of. The code runs where code runs : in the server itself, in a sandbox, in the place of
//! an agent. (In the runner of an agent : `crate::native_agent_tests`. On another server : `crate::oldest`.)
//!
//! The tests need a MongoDB and a Redis (`AM_TEST_MONGODB`, `AM_TEST_REDIS`), and Node.js.

use std::sync::Arc;

use am_sandbox::{Called, Calls, There, Wrong};
use bson::{Bson, Document, bson, doc};
use futures_util::future::BoxFuture;

use super::kept_deep_tests::{Keeping, Shop, plain};
use crate::agent::{Asked, MADE_OF, RUN_ELSEWHERE, SYS_ELSEWHERE};
use crate::app::collection;
use crate::consts::InstanceApiKind as K;
use crate::system::SystemApi;

/// Code of an account as the panel stores it. Code which looks at its process runs in a sandbox ; the other one runs in the
/// server itself, when it asks for nothing but rows.
fn code(statements: &str, in_sandbox: bool) -> String {
    let looks = if in_sandbox { "void process.pid; " } else { "" };
    format!("\"use strict\";\nasync function main(g) {{ {looks}{statements} }}\nmodule.exports = main;\n")
}

/// A way code asks for rows of the shop.
struct Way {
    says: &'static str,
    /// What the code asks.
    asks: String,
    /// The tables it is answered from.
    of: &'static [&'static str],
    /// The server itself can run code which asks so.
    in_server: bool,
}

fn ways(database: &str) -> Vec<Way> {
    let of = |table: &str, more: &str| {
        format!("{{ instance: 'mongo', database: '{database}', collection: '{table}', {more} }}")
    };
    let deep = "queryParams: { deep: ['city_id'], sort: { _id: 1 } }";
    let lookup = "aggregateQuery: [{ $sort: { _id: 1 } }, { $lookup: { from: 'customers', localField: '_id', foreignField: 'city_id', as: 'of' } }]";
    let command = "query: { distinct: 'customers', key: 'name' }";
    let way = |says, asks, of, in_server| Way { says, asks, of, in_server };
    vec![
        way("all rows", format!("await g.sys.db.gen.getAllGen({})", of("customers", "")), &["customers"], true),
        way("one row", format!("await g.sys.db.gen.getByIdGen({})", of("customers", "id: 1")), &["customers"], true),
        way("deep", format!("await g.sys.db.getAll({})", of("customers", deep)), &["customers", "cities"], true),
        way(
            "values",
            format!("await g.sys.db.gen.distinctGen({})", of("customers", "distinctField: 'name'")),
            &["customers"],
            true,
        ),
        way(
            "an aggregation",
            format!("await g.sys.db.gen.aggregateGen({})", of("cities", lookup)),
            &["customers", "cities"],
            false,
        ),
        // (The answer of a command says when it was made.)
        way(
            "a statement",
            format!("(await g.sys.system.executeQuery({})).values", {
                format!("{{ instance: 'mongo', database: '{database}', {command} }}")
            }),
            &["customers"],
            false,
        ),
        way(
            "an event",
            "(await g.sys.system.emitEvent('noted', {})).outputArr[0].output".to_owned(),
            &["customers"],
            false,
        ),
    ]
}

impl Shop {
    /// The hooks of the orders are these, and no others.
    async fn hook_orders(&self, before: &[String], after: &[String]) {
        let stored = self.app.meta.database().collection::<Document>(collection::COLLECTION_HOOKS);
        stored.delete_many(doc! { "user": self.account }).await.expect("removed");
        let hooks = doc! {
            "user": self.account, "active": true, "instanceName": "mongo", "databaseName": self.rows.name(),
            "collectionName": "orders", "preHooks": hooks_of(before), "postHooks": hooks_of(after),
        };
        self.store(collection::COLLECTION_HOOKS, vec![hooks]).await;
    }

    async fn orders(&self) -> String {
        self.call("orders", plain(K::Query), Document::new(), bson!({ "sort": { "_id": 1 } })).await
    }

    /// An event whose listener answers with the names of the customers.
    async fn note_customers(&self) {
        let names = "g.sys.db.gen.distinctGen({ instance: 'mongo', database: 'DATABASE', collection: 'customers', distinctField: 'name' })";
        let listener = code(&format!("return await {};", names.replace("DATABASE", self.rows.name())), true);
        let event = doc! {
            "user": self.account, "active": true, "name": "noted",
            "eventListeners": [{ "name": "reads", "apiCodeStrJS": listener }],
        };
        self.store(collection::EVENTS, vec![event]).await;
    }
}

fn hooks_of(codes: &[String]) -> Vec<Bson> {
    codes.iter().map(|code| bson!({ "name": "of the test", "isActive": true, "hookCodeJS": code })).collect()
}

/// A shop whose orders are kept, and no other table. `None` without the servers and the runtime the tests need.
async fn shop_of(name: &str, port: &str) -> Option<Shop> {
    if !crate::testing::has_node() {
        return None;
    }
    let settings = [("AM_SANDBOX_HOST", "local"), ("am__port", port)];
    Shop::open_with(name, Keeping::OnlyThe("orders"), &settings).await
}

async fn close(shop: Shop, port: &str) {
    shop.app.sandboxes.shutdown().await;
    shop.close().await;
    for folder in [format!("sandboxes-{port}"), format!("server-{port}")] {
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join("api-maker").join(folder));
    }
}

/// Every way code reads rows, in a hook which runs after the API and in one which runs before it, in the server itself and in
/// a sandbox : the answer is given again until a table the code read is written.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_answer_goes_with_the_tables_the_code_of_its_hooks_read() {
    const PORT: &str = "47966";
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Some(shop) = shop_of("kept_hooks", PORT).await else { return };
    shop.note_customers().await;
    let mut wrong = Vec::new();
    let mut tried = 0;
    for Way { says, asks, of, in_server } in ways(shop.rows.name()) {
        for in_sandbox in [false, true] {
            if !in_sandbox && !in_server {
                continue;
            }
            for after in [true, false] {
                let what = format!("{says}, in a sandbox {in_sandbox}, after the API {after}");
                let hook = if after {
                    // Every row says what the code found.
                    code(
                        &format!(
                            "const found = JSON.stringify({asks}); for (const row of g.res.output) row.found = found;"
                        ),
                        in_sandbox,
                    )
                } else {
                    // The orders with an id below the length of what it found.
                    code(
                        &format!(
                            "const found = JSON.stringify({asks}); g.req.body.find = {{ name: found.includes('first') ? 'first' : 'second' }};"
                        ),
                        in_sandbox,
                    )
                };
                assert_eq!(crate::lean::known(&hook).is_lean(), !in_sandbox, "{what} : {hook}");
                let hooks = [hook];
                let (before_it, after_it): (&[String], &[String]) = if after { (&[], &hooks) } else { (&hooks, &[]) };
                shop.hook_orders(before_it, after_it).await;
                // (A city has the name `first`, too.)
                if !after && of.len() > 1 {
                    continue;
                }
                for table in of {
                    tried += 1;
                    shop.forget().await;
                    let first = shop.orders().await;
                    // What nobody tells API Maker is not seen, and a table the code does not read leaves the answer.
                    shop.rename_unseen(table, 1, "unseen").await;
                    shop.write("notes", plain(K::UpdateById)).await;
                    if shop.orders().await != first {
                        wrong.push(format!("{what} : not kept"));
                    }
                    shop.fill(table).await;
                    shop.write(table, plain(K::UpdateById)).await;
                    let next = shop.orders().await;
                    shop.forget().await;
                    let truth = shop.orders().await;
                    if truth == first {
                        wrong.push(format!("{what} : {table} shows nowhere : {first}"));
                    }
                    if next != truth {
                        wrong.push(format!("{what} : {table} was written"));
                    }
                    shop.fill(table).await;
                }
            }
        }
    }
    close(shop, PORT).await;
    assert!(wrong.is_empty(), "{} of {tried} : {wrong:#?}", wrong.len());
    assert_eq!(tried, 22);
}

/// What the code of a hook only writes says nothing of its answer, which is kept though its code wrote and stays when somebody
/// else writes that table. The code of a custom API reads what it likes : its answer goes with the tables its settings name.
/// (A hook of a custom API is code of it.)
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_code_only_writes_and_what_a_custom_api_reads_is_no_part_of_an_answer() {
    const PORT: &str = "47967";
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Some(shop) = shop_of("kept_hooks_writes", PORT).await else { return };
    let of = |table: &str, more: &str| {
        format!("{{ instance: 'mongo', database: '{}', collection: '{table}', {more} }}", shop.rows.name())
    };
    // Each run writes another name, and says it : what is said twice was kept.
    let writes = format!(
        "const name = String(process.hrtime.bigint()); const wrote = await g.sys.db.gen.updateByIdGen({}); for (const row of [g.res.output].flat()) row.found = [name, wrote];",
        of("notes", "id: 1, updateData: { name }, returnData: true")
    );
    shop.hook_orders(&[], &[code(&writes, true)]).await;
    let first = shop.orders().await;
    assert!(first.contains("found"), "{first}");
    assert_eq!(shop.orders().await, first, "its own write does not keep it from being kept");
    shop.write("notes", plain(K::UpdateById)).await;
    assert_eq!(shop.orders().await, first, "nothing of the notes was read for it");
    shop.write("orders", plain(K::UpdateById)).await;
    assert_ne!(shop.orders().await, first);

    // One which reads that table before it writes it : its answer is kept too, and goes once somebody else writes the table.
    let reads_and_writes = format!(
        "const notes = await g.sys.db.gen.getAllGen({}); {writes} for (const row of [g.res.output].flat()) row.notes = notes.length;",
        of("notes", "")
    );
    shop.hook_orders(&[], &[code(&reads_and_writes, true)]).await;
    let first = shop.orders().await;
    assert!(first.contains("notes"), "{first}");
    assert_eq!(shop.orders().await, first, "what its own code wrote of the table it read");
    shop.write("notes", plain(K::UpdateById)).await;
    assert_ne!(shop.orders().await, first, "what somebody else wrote of it");

    let reads = format!(
        "const orders = await g.sys.db.gen.getAllGen({}); const customers = await g.sys.db.gen.getAllGen({}); return [String(process.hrtime.bigint()), orders.length, customers.length];",
        of("orders", ""),
        of("customers", "")
    );
    let custom_api = doc! {
        "user": shop.account, "active": true, "name": "report", "path": "/report", "requestMethod": "GET", "enableCaching": true,
        "apiAccessType": "IS_PUBLIC", "functionCodeJS": code(&reads, true),
        "resetCacheOnModificationOf": [format!("DB:mongo:{}:orders", shop.rows.name())],
    };
    shop.store(collection::CUSTOM_APIS, vec![custom_api]).await;
    let ask = async || {
        let request = crate::request::ApiRequest {
            method: "GET".to_owned(),
            url: format!("{}/shop/report", crate::consts::path::CUSTOM_API),
            params: doc! { "apiPath": "shop", "tail": "/report" },
            request_id: uuid::Uuid::new_v4().to_string(),
            ..crate::request::ApiRequest::default()
        };
        match Box::pin(crate::custom::call(&shop.app, request)).await.expect("an answer") {
            crate::instance::Given::Envelope(envelope) => {
                assert_eq!(envelope.get("success"), Some(&Bson::Boolean(true)), "{envelope}");
                am_value::json::to_string(envelope.get("data").unwrap_or(&Bson::Null))
            }
            other => panic!("{other:?}"),
        }
    };
    let first = ask().await;
    assert_eq!(ask().await, first, "kept");
    shop.write("customers", plain(K::UpdateById)).await;
    assert_eq!(ask().await, first, "its settings do not name the customers");
    shop.write("orders", plain(K::UpdateById)).await;
    assert_ne!(ask().await, first, "they name the orders");
    close(shop, PORT).await;
}

/// The hooks of a system API whose answers are kept.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_answer_of_a_system_api_goes_with_the_tables_its_hooks_read() {
    const PORT: &str = "47968";
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Some(shop) = shop_of("kept_hooks_system", PORT).await else { return };
    let api = SystemApi::ExecutePlainQuery;
    shop.keep_system(&[api]).await;
    let database = shop.rows.name();
    let question =
        || bson!({ "instance": "mongo", "database": database, "query": { "distinct": "notes", "key": "name" } });
    let reads = format!(
        "const customers = await g.sys.db.gen.getAllGen({{ instance: 'mongo', database: '{database}', collection: 'customers' }}); g.res.output = [g.res.output.values, customers[0].name];"
    );
    for in_sandbox in [false, true] {
        let stored = shop.app.meta.database().collection::<Document>(collection::SYSTEM_API_HOOKS);
        stored.delete_many(doc! { "user": shop.account }).await.expect("removed");
        let hooks = hooks_of(&[code(&reads, in_sandbox)]);
        let hooks =
            doc! { "user": shop.account, "active": true, "apiId": api.id(), "preHooks": [], "postHooks": hooks };
        shop.store(collection::SYSTEM_API_HOOKS, vec![hooks]).await;
        // (Until the server has read what the database does by itself, an answer of a statement goes with every write.)
        let begun = std::time::Instant::now();
        loop {
            shop.forget().await;
            assert_eq!(shop.system(api, question()).await, r#"[["first"],"first"]"#);
            shop.rename_unseen("customers", 1, "unseen").await;
            shop.write("cities", plain(K::UpdateById)).await;
            if shop.system(api, question()).await == r#"[["first"],"first"]"# {
                break;
            }
            assert!(begun.elapsed() < std::time::Duration::from_secs(20), "never kept");
            shop.fill("customers").await;
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        shop.write("customers", plain(K::UpdateById)).await;
        assert_eq!(shop.system(api, question()).await, r#"[["first"],"new"]"#, "in a sandbox {in_sandbox}");
        shop.write("notes", plain(K::UpdateById)).await;
        assert_eq!(shop.system(api, question()).await, r#"[["new"],"new"]"#, "in a sandbox {in_sandbox}");
        for table in ["notes", "customers", "cities"] {
            shop.fill(table).await;
        }
    }
    close(shop, PORT).await;
}

/// A place of code which is asked nothing.
#[derive(Debug)]
struct Nowhere;

impl There for Nowhere {
    fn runtime(&self) -> &str {
        "node"
    }

    fn ask<'a>(&'a self, what: &'a str, _of: Bson) -> BoxFuture<'a, Result<Bson, Wrong>> {
        Box::pin(async move { Err(Wrong::said(&format!("nothing is asked here : {what}"))) })
    }
}

/// What a server answered an agent : as a value, or as the JSON it goes as.
fn said_by(called: Called) -> Result<Bson, Vec<Bson>> {
    let Some(written) = called.written else { return called.outcome };
    assert_eq!(called.outcome, Ok(Bson::Null), "what is written goes alone");
    Ok(am_value::json::parse(std::str::from_utf8(&written.json).expect("text")).expect("JSON"))
}

/// What an agent has its server do for an answer which is to be kept, a call and a piece of code : the server says which
/// tables it read for it, also when the call or the code failed, and nothing of the ones it wrote. What it is told of the
/// tables it does not ask anybody again.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_server_tells_its_agents_what_it_read_for_an_answer() {
    const PORT: &str = "47969";
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Some(shop) = shop_of("kept_hooks_elsewhere", PORT).await else { return };
    let asked = Asked::of(&shop.app);
    let database = shop.rows.name();
    let of_call = doc! { "category": "CUSTOM_APIS", "adminPath": "shop", "req": {} };
    let read = doc! { "instance": "mongo", "database": database, "collection": "customers" };
    let written = {
        let mut written = read.clone();
        written.extend(doc! { "collection": "notes", "id": 1, "updateData": { "name": "new" } });
        written
    };
    let refused = doc! { "instance": "mongo", "database": database, "collection": "customers", "find": { "$no": 1 } };
    let of_run = |statements: String, in_sandbox: bool| {
        doc! {
            "category": "CUSTOM_APIS", "user": shop.account.to_hex(), "req": {}, "res": { "errors": [] }, "timeoutMs": 60_000,
            "codes": [{ "apiCategory": "CUSTOM_APIS", "code": code(&statements, in_sandbox), "runtime": "node", "native": false }],
        }
    };
    let call = |name: &str, given: &Document| {
        format!("await g.sys.db.gen.{name}({})", am_value::json::to_string(&Bson::Document(given.clone())))
    };
    // What is asked, whether it reads the customers, and whether it fails.
    let calls = [
        ("getAllGen", &read, true, false),
        ("queryGen", &refused, true, true),
        ("updateByIdGen", &written, false, false),
    ];
    let mut said = Vec::new();
    for (name, given, reads, fails) in calls {
        let args = |head: Document| {
            vec![
                Bson::Document(head),
                Bson::String(format!("db.gen.{name}")),
                Bson::Array(vec![Bson::Document(given.clone())]),
            ]
        };
        let mut handed = vec![(SYS_ELSEWHERE, args(of_call.clone()), "a call")];
        for in_sandbox in [false, true] {
            let run = of_run(format!("return {};", call(name, given)), in_sandbox);
            handed.push((RUN_ELSEWHERE, vec![Bson::Document(run)], "code"));
        }
        for (api, mut args, what) in handed {
            for told in [None, Some(bson!([]))] {
                let is_told = told.is_some();
                if let (Some(told), Some(Bson::Document(head))) = (told, args.first_mut()) {
                    head.insert(MADE_OF, told);
                }
                let what = format!("{what}, {name}, told {is_told}");
                let answered =
                    said_by(asked.call(api, args.clone(), Arc::new(Nowhere)).await).unwrap_or_else(|errors| {
                        assert!(fails && !is_told, "{what} : {errors:?}");
                        Bson::Null
                    });
                let whole = answered.as_document();
                let noted = whole.and_then(|whole| whole.get(MADE_OF)).cloned();
                if !is_told {
                    assert_eq!(noted, None, "{what} : nobody asked");
                    continue;
                }
                let whole = whole.unwrap_or_else(|| panic!("{what} : {answered}"));
                assert_eq!(whole.contains_key("errors") || whole.contains_key("thrown"), fails, "{what} : {whole}");
                let noted = noted.unwrap_or_else(|| panic!("{what} : {whole}"));
                let fields: Vec<&str> = match noted.as_array().map(Vec::as_slice) {
                    Some([]) => Vec::new(),
                    Some([Bson::Array(of_hash)]) => {
                        of_hash.iter().skip(1).step_by(2).filter_map(Bson::as_str).collect()
                    }
                    _ => panic!("{what} : {noted}"),
                };
                let of_customers = format!("{database}:customers");
                assert_eq!(fields.contains(&of_customers.as_str()), reads, "{what} : {fields:?}");
                assert_eq!(fields.is_empty(), !reads, "{what} : {fields:?}");
                said.push(noted);
            }
        }
    }
    // What is known already is said as it was told, though a table changed since : the answer was begun before.
    shop.write("customers", plain(K::UpdateById)).await;
    let told = said[0].clone();
    let mut head = of_call;
    head.insert(MADE_OF, told.clone());
    let args = vec![
        Bson::Document(head),
        Bson::String("db.gen.getAllGen".to_owned()),
        Bson::Array(vec![Bson::Document(read)]),
    ];
    let answered = said_by(asked.call(SYS_ELSEWHERE, args, Arc::new(Nowhere)).await).expect("rows");
    let answered = answered.as_document().expect("both");
    assert_eq!(answered.get(MADE_OF), Some(&told));
    assert_eq!(answered.get_array("value").expect("rows").len(), 3);
    close(shop, PORT).await;
}
