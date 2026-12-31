//! The runners of the machine of the server (`runOnNativeProcess`) with their agent, for real : the libraries built
//! for this machine, a scratch MongoDB and a Redis. The code of two accounts runs in the one runner of its runtime, and
//! what it asks of `g.sys` (keys of the cache, kept in Redis for the account the agent reads from MongoDB) is answered
//! by the agent of that runner : the server answers no call, and what the code left is all it gets back.
//!
//! They run when `AM_TEST_MONGODB` and `AM_TEST_REDIS` name a scratch database and a Redis
//! (`crate::testing::installation`), and `AM_TEST_NATIVE_CORE` names the folder of the libraries built for this machine
//! (`cargo build -p am-napi -p am-ffi` leaves them in `target/debug`), and do nothing otherwise :
//!
//! ```sh
//! AM_TEST_MONGODB='mongodb://127.0.0.1:27117/am_core_test?replicaSet=rs0' AM_TEST_REDIS=127.0.0.1:6391 \
//!   AM_TEST_NATIVE_CORE=target/debug cargo test -p am-core native_agent
//! ```
//!
//! A runtime which is not installed on this machine is passed over.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use am_sandbox::{Account, Called, Calls, Code, Environment, Job, Place, There};
use bson::{Bson, Document, doc};
use futures_util::future::BoxFuture;

use crate::app::App;
use crate::sys::Sys;

/// `g.sys` of the server for the code of a run, which counts the calls the server answered : none, when the agent of
/// the runner answers them in its place.
struct Counted {
    sys: Sys,
    answered: AtomicUsize,
    /// The answers the code runs for, which are kept once they are made ([`Calls::for_answers`]).
    for_answers: Option<&'static str>,
}

/// What a run of the test is for : the category of its code, the answers it runs for, and where the tables are noted whose
/// rows it reads for them.
type Runs<'a> = (&'a str, Option<&'static str>, Option<&'a Arc<crate::cache::MadeOf>>);

impl Calls for Counted {
    fn call<'a>(&'a self, api: &'a str, args: Vec<Bson>, there: Arc<dyn There>) -> BoxFuture<'a, Called> {
        self.answered.fetch_add(1, Ordering::AcqRel);
        self.sys.call(api, args, there)
    }

    fn category(&self) -> Option<&str> {
        self.sys.category()
    }

    fn for_answers(&self) -> Option<&str> {
        self.for_answers
    }

    fn made_of(&self) -> Option<Bson> {
        Calls::made_of(&self.sys)
    }

    fn read_there(&self, noted: &Bson) {
        self.sys.read_there(noted);
    }

    fn keeps_logs(&self) -> bool {
        self.sys.keeps_logs()
    }
}

/// The code of a runtime which keeps `value` under the key `key` of the cache of its account, and answers with what
/// the cache then holds under that key. `None` for a runtime this test has no code for.
fn code_of(runtime: &str, key: &str, value: &str) -> Option<String> {
    Some(match runtime {
        "node" | "bun" | "deno" => format!(
            "module.exports = async g => {{ await g.sys.cache.setKey('{key}', '{value}'); return await g.sys.cache.getKey('{key}'); }};"
        ),
        _ => return None,
    })
}

/// The code of a runtime which reads the rows of the table `orders` of the database `database` of the instance `live`
/// of its account (`g.sys.db.gen.getAllGen`), and answers with how many there are.
fn rows_code_of(runtime: &str, database: &str) -> Option<String> {
    Some(match runtime {
        "node" | "bun" | "deno" => format!(
            "module.exports = async g => (await g.sys.db.gen.getAllGen({{ instance: 'live', database: '{database}', collection: 'orders' }})).length;"
        ),
        _ => return None,
    })
}

/// The code of a migration script of a runtime which makes the changes the panel recorded into it
/// (`applyRecordedChanges`) : the agent of its runner hands that call to the server. The one change it names has an
/// operation `mark`, which no operation is : the server refuses it in words which name it, and the code answers with
/// those words. `None` for a runtime this test has no code for.
fn handed_code_of(runtime: &str, mark: &str) -> Option<String> {
    let code = match runtime {
        "node" | "bun" | "deno" => {
            "module.exports = async g => {\n    try {\n        await g.sys.system.applyRecordedChanges({ changes: [{ id: 'handed-1', operation: 'MARK' }] });\n        return 'applied';\n    } catch (errors) {\n        return JSON.stringify(errors);\n    }\n};\n"
        }
        _ => return None,
    };
    Some(code.replace("MARK", mark))
}

/// The code of a runtime of JavaScript which answers with the rows of the table `orders` themselves, as an API which
/// hands them on does (`return await g.sys.db.gen.getAllGen(…)`). `None` for a runtime this test has no code for.
fn listed_rows_code_of(runtime: &str, database: &str) -> Option<String> {
    matches!(runtime, "node" | "bun" | "deno").then(|| {
        format!(
            "module.exports = async g => await g.sys.db.gen.getAllGen({{ instance: 'live', database: '{database}', collection: 'orders' }});"
        )
    })
}

/// Whether this machine has the program of a runtime.
fn installed(runtime: &dyn am_sandbox::Runtime) -> bool {
    ["--version", "version"].iter().any(|asked| {
        std::process::Command::new(runtime.native_program())
            .arg(asked)
            .output()
            .is_ok_and(|output| output.status.success())
    })
}

/// Runs code of an account on the machine of the server, as `code::run` sends it there : what the code left, and how
/// many of its calls the server answered. `keeps_output` : a list it answers with is kept as JSON
/// ([`Job::keeps_output`]).
async fn run_native(
    app: &Arc<App>,
    sandboxes: &am_sandbox::Sandboxes,
    runtime: &Arc<dyn am_sandbox::Runtime>,
    user: &Document,
    code: String,
    keeps_output: bool,
) -> (am_sandbox::Ran, usize) {
    run_native_with(app, sandboxes, runtime, user, code, keeps_output, Vec::new()).await
}

/// [`run_native`] of an account whose settings name these packages for the family of the runtime.
async fn run_native_with(
    app: &Arc<App>,
    sandboxes: &am_sandbox::Sandboxes,
    runtime: &Arc<dyn am_sandbox::Runtime>,
    user: &Document,
    code: String,
    keeps_output: bool,
    packages: Vec<am_sandbox::Package>,
) -> (am_sandbox::Ran, usize) {
    run_native_of(app, sandboxes, runtime, user, ("CUSTOM_API", None, None), code, keeps_output, packages).await
}

/// [`run_native_with`] for code which runs for something.
#[expect(clippy::too_many_arguments, reason = "what a run of the test is made of")]
async fn run_native_of(
    app: &Arc<App>,
    sandboxes: &am_sandbox::Sandboxes,
    runtime: &Arc<dyn am_sandbox::Runtime>,
    user: &Document,
    (category, for_answers, made_of): Runs<'_>,
    code: String,
    keeps_output: bool,
    packages: Vec<am_sandbox::Package>,
) -> (am_sandbox::Ran, usize) {
    let admin_path = user.get_str("apiPath").expect("a path").to_owned();
    let admin = user.get_object_id("_id").expect("an id").to_hex();
    let req = doc! { "headers": {}, "params": {}, "query": {}, "body": {} };
    let calls = Arc::new(Counted {
        sys: Sys::new(Arc::clone(app), category, &admin_path, &req).made_of(made_of.cloned()),
        answered: AtomicUsize::new(0),
        for_answers,
    });
    let job = Job {
        admin: admin.clone(),
        admin_path,
        codes: vec![Code { api_category: category.to_owned(), code: code.into(), ..Code::default() }],
        req,
        res: doc! { "errors": [] },
        classes: None,
        classes_version: None,
        plain: false,
        kept: Vec::new(),
        keeps_output,
    };
    let mut environment = Environment::plain(Arc::clone(runtime));
    environment.packages = packages;
    let account = Account { id: admin, max: 1, environment, among_oldest: None, restart: None };
    let (ran, by) = sandboxes
        .run(Place::Native, &account, &job, Arc::clone(&calls) as Arc<dyn Calls>, Duration::from_secs(60))
        .await
        .unwrap_or_else(|error| panic!("a run on the machine of the server, in {} : {error:?}", runtime.name()));
    assert_eq!(by.port, None, "a runner of the machine of the server");
    (ran, calls.answered.load(Ordering::Acquire))
}

/// The place of code the server reads a key of the cache for, without code : it is asked nothing.
#[derive(Debug)]
struct NoCode;

impl There for NoCode {
    fn runtime(&self) -> &str {
        "node"
    }

    fn ask<'a>(&'a self, _what: &'a str, _of: Bson) -> BoxFuture<'a, Result<Bson, am_sandbox::Wrong>> {
        Box::pin(async { Err(am_sandbox::Wrong::said("nothing is asked of this place")) })
    }
}

/// What the cache of an account holds under a key, as the server reads it.
async fn kept(app: &Arc<App>, user: &Document, key: &str) -> Bson {
    let admin_path = user.get_str("apiPath").expect("a path");
    let sys = Sys::new(Arc::clone(app), "CUSTOM_API", admin_path, &doc! { "headers": {}, "params": {} });
    let called = sys.call("cache.getKey", vec![Bson::String(key.to_owned())], Arc::new(NoCode)).await;
    called.outcome.expect("the key is read")
}

/// The errors a run left.
fn errors(res: &Document) -> Vec<Bson> {
    res.get_array("errors").cloned().unwrap_or_default()
}

#[tokio::test]
async fn the_agent_of_a_runner_of_the_machine_answers_the_code_of_every_account_and_the_server_answers_nothing() {
    let Some(core) = std::env::var_os("AM_TEST_NATIVE_CORE").map(PathBuf::from) else { return };
    let Some(redis) = std::env::var("AM_TEST_REDIS").ok() else { return };
    let Some((host, port)) = redis.split_once(':') else { return };
    let core = std::fs::canonicalize(&core).expect("the folder of the libraries");
    let nodes = format!(r#"{{nodes: [{{port: {port}, host: "{host}", pass: ""}}]}}"#);
    let named = core.to_string_lossy().into_owned();
    // The server finds the libraries where `AM_NATIVE_CORE` names them, as a server started with it does. (A port
    // of its own : the folders of the runners of a server are named after its port.)
    let settings = [("am__redisExternal", nodes.as_str()), ("AM_NATIVE_CORE", named.as_str()), ("am__port", "48777")];
    let Some((app, _root)) = crate::testing::installation_with("native_agent", &settings).await else { return };
    crate::agent::enable(&app);
    let first = crate::testing::person(&app, "ADMIN", "first@example.com", "the password of first").await;
    let second = crate::testing::person(&app, "ADMIN", "second@example.com", "the password of second").await;
    let user_of = |person: &Document| {
        let id = bson::oid::ObjectId::parse_str(person.get_str("_id").expect("an id")).expect("an id");
        let path = person.get_str("name").expect("a name").to_owned();
        doc! { "_id": id, "apiPath": path }
    };
    // Each account has an instance `live` of its own, a database of the scratch server : two rows for the first
    // account, three for the second.
    let server = std::env::var("AM_TEST_MONGODB").expect("the server of the test");
    let mut accounts = Vec::new();
    for (user, rows) in [(user_of(&first), 2), (user_of(&second), 3)] {
        let database = format!("am_test_native_rows_{}", user.get_str("apiPath").expect("a path"));
        let live = crate::testing::mongodb_of_instances().await.database(&database);
        let _ = live.drop().await;
        let at = |n: i32| bson::DateTime::from_millis(1_577_934_245_678 + i64::from(n) * 86_400_123);
        let orders: Vec<Document> = (1..=rows).map(|n| doc! { "n": n, "at": at(n) }).collect();
        live.collection::<Document>("orders").insert_many(orders).await.expect("the rows");
        let instance = doc! {
            "user": user.get_object_id("_id").expect("an id"), "active": true, "name": "live", "type": "MONGO_DB",
            "connectionStringForTesting": server.as_str(),
        };
        app.meta
            .database()
            .collection::<Document>(crate::app::collection::INSTANCES)
            .insert_one(instance)
            .await
            .expect("the instance");
        accounts.push(AccountOfTest { user, database, rows });
    }
    app.meta.cache().invalidate(crate::app::collection::INSTANCES);

    // The runners of the server itself, as its settings make them : Node.js, Bun and Deno.
    let mut ran = Vec::new();
    for name in ["node", "bun", "deno"] {
        let runtime = am_sandbox::Runtimes::built_in().get(name).cloned().expect("a runtime");
        if !installed(runtime.as_ref()) {
            continue;
        }
        check_runtime(&app, &app.sandboxes, &runtime, &accounts).await;
        ran.push(name);
    }

    eprintln!("the agents of the runners of this machine answered the code of {ran:?}");
    for account in &accounts {
        let _ = crate::testing::mongodb_of_instances().await.database(&account.database).drop().await;
    }
    crate::testing::drop_database(&app).await;
}

/// The code of a runtime which drops the kept answers of the custom API `report` of its account.
fn dropping_code_of(runtime: &str) -> Option<&'static str> {
    Some(match runtime {
        "node" | "bun" | "deno" => {
            "module.exports = async g => { await g.sys.cache.resetCacheCustomApis('report'); return 1; };"
        }
        _ => return None,
    })
}

/// What the code of an answer drops is dropped by that answer, which is kept though it was being made : the agent of the
/// runner of the code answers its calls, and is told with the run which answers it is for. A run without them is anybody's.
#[tokio::test]
async fn the_agent_of_a_runner_drops_answers_for_the_ones_its_code_runs_for() {
    use crate::cache::{Kept, Looked};

    let Some(core) = std::env::var_os("AM_TEST_NATIVE_CORE").map(PathBuf::from) else { return };
    let Some(redis) = std::env::var("AM_TEST_REDIS").ok() else { return };
    let Some((host, port)) = redis.split_once(':') else { return };
    let core = std::fs::canonicalize(&core).expect("the folder of the libraries");
    let nodes = format!(r#"{{nodes: [{{port: {port}, host: "{host}", pass: ""}}]}}"#);
    let named = core.to_string_lossy().into_owned();
    let settings = [("am__redisExternal", nodes.as_str()), ("AM_NATIVE_CORE", named.as_str()), ("am__port", "48781")];
    let Some((app, _root)) = crate::testing::installation_with("native_agent_answers", &settings).await else { return };
    crate::agent::enable(&app);
    let person = crate::testing::person(&app, "ADMIN", "answers@example.com", "the password of answers").await;
    let id = bson::oid::ObjectId::parse_str(person.get_str("_id").expect("an id")).expect("an id");
    let user = doc! { "_id": id, "apiPath": person.get_str("name").expect("a name") };
    let report = bson::oid::ObjectId::new();
    let custom_api = doc! { "_id": report, "user": id, "active": true, "name": "report", "enableCaching": true };
    let stored = app.meta.database().collection::<Document>(crate::app::collection::CUSTOM_APIS);
    stored.insert_one(custom_api).await.expect("the custom API");
    app.meta.cache().invalidate(crate::app::collection::CUSTOM_APIS);

    let answers = format!("AM:temp:user:{}:custom-api:{}", id.to_hex(), report.to_hex());
    let answer = Kept { body: "[]".to_owned(), status: Some(200), ..Kept::default() };
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let mut ran = Vec::new();
    for name in ["node", "bun", "deno"] {
        let runtime = am_sandbox::Runtimes::built_in().get(name).cloned().expect("a runtime");
        if !installed(runtime.as_ref()) {
            continue;
        }
        for (ids, wanted) in [(Some("mine"), true), (Some("outer mine"), true), (Some("other"), false), (None, false)] {
            let key = format!("{answers}:mine");
            let Looked::Nothing(making) = app.answers.look_up(key.clone(), false).await else {
                panic!("nothing is kept yet");
            };
            // (Whoever hands on the ids of an answer notes that code works for it.)
            if ids.is_some() {
                making.has_code();
            }
            let code = dropping_code_of(name).expect("code of the runtime").to_owned();
            let (left, answered) = run_native_of(
                &app,
                &app.sandboxes,
                &runtime,
                &user,
                ("CUSTOM_API", ids, None),
                code,
                false,
                Vec::new(),
            )
            .await;
            assert_eq!(errors(&left.res), Vec::<Bson>::new(), "{name} : {}", left.res);
            assert_eq!(answered, 0, "{name} : the agent of the runner answers every call, the server none");
            app.answers.put(&making, &answer).await;
            let kept = matches!(app.answers.look_up(key, false).await, Looked::Kept(_));
            assert_eq!(kept, wanted, "{name} : {ids:?}");
            app.answers.remove(&format!("{answers}:*")).await;
        }
        ran.push(name);
    }
    eprintln!("the agents of the runners of {ran:?} dropped answers for the ones their code runs for");
    crate::testing::drop_database(&app).await;
}

/// The code of a runtime which reads the first of the orders with its customer, and the one which gives that customer
/// another name through an API without a schema.
fn deep_codes_of(runtime: &str, database: &str) -> Option<[String; 2]> {
    Some(match runtime {
        "node" | "bun" | "deno" => [
            format!(
                "module.exports = async g => (await g.sys.db.getAll({{ instance: 'mongo', database: '{database}', collection: 'orders', queryParams: {{ deep: ['customer_id'], sort: {{ _id: 1 }} }} }}))[0].customer_id.name;"
            ),
            format!(
                "module.exports = async g => {{ await g.sys.db.gen.updateByIdGen({{ instance: 'mongo', database: '{database}', collection: 'customers', id: 1, updateData: {{ name: 'new' }} }}); return 'written'; }};"
            ),
        ],
        _ => return None,
    })
}

/// The agent of a runner keeps the answers of its code in the same Redis as the server : an answer which holds a row of
/// another table goes once that table is written, whoever of the two kept the answer and whoever wrote.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_agent_of_a_runner_and_the_server_know_of_what_the_other_one_wrote() {
    use crate::cache::Place;
    use crate::consts::InstanceApiKind as K;
    use crate::instance::kept_deep_tests::{Keeping, Shop, plain, schema};

    let Some(core) = std::env::var_os("AM_TEST_NATIVE_CORE").map(PathBuf::from) else { return };
    let core = std::fs::canonicalize(&core).expect("the folder of the libraries").to_string_lossy().into_owned();
    let settings = [("AM_NATIVE_CORE", core.as_str()), ("am__port", "48783")];
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let kept_alone = Keeping::OnlyThe("orders");
    let Some(shop) = Shop::open_with("native_agent_deep", kept_alone, &settings).await else { return };
    let app = &shop.app;
    crate::agent::enable(app);
    let user = doc! { "_id": shop.account, "apiPath": "shop" };
    let database = shop.rows.name();
    let by_server = async || {
        let deep = doc! { "deep": "customer_id", "sort": "_id" };
        let rows = shop.call("orders", schema(K::GetAll), deep, Bson::Undefined).await;
        let rows = am_value::json::parse(&rows).expect("rows");
        let first = rows.as_array().and_then(|rows| rows.first()).and_then(Bson::as_document).expect("an order");
        first.get_document("customer_id").expect("its customer").get_str("name").expect("a name").to_owned()
    };
    let mut ran = Vec::new();
    for name in ["node", "bun", "deno"] {
        let runtime = am_sandbox::Runtimes::built_in().get(name).cloned().expect("a runtime");
        if !installed(runtime.as_ref()) {
            continue;
        }
        let codes = deep_codes_of(name, database).expect("code of the runtime");
        let by_agent = async |code: &str| {
            let (left, answered) = run_native(app, &app.sandboxes, &runtime, &user, code.to_owned(), false).await;
            assert_eq!(errors(&left.res), Vec::<Bson>::new(), "{name} : {}", left.res);
            assert_eq!(answered, 0, "{name} : the agent of the runner answers every call, the server none");
            left.res.get_str("output").unwrap_or_else(|_| panic!("{name} : {}", left.res)).to_owned()
        };
        for agent_writes in [false, true] {
            let what = format!("{name}, the agent writes : {agent_writes}");
            shop.fill("customers").await;
            shop.forget().await;
            let place = Place::new(&shop.account.to_hex(), "mongo");
            app.answers.are_asked_for_since_a_minute(&place, database, &["orders", "customers"]).await;
            let ask = async || [by_server().await, by_agent(&codes[0]).await];
            assert_eq!(ask().await, ["first", "first"], "{what}");
            // Both answers are kept : a change nobody tells of is not seen.
            shop.rename_unseen("customers", 1, "unseen").await;
            assert_eq!(ask().await, ["first", "first"], "{what} : kept");
            if agent_writes {
                assert_eq!(by_agent(&codes[1]).await, "written");
            } else {
                let new = bson::bson!({ "name": "new" });
                shop.call("customers", plain(K::UpdateById), Document::new(), new).await;
            }
            assert_eq!(ask().await, ["new", "new"], "{what}");
        }
        ran.push(name);
    }
    eprintln!("the agents of the runners of {ran:?} and the server know of each other's writes");
    app.sandboxes.shutdown().await;
    shop.close().await;
}

/// The agent of a runner says which tables it read for an answer that is to be kept, and nothing of the ones its code only
/// wrote : the answer goes with them, as it does when the server itself reads them. A hook which runs there is such code.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_agent_of_a_runner_says_what_it_read_for_an_answer() {
    use crate::cache::{MadeOf, Place};
    use crate::consts::InstanceApiKind as K;
    use crate::instance::kept_deep_tests::{Keeping, Shop, plain};

    let Some(core) = std::env::var_os("AM_TEST_NATIVE_CORE").map(PathBuf::from) else { return };
    let core = std::fs::canonicalize(&core).expect("the folder of the libraries").to_string_lossy().into_owned();
    let settings = [("AM_NATIVE_CORE", core.as_str()), ("am__port", "48785")];
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let kept_alone = Keeping::OnlyThe("orders");
    let Some(shop) = Shop::open_with("native_agent_reads", kept_alone, &settings).await else { return };
    let app = &shop.app;
    crate::agent::enable(app);
    let user = doc! { "_id": shop.account, "apiPath": "shop" };
    let database = shop.rows.name();
    let place = Place::new(&shop.account.to_hex(), "mongo");
    app.answers.are_asked_for_since_a_minute(&place, database, &["orders", "customers"]).await;
    let mut ran = Vec::new();
    for name in ["node", "bun", "deno"] {
        let runtime = am_sandbox::Runtimes::built_in().get(name).cloned().expect("a runtime");
        if !installed(runtime.as_ref()) {
            continue;
        }
        let [reads, writes] = deep_codes_of(name, database).expect("code of the runtime");
        let none = "module.exports = async g => 'nothing';";
        let whole = |tables: &[&str]| tables.iter().map(|table| format!("{database}:{table}")).collect::<Vec<_>>();
        for (code, tables) in
            [(reads, whole(&["customers", "orders"])), (writes, Vec::new()), (none.to_owned(), Vec::new())]
        {
            let made_of = MadeOf::for_another(Some(&bson::bson!([]))).expect("a list");
            let runs = ("INSTANCES", None, Some(&made_of));
            let (left, answered) =
                run_native_of(app, &app.sandboxes, &runtime, &user, runs, code.clone(), false, Vec::new()).await;
            assert_eq!(errors(&left.res), Vec::<Bson>::new(), "{name} : {}", left.res);
            assert_eq!(answered, 0, "{name} : the agent of the runner answers every call, the server none");
            let noted = made_of.noted();
            let of_hash = noted.as_array().expect("known").first().and_then(Bson::as_array);
            let fields: Vec<&str> = of_hash.into_iter().flatten().skip(1).step_by(2).filter_map(Bson::as_str).collect();
            for table in &tables {
                assert!(fields.contains(&table.as_str()), "{name}, {code} : {fields:?}");
            }
            assert_eq!(fields.is_empty(), tables.is_empty(), "{name}, {code} : {fields:?}");
        }
        ran.push(name);
    }
    if ran.contains(&"node") {
        let reads = format!(
            "module.exports = async g => {{ const customers = await g.sys.db.gen.getAllGen({{ instance: 'mongo', database: '{database}', collection: 'customers' }}); for (const row of g.res.output) row.found = customers[0].name; }};"
        );
        let hook = doc! { "name": "reads", "isActive": true, "hookCodeJS": reads, "runOnNativeProcess": true };
        let hooks = doc! {
            "user": shop.account, "active": true, "instanceName": "mongo", "databaseName": database,
            "collectionName": "orders", "preHooks": [], "postHooks": [hook],
        };
        shop.store(crate::app::collection::COLLECTION_HOOKS, vec![hooks]).await;
        // (The code above gave the first customer another name.)
        shop.fill("customers").await;
        shop.forget().await;
        app.answers.are_asked_for_since_a_minute(&place, database, &["orders", "customers"]).await;
        let ask = async || shop.call("orders", plain(K::Query), Document::new(), bson::bson!({})).await;
        let first = ask().await;
        assert!(first.contains(r#""found":"first""#), "{first}");
        shop.rename_unseen("customers", 1, "unseen").await;
        assert_eq!(ask().await, first, "kept");
        shop.call("customers", plain(K::UpdateById), Document::new(), bson::bson!({ "name": "new" })).await;
        let next = ask().await;
        assert!(next.contains(r#""found":"new""#), "{next}");
    }
    eprintln!("the agents of the runners of {ran:?} said what they read");
    app.sandboxes.shutdown().await;
    shop.close().await;
}

/// The code of an account whose settings name packages runs on a runner of the machine of the server which works where
/// they are installed for it, and that runner has an agent of its own, told which packages it has : what the code asks
/// of `g.sys` is answered there, the server answers nothing. The code of an account which names none runs on the runner
/// without them, which does not find them.
#[tokio::test]
async fn the_runner_of_the_packages_of_an_account_has_an_agent_which_answers_its_code() {
    let Some(core) = std::env::var_os("AM_TEST_NATIVE_CORE").map(PathBuf::from) else { return };
    let Some(redis) = std::env::var("AM_TEST_REDIS").ok() else { return };
    let Some((host, port)) = redis.split_once(':') else { return };
    let core = std::fs::canonicalize(&core).expect("the folder of the libraries");
    let nodes = format!(r#"{{nodes: [{{port: {port}, host: "{host}", pass: ""}}]}}"#);
    let named = core.to_string_lossy().into_owned();
    let settings = [("am__redisExternal", nodes.as_str()), ("AM_NATIVE_CORE", named.as_str()), ("am__port", "48779")];
    let Some((app, _root)) = crate::testing::installation_with("native_agent_packages", &settings).await else {
        return;
    };
    crate::agent::enable(&app);
    let person = crate::testing::person(&app, "ADMIN", "packages@example.com", "the password of packages").await;
    let id = bson::oid::ObjectId::parse_str(person.get_str("_id").expect("an id")).expect("an id");
    let user = doc! { "_id": id, "apiPath": person.get_str("name").expect("a name") };
    let cases: [(&str, am_sandbox::Package, String, &str); 3] = [
        (
            "node",
            am_sandbox::Package::new("left-pad", "1.3.0"),
            "module.exports = async g => { await g.sys.cache.setKey('native-packages-node', require('left-pad')('n', 3)); return await g.sys.cache.getKey('native-packages-node'); };".to_owned(),
            "  n",
        ),
        (
            "bun",
            am_sandbox::Package::new("left-pad", "1.3.0"),
            "module.exports = async g => { await g.sys.cache.setKey('native-packages-bun', require('left-pad')('b', 3)); return await g.sys.cache.getKey('native-packages-bun'); };".to_owned(),
            "  b",
        ),
        (
            "deno",
            am_sandbox::Package::new("left-pad", "1.3.0"),
            "module.exports = async g => { await g.sys.cache.setKey('native-packages-deno', require('left-pad')('d', 3)); return await g.sys.cache.getKey('native-packages-deno'); };".to_owned(),
            "  d",
        ),
    ];
    for (name, package, code, expected) in cases {
        let runtime = am_sandbox::Runtimes::built_in().get(name).cloned().expect("a runtime");
        if !installed(runtime.as_ref()) {
            continue;
        }
        let (ran, answered) =
            run_native_with(&app, &app.sandboxes, &runtime, &user, code.clone(), false, vec![package]).await;
        assert_eq!(errors(&ran.res), Vec::<Bson>::new(), "{name} : {}", ran.res);
        assert_eq!(ran.res.get("output"), Some(&Bson::String(expected.to_owned())), "{name} : {}", ran.res);
        assert_eq!(answered, 0, "{name} : the agent of the runner of the packages answers every call, the server none");
        // Without the packages : the runner of the accounts which name none, which does not have them.
        let (ran, _) = run_native(&app, &app.sandboxes, &runtime, &user, code, false).await;
        assert!(!errors(&ran.res).is_empty(), "{name} : {}", ran.res);
    }
    crate::testing::drop_database(&app).await;
}

/// An account of the test : the user, and the database of its instance `live` with the number of rows of its table.
struct AccountOfTest {
    user: Document,
    database: String,
    rows: i32,
}

/// Runs the code of both accounts in the runner of a runtime : each keeps a value of its own under the same key, and
/// reads the rows of its own instance. The agent of the runner answers every call, and the server finds in Redis what
/// the agent kept there for each account.
async fn check_runtime(
    app: &Arc<App>,
    sandboxes: &am_sandbox::Sandboxes,
    runtime: &Arc<dyn am_sandbox::Runtime>,
    accounts: &[AccountOfTest],
) {
    let name = runtime.name();
    let key = format!("native-agent-{name}");
    for AccountOfTest { user, database, rows } in accounts {
        let value = format!("{name} of {}", user.get_str("apiPath").expect("a path"));
        let code = code_of(name, &key, &value).expect("code of the runtime");
        // The key the code keeps stays until the server read it : no save of a secret of another test flushes it.
        let keys_stay = crate::testing::INTERNAL_KEYS.write().await;
        let (ran, answered) = run_native(app, sandboxes, runtime, user, code, false).await;
        let res = ran.res;
        assert_eq!(errors(&res), Vec::<Bson>::new(), "{name} : {res}");
        assert_eq!(res.get("output"), Some(&Bson::String(value.clone())), "{name} : {res}");
        assert_eq!(answered, 0, "{name} : the agent of the runner answers every call, the server none");
        // The agent kept it in the Redis of the installation, for the account of the code : the server reads it there.
        assert_eq!(kept(app, user, &key).await, Bson::String(value), "{name}");
        drop(keys_stay);

        // The rows of the instance of the account, read by the agent from the database itself.
        let code = rows_code_of(name, database).expect("code of the runtime");
        let (ran, answered) = run_native(app, sandboxes, runtime, user, code, false).await;
        let res = ran.res;
        assert_eq!(errors(&res), Vec::<Bson>::new(), "{name} : {res}");
        let counted = res.get("output").and_then(|output| match output {
            Bson::Int32(count) => Some(i64::from(*count)),
            Bson::Int64(count) => Some(*count),
            #[expect(clippy::cast_possible_truncation, reason = "a small count")]
            Bson::Double(count) => Some(*count as i64),
            _ => None,
        });
        assert_eq!(counted, Some(i64::from(*rows)), "{name} : {res}");
        assert_eq!(answered, 0, "{name} : the agent of the runner reads the rows, the server none");

        // The rows themselves (ids, dates), kept as JSON where the answer goes out as JSON : the JSON the server writes
        // of the values they are when they are read whole, made from what the runner wrote without reading it.
        if let Some(code) = listed_rows_code_of(name, database) {
            let (whole, _) = run_native(app, sandboxes, runtime, user, code.clone(), false).await;
            let (kept, answered) = run_native(app, sandboxes, runtime, user, code, true).await;
            assert_eq!(errors(&kept.res), Vec::<Bson>::new(), "{name} : {}", kept.res);
            let values = whole.res.get("output").expect("the rows, read whole");
            let list = kept.output.expect("the rows, kept as JSON");
            assert_eq!(String::from_utf8(list.json).ok(), Some(am_value::json::to_string(values)), "{name}");
            let rows = usize::try_from(*rows).expect("a count");
            assert_eq!((list.items, list.tagged.is_some(), answered), (rows, true, 0), "{name}");
        }

        // A call the agent can not answer where it is goes to the server as the runner wrote it : the server reads
        // what the code gave (a text of its own, with letters of other alphabets) and answers it, through the agent.
        let mark = format!("NOPE-é-✓-{name}");
        let code = handed_code_of(name, &mark).expect("code of the runtime");
        let (ran, answered) =
            run_native_of(app, sandboxes, runtime, user, ("MIGRATION_SCRIPT", None, None), code, false, Vec::new())
                .await;
        let res = ran.res;
        assert_eq!(errors(&res), Vec::<Bson>::new(), "{name} : {res}");
        let said = res.get_str("output").unwrap_or_else(|_| panic!("{name} : the words of the server : {res}"));
        assert!(
            said.contains("Nothing ran, some recorded changes can not run") && said.contains(&mark),
            "{name} : {said}"
        );
        assert_eq!(answered, 0, "{name} : the agent handed the call over, the code asked the server nothing itself");
    }
}

// ───────────────────────────────────────── rows as they arrive ─────────────────────────────────────────

/// The rows of the table of items the streams of the code read : three bunches, the last one not full.
const STREAMED: i64 = 2345;

/// How the function of the code takes the rows of a stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Taker {
    /// A function.
    Function,
    /// A function the language waits for (`async`).
    Awaited,
    /// A function which throws at the row whose `n` is this one.
    Throwing(i64),
}

/// The code of a runtime which reads every row of the table `items` of `instance`/`database` through a stream
/// (`getAllByStreamGen`, in the order of `n`), and answers with how many rows its function took, the sum of their `n`
/// and whether they came in their order. A function which throws : the code answers with how many rows it took and
/// what the call threw. `None` for a runtime this test has no code for, or a taker its language has not.
fn stream_code_of(runtime: &str, instance: &str, database: &str, taker: Taker) -> Option<String> {
    let at = match taker {
        Taker::Throwing(at) => at,
        _ => 0,
    };
    Some(match (runtime, taker) {
        ("node" | "bun" | "deno", Taker::Function | Taker::Awaited) => {
            let function = if taker == Taker::Awaited { "async row" } else { "row" };
            format!(
                "module.exports = async g => {{\n    const seen = {{ rows: 0, sum: 0, ordered: true, last: 0 }};\n    await g.sys.db.gen.getAllByStreamGen({{ instance: '{instance}', database: '{database}', collection: 'items', queryParams: {{ sort: 'n' }} }}, {function} => {{\n        seen.rows += 1;\n        seen.sum += row.n;\n        if (row.n <= seen.last) seen.ordered = false;\n        seen.last = row.n;\n    }});\n    return {{ rows: seen.rows, sum: seen.sum, ordered: seen.ordered }};\n}};\n"
            )
        }
        ("node" | "bun" | "deno", Taker::Throwing(_)) => format!(
            "module.exports = async g => {{\n    const seen = {{ rows: 0 }};\n    try {{\n        await g.sys.db.gen.getAllByStreamGen({{ instance: '{instance}', database: '{database}', collection: 'items', queryParams: {{ sort: 'n' }} }}, row => {{\n            seen.rows += 1;\n            if (row.n === {at}) throw new Error('stopped at {at}');\n        }});\n    }} catch (e) {{\n        seen.caught = Array.isArray(e) ? JSON.stringify(e) : String(e && e.message);\n    }}\n    return seen;\n}};\n"
        ),
        _ => return None,
    })
}

/// The rows of the table of items : `n`, a name, a price, a date, a category, a note on nine rows of ten, and what only
/// documents hold (an id, a list, an object).
fn items(from: i64, to: i64) -> Vec<Document> {
    (from..=to)
        .map(|n| {
            #[expect(clippy::cast_precision_loss, reason = "a small number")]
            let price = n as f64 * 1.25;
            let mut item = doc! {
                "_id": n, "n": n, "item_name": format!("item {n}"), "price": price,
                "made_at": bson::DateTime::from_millis(1_704_067_200_000 + n * 60_000), "category_id": n % 3 + 1,
                "code": bson::oid::ObjectId::new(), "tags": ["a", format!("t{}", n % 5)], "size": { "w": n, "h": 2.5 },
            };
            if n % 10 != 0 {
                item.insert("note", format!("note {n}"));
            }
            item
        })
        .collect()
}

/// A number of what a run answered, whatever the language counted it as.
fn number_of(output: &Document, name: &str) -> Option<f64> {
    output.get(name).and_then(am_value::js::value::as_number)
}

/// The table of items of the instance `sql` of an account, on the MySQL of `AM_TEST_MYSQL` : `rows` rows, in a database
/// of the test. Gives the database, and removes it first when it is there.
async fn mysql_items(app: &Arc<App>, user: &Document, instance: &Arc<Document>, rows: i64) -> String {
    let database = format!("am_native_stream_{}", std::process::id());
    let digits = |alias: &str| {
        let rows: Vec<String> = (0..10).map(|n| format!("SELECT {n} AS n")).collect();
        format!("({}) {alias}", rows.join(" UNION ALL "))
    };
    let numbers = format!(
        "(SELECT a.n * 100000 + b.n * 10000 + c.n * 1000 + d.n * 100 + e.n * 10 + f.n + 1 AS n FROM {} CROSS JOIN {} CROSS JOIN {} CROSS JOIN {} CROSS JOIN {} CROSS JOIN {}) numbers WHERE numbers.n <= {rows}",
        digits("a"),
        digits("b"),
        digits("c"),
        digits("d"),
        digits("e"),
        digits("f")
    );
    let statements = [
        format!("DROP DATABASE IF EXISTS `{database}`"),
        format!("CREATE DATABASE `{database}`"),
        format!(
            "CREATE TABLE `{database}`.items (id INT PRIMARY KEY, n INT, item_name VARCHAR(40), price DECIMAL(10, 2), made_at DATETIME(3), category_id INT, note VARCHAR(40))"
        ),
        format!(
            "INSERT INTO `{database}`.items (id, n, item_name, price, made_at, category_id, note) SELECT n, n, CONCAT('item ', n), n * 1.25, TIMESTAMP('2024-01-01 00:00:00') + INTERVAL n MINUTE, n % 3 + 1, IF(n % 10 = 0, NULL, CONCAT('note ', n)) FROM {numbers}"
        ),
    ];
    for statement in statements {
        sql(app, user, instance, &statement).await;
    }
    database
}

/// Runs a statement on the SQL server of an instance of an account.
async fn sql(app: &Arc<App>, user: &Document, instance: &Arc<Document>, statement: &str) {
    let said = crate::system::indexes::said;
    let id = user.get_object_id("_id").expect("an id");
    let account = crate::testing::fresh_user(app, id).await.expect("the account").expect("the account");
    let (am, engine) = crate::sites::instances::reach(app, &Arc::new(account), Arc::clone(instance), "", "")
        .await
        .unwrap_or_else(|thrown| panic!("{statement} : {}", said(&thrown)));
    engine
        .plain(app, &am, "", &Bson::String(statement.to_owned()))
        .await
        .unwrap_or_else(|thrown| panic!("{statement} : {}", said(&thrown)));
}

/// An installation whose runners of this machine have their agent, an account with an instance `live` on the MongoDB
/// of the test, and one `sql` on the MySQL of `AM_TEST_MYSQL` when it is set : the account, the database of its items
/// on MongoDB, and the instance of MySQL. `None` without what the tests of the agents need.
struct Streams {
    app: Arc<App>,
    /// The folder of the installation : it stays while the test runs.
    _root: tempfile::TempDir,
    user: Document,
    database: String,
    mysql: Option<Arc<Document>>,
}

impl Streams {
    async fn start(name: &str, port: &str) -> Option<Self> {
        let core =
            std::fs::canonicalize(std::env::var_os("AM_TEST_NATIVE_CORE")?).expect("the folder of the libraries");
        let redis = std::env::var("AM_TEST_REDIS").ok()?;
        let (host, redis_port) = redis.split_once(':')?;
        let nodes = format!(r#"{{nodes: [{{port: {redis_port}, host: "{host}", pass: ""}}]}}"#);
        let named = core.to_string_lossy().into_owned();
        let settings = [("am__redisExternal", nodes.as_str()), ("AM_NATIVE_CORE", named.as_str()), ("am__port", port)];
        let (app, root) = crate::testing::installation_with(name, &settings).await?;
        crate::agent::enable(&app);
        let person =
            crate::testing::person(&app, "ADMIN", &format!("{name}@example.com"), "the password of streams").await;
        let id = bson::oid::ObjectId::parse_str(person.get_str("_id").expect("an id")).expect("an id");
        let user = doc! { "_id": id, "apiPath": person.get_str("name").expect("a name") };
        let database = format!("am_test_{name}_{}", std::process::id());
        let server = std::env::var("AM_TEST_MONGODB").expect("the server of the test");
        let instances = app.meta.database().collection::<Document>(crate::app::collection::INSTANCES);
        let live = doc! {
            "user": id, "active": true, "name": "live", "type": "MONGO_DB", "connectionStringForTesting": server.as_str(),
        };
        instances.insert_one(live).await.expect("the instance");
        let mysql = match std::env::var("AM_TEST_MYSQL") {
            Ok(server) => {
                let instance = doc! {
                    "_id": bson::oid::ObjectId::new(), "user": id, "active": true, "name": "sql", "type": "MYSQL_DB",
                    "connectionStringForTesting": server.as_str(),
                };
                instances.insert_one(&instance).await.expect("the instance");
                Some(Arc::new(instance))
            }
            Err(_) => None,
        };
        app.meta.cache().invalidate(crate::app::collection::INSTANCES);
        Some(Self { app, _root: root, user, database, mysql })
    }

    /// The items of the database on MongoDB : `rows` of them, from nothing.
    async fn mongodb_items(&self, rows: i64) {
        let live = crate::testing::mongodb_of_instances().await.database(&self.database);
        let _ = live.drop().await;
        let table = live.collection::<Document>("items");
        let mut from = 1;
        while from <= rows {
            let to = (from + 9_999).min(rows);
            table.insert_many(items(from, to)).await.expect("the items");
            from = to + 1;
        }
    }

    /// The runners of a runtime : the server's own. `None` when this machine does not have the runtime.
    fn runners_of(&self, name: &str) -> Option<(Arc<dyn am_sandbox::Runtime>, Arc<am_sandbox::Sandboxes>)> {
        let runtime = am_sandbox::Runtimes::built_in().get(name).cloned().expect("a runtime");
        if !installed(runtime.as_ref()) {
            return None;
        }
        Some((runtime, Arc::clone(&self.app.sandboxes)))
    }

    async fn end(self, mysql_database: Option<String>) {
        if let (Some(instance), Some(database)) = (&self.mysql, mysql_database) {
            sql(&self.app, &self.user, instance, &format!("DROP DATABASE IF EXISTS `{database}`")).await;
        }
        let _ = crate::testing::mongodb_of_instances().await.database(&self.database).drop().await;
        crate::testing::drop_database(&self.app).await;
    }
}

/// The runtimes the streams run in, with how their functions take the rows.
const STREAM_RUNTIMES: [(&str, &[Taker]); 3] = [
    ("node", &[Taker::Function, Taker::Awaited]),
    ("bun", &[Taker::Function, Taker::Awaited]),
    ("deno", &[Taker::Function, Taker::Awaited]),
];

/// The code of every runtime of this machine reads the rows of a stream, answered by the agent of its runner : every
/// row of three bunches, in its order, whether its function is one the language waits for or not ; a function which
/// throws ends the call with what it threw, and takes no row after it. On MongoDB, and on MySQL when `AM_TEST_MYSQL` is
/// set.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_agent_of_a_runner_of_the_machine_hands_the_rows_of_a_stream_to_the_code() {
    let Some(streams) = Streams::start("native_streams", "48781").await else { return };
    streams.mongodb_items(STREAMED).await;
    let mysql_database = match &streams.mysql {
        Some(instance) => Some(mysql_items(&streams.app, &streams.user, instance, STREAMED).await),
        None => None,
    };
    let mut places = vec![("live", streams.database.clone())];
    if let Some(database) = &mysql_database {
        places.push(("sql", database.clone()));
    }
    let mut ran = Vec::new();
    for (name, takers) in STREAM_RUNTIMES {
        let Some((runtime, sandboxes)) = streams.runners_of(name) else { continue };
        for (instance, database) in &places {
            for taker in takers.iter().copied().chain([Taker::Throwing(1500)]) {
                let code = stream_code_of(name, instance, database, taker).expect("code of the runtime");
                let (ran_code, answered) =
                    run_native(&streams.app, &sandboxes, &runtime, &streams.user, code, false).await;
                let res = ran_code.res;
                assert_eq!(errors(&res), Vec::<Bson>::new(), "{name} {instance} {taker:?} : {res}");
                assert_eq!(answered, 0, "{name} {instance} {taker:?} : the agent of the runner reads the rows");
                let output = res.get_document("output").unwrap_or_else(|_| panic!("{name} {instance} : {res}"));
                if let Taker::Throwing(at) = taker {
                    #[expect(clippy::cast_precision_loss, reason = "a small number")]
                    let taken = at as f64;
                    assert_eq!(
                        number_of(output, "rows"),
                        Some(taken),
                        "{name} {instance} : no row after it : {output}"
                    );
                    let caught = output.get("caught").map(am_value::js::value::to_text).unwrap_or_default();
                    assert!(caught.contains(&format!("stopped at {at}")), "{name} {instance} : {output}");
                    continue;
                }
                #[expect(clippy::cast_precision_loss, reason = "small numbers")]
                let (rows, sum) = (STREAMED as f64, (STREAMED * (STREAMED + 1) / 2) as f64);
                assert_eq!(number_of(output, "rows"), Some(rows), "{name} {instance} {taker:?} : {output}");
                assert_eq!(number_of(output, "sum"), Some(sum), "{name} {instance} {taker:?} : {output}");
                assert_eq!(output.get("ordered"), Some(&Bson::Boolean(true)), "{name} {instance} {taker:?}");
            }
        }
        ran.push(name);
    }
    eprintln!("the agents of the runners of this machine handed the rows of streams to the code of {ran:?}");
    streams.end(mysql_database).await;
}

/// How quickly the rows of a stream reach the code of each runtime of this machine, through the agent of its runner :
/// `AM_TEST_STREAM_SPEED` rows (it does nothing without it), on MongoDB and on MySQL when `AM_TEST_MYSQL` is set. Each
/// code runs once to warm up, then three times : the best time is said.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_rows_of_a_stream_reach_the_code_of_each_runtime_at_speed() {
    let Some(rows) = std::env::var("AM_TEST_STREAM_SPEED").ok().and_then(|rows| rows.parse::<i64>().ok()) else {
        return;
    };
    let Some(streams) = Streams::start("native_stream_speed", "48783").await else { return };
    streams.mongodb_items(rows).await;
    let mysql_database = match &streams.mysql {
        Some(instance) => Some(mysql_items(&streams.app, &streams.user, instance, rows).await),
        None => None,
    };
    let mut places = vec![("live", streams.database.clone())];
    if let Some(database) = &mysql_database {
        places.push(("sql", database.clone()));
    }
    let only = std::env::var("AM_TEST_STREAM_RUNTIMES").unwrap_or_default();
    for (name, takers) in STREAM_RUNTIMES {
        if !only.is_empty() && !only.split(',').any(|wanted| wanted == name) {
            continue;
        }
        let Some((runtime, sandboxes)) = streams.runners_of(name) else { continue };
        for (instance, database) in &places {
            for taker in takers.iter().copied() {
                let code = stream_code_of(name, instance, database, taker).expect("code of the runtime");
                let mut best = Duration::MAX;
                for round in 0..4 {
                    let started = std::time::Instant::now();
                    let (ran_code, _) =
                        run_native(&streams.app, &sandboxes, &runtime, &streams.user, code.clone(), false).await;
                    let took = started.elapsed();
                    let output = ran_code.res.get_document("output").cloned().unwrap_or_default();
                    #[expect(clippy::cast_precision_loss, reason = "a count of rows")]
                    let all = rows as f64;
                    assert_eq!(number_of(&output, "rows"), Some(all), "{name} {instance} : {}", ran_code.res);
                    if round > 0 {
                        best = best.min(took);
                    }
                }
                #[expect(clippy::cast_precision_loss, reason = "a count of rows")]
                let rate = rows as f64 / best.as_secs_f64();
                eprintln!(
                    "stream speed : {name:>6} {instance:>4} {taker:?} : {rows} rows in {} ms, {rate:.0} rows/s",
                    best.as_millis()
                );
            }
        }
    }
    streams.end(mysql_database).await;
}

/// A secret saved anew is what the code reads from the next run on, through the agent of the runner of this machine :
/// the save drops what the server kept, and the server tells the agents of its runners (`{"t":"changed"}`, in the line
/// of the frames of the runs), which read the secret again before the next run. The agent answers the reads of the
/// secret itself, the server answers none of them, before and after the save.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_secret_saved_anew_is_what_the_agent_of_a_runner_reads_from_the_next_run_on() {
    let Some(core) = std::env::var_os("AM_TEST_NATIVE_CORE").map(PathBuf::from) else { return };
    let Some(redis) = std::env::var("AM_TEST_REDIS").ok() else { return };
    let Some((host, port)) = redis.split_once(':') else { return };
    let runtime = am_sandbox::Runtimes::built_in().get("node").cloned().expect("the runtime of node");
    if !installed(runtime.as_ref()) {
        return;
    }
    let core = std::fs::canonicalize(&core).expect("the folder of the libraries");
    let nodes = format!(r#"{{nodes: [{{port: {port}, host: "{host}", pass: ""}}]}}"#);
    let named = core.to_string_lossy().into_owned();
    let settings = [("am__redisExternal", nodes.as_str()), ("AM_NATIVE_CORE", named.as_str()), ("am__port", "48783")];
    let Some((app, _root)) = crate::testing::installation_with("native_secret", &settings).await else { return };
    crate::agent::enable(&app);
    let person = crate::testing::person(&app, "ADMIN", "secret@example.com", "the password of the account").await;
    let id = bson::oid::ObjectId::parse_str(person.get_str("_id").expect("an id")).expect("an id");
    let user = doc! { "_id": id, "apiPath": person.get_str("name").expect("a name") };
    let keys = |token: &str| {
        let text = am_value::json::to_string(&Bson::Document(doc! { "app": { "token": token, "list": [token, 2] } }));
        am_crypto::fixed_iv::encrypt(&text, crate::testing::DB_KEY).expect("a key of the right length")
    };
    let secrets = app.meta.database().collection::<Document>(crate::app::collection::SECRETS);
    let secret = doc! { "user": id, "name": "Default", "isDefault": true, "active": true, "keys": keys("first") };
    let secret_id = secrets.insert_one(secret).await.expect("the secret").inserted_id;
    app.meta.cache().invalidate(crate::app::collection::SECRETS);

    let code = "module.exports = async g => ({ token: await g.sys.system.getSecret('app.token'), list: await g.sys.system.getSecret(['app.list[0]', 'app.list[1]']) });".to_owned();
    for (round, expected) in ["first", "first", "second", "second", "third"].into_iter().enumerate() {
        if round == 2 || round == 4 {
            // The secret is saved anew, as the panel saves it : written, then what its save drops dropped.
            secrets
                .update_one(doc! { "_id": secret_id.clone() }, doc! { "$set": { "keys": keys(expected) } })
                .await
                .expect("saved");
            crate::sites::hooks::common::flush_all_caches(&app).await;
        }
        let (ran, answered) = run_native(&app, &app.sandboxes, &runtime, &user, code.clone(), false).await;
        assert!(errors(&ran.res).is_empty(), "round {round} : {}", ran.res);
        let output = ran.res.get_document("output").cloned().unwrap_or_default();
        assert_eq!(output.get_str("token").ok(), Some(expected), "round {round} : {}", ran.res);
        let list = output.get_array("list").cloned().unwrap_or_default();
        assert_eq!(list.first().and_then(Bson::as_str), Some(expected), "round {round} : {}", ran.res);
        assert_eq!(answered, 0, "round {round} : the agent of the runner answered the reads of the secret");
    }
    crate::testing::drop_database(&app).await;
}
