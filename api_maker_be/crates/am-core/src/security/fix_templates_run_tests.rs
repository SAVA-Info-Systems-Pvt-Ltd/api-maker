//! The code the report writes, run by the runner of each language : the row scoping hook does in every language what
//! its TypeScript does, and the guard of the internal calls the report puts into a hook lets them through. A language
//! runs on this machine when its toolchain is here, in a sandbox of its image with `AM_TEST_SANDBOX_DOCKER`, else its
//! part does nothing.
//!
//! ```sh
//! AM_TEST_SANDBOX_DOCKER=1 cargo test -p am-core --lib fix_templates::run_tests
//! ```
//!
//! The hook of a collection whose rows hang on rows persons own runs once more on a real installation, its calls of
//! `g.sys.db.query` answered by the server, with `AM_TEST_MONGODB` and `AM_TEST_REDIS`.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use am_sandbox::agent::Supply;
use am_sandbox::docker::{Docker, DockerHost};
use am_sandbox::native::{Options, Runner};
use am_sandbox::{
    Called, Calls, Code, Environment, Family, Host, Job, Link, NoCalls, Ran, Runtime, Runtimes, Sandbox, Start, There,
};
use bson::{Bson, Document, bson, doc};
use futures_util::future::BoxFuture;

use super::{RowScopeHook, ThroughStep, aggregate_api_code, caller_check_code, row_scope_hook_code, stored_key_code};
use crate::security::code::patch;

const ADMIN: &str = "608ea15e890e0c4d20101a4d";
const PATIENCE: Duration = Duration::from_secs(120);

/// The runner of a language, on this machine or in a sandbox : the sandbox goes with the value.
struct Reached {
    runner: Option<Runner>,
    sandbox: Option<(Sandbox, Arc<Link>)>,
    folder: Option<PathBuf>,
}

impl Reached {
    fn link(&self) -> &Link {
        match (&self.sandbox, &self.runner) {
            (Some((_, link)), _) => link,
            (None, Some(runner)) => runner.link(),
            (None, None) => unreachable!("a runner or a sandbox"),
        }
    }

    async fn leave(self) {
        if let Some((sandbox, _)) = &self.sandbox {
            sandbox.remove().await;
        }
    }
}

/// A test which fails does not leave its sandbox, or the folder of its runner, behind.
impl Drop for Reached {
    fn drop(&mut self) {
        if let Some((sandbox, _)) = &self.sandbox {
            let _ = std::process::Command::new("docker").args(["rm", "-f", &sandbox.name]).output();
        }
        // The runner stops before its folder goes.
        drop(self.runner.take());
        if let Some(folder) = &self.folder {
            crate::testing::remove_folder(folder);
        }
    }
}

/// The runner of a language : on this machine when its program is here, else in a sandbox of its image when the
/// tests may start them, else none.
async fn reach(runtime: &Arc<dyn Runtime>) -> Option<Reached> {
    let installed = ["--version", "version"].iter().any(|asked| {
        std::process::Command::new(runtime.native_program())
            .arg(asked)
            .output()
            .is_ok_and(|output| output.status.success())
    });
    if installed && std::env::var_os("AM_TEST_LANGUAGES_IN_DOCKER").is_none() {
        let folder =
            std::env::temp_dir().join(format!("am-sandbox-report-{}-{}", runtime.name(), uuid::Uuid::new_v4()));
        let home = folder.join("runners");
        Runtimes::built_in().install(&home).expect("the files of the runners");
        let options = Options {
            temp: Some(folder.join("work")),
            working_folder: Some(folder.join("work")),
            patience: Duration::from_secs(600),
            ..Options::default()
        };
        let runner = Runner::start(runtime.as_ref(), &home, &options).await.expect("a runner");
        return Some(Reached { runner: Some(runner), sandbox: None, folder: Some(folder) });
    }
    std::env::var_os("AM_TEST_SANDBOX_DOCKER")?;
    let docker = Docker::local();
    if !docker.is_there().await {
        return None;
    }
    let supply = Supply {
        named: std::env::var_os("AM_TEST_SANDBOX_AGENT").map(PathBuf::from),
        beside: None,
        cache: std::env::temp_dir().join("am-sandbox-test-agent"),
        builder: String::new(),
    };
    let host: Arc<dyn Host> = Arc::new(DockerHost::new(docker, "am/sandbox-test-languages", supply, None));
    let environment = Environment::plain(Arc::clone(runtime));
    let image = host.image(&environment, ADMIN).await.expect("an image");
    let start = Start {
        name: format!("AM____test____report____{}____{}", runtime.name(), uuid::Uuid::new_v4().simple()),
        image,
        binds: Vec::new(),
        env: Vec::new(),
        port: None,
        patience: Duration::from_secs(120),
        token: uuid::Uuid::new_v4().simple().to_string(),
        limits: am_sandbox::house::Limits::default(),
    };
    let sandbox = Sandbox::start(&host, &start).await.expect("a sandbox");
    let link = sandbox.link(runtime.as_ref(), PATIENCE, None).await.expect("a runner");
    Some(Reached { runner: None, sandbox: Some((sandbox, link)), folder: None })
}

/// The code as its runner takes it : TypeScript compiled.
async fn runnable(code: &str, family: Family) -> String {
    crate::sites::hooks::common::compiled_in(code, Some(family.language().0)).await.expect("compiled").code
}

/// A run of the hook on a request of the API `api` by the person `person` (none : no person token).
async fn ran(link: &Link, code: &str, api: &str, person: Option<i32>, req: Document) -> Ran {
    ran_with(link, code, api, person, req, Arc::new(NoCalls)).await
}

/// [`ran`], the calls of the code answered by `calls`.
async fn ran_with(
    link: &Link,
    code: &str,
    api: &str,
    person: Option<i32>,
    mut req: Document,
    calls: Arc<dyn Calls>,
) -> Ran {
    let auth = match person {
        Some(id) => doc! { "authAMDB": { "_id": id, "first_name": "P" } },
        None => doc! {},
    };
    req.insert("auth", auth);
    req.insert("reqInfo", doc! { "apiInfo": { "id": api } });
    if !req.contains_key("isApiRequestFromUser") {
        req.insert("isApiRequestFromUser", true);
    }
    for part in ["query", "params", "headers"] {
        if !req.contains_key(part) {
            req.insert(part, doc! {});
        }
    }
    let job = Job {
        admin: ADMIN.to_owned(),
        admin_path: "test".to_owned(),
        codes: vec![Code {
            api_category: "INSTANCE_APIS".to_owned(),
            code: code.to_owned(),
            kind: Some("pre_hook".to_owned()),
            name: Some("Row scope - orders".to_owned()),
            ..Code::default()
        }],
        req,
        res: doc! { "errors": [] },
        classes: None,
        classes_version: None,
        plain: true,
        kept: Vec::new(),
        keeps_output: false,
    };
    link.run(&job, calls, Some(PATIENCE)).await.expect("a run")
}

fn errors(ran: &Ran) -> Vec<Document> {
    ran.res
        .get_array("errors")
        .map(|errors| errors.iter().filter_map(|error| error.as_document().cloned()).collect())
        .unwrap_or_default()
}

/// The status the server answers a run with : the one the code named (`g.res.statusCode`), else the code of its first
/// error ([`crate::response`]).
fn status(ran: &Ran) -> Option<f64> {
    number(ran.res.get("statusCode")).or_else(|| errors(ran).first().and_then(|error| number(error.get("code"))))
}

/// A number, whichever kind of number of BSON the JSON of the runner became.
fn number(value: Option<&Bson>) -> Option<f64> {
    match value? {
        Bson::Int32(number) => Some(f64::from(*number)),
        #[expect(clippy::cast_precision_loss, reason = "small numbers")]
        Bson::Int64(number) => Some(*number as f64),
        Bson::Double(number) => Some(*number),
        _ => None,
    }
}

/// The owner a filter keeps the rows to : `{ customer_id: 7 }`, alone or ANDed with the filter of the caller.
fn owner_of(filter: &Document) -> (Option<f64>, Option<Document>) {
    if let Some(owner) = number(filter.get("customer_id")) {
        return (Some(owner), None);
    }
    let parts: Vec<Document> = filter
        .get_array("$and")
        .map(|parts| parts.iter().filter_map(Bson::as_document).cloned().collect())
        .unwrap_or_default();
    match parts.as_slice() {
        [caller, scope] => (number(scope.get("customer_id")), Some(caller.clone())),
        _ => (None, None),
    }
}

fn hook_in(family: Family, guard: bool) -> String {
    row_scope_hook_code(&RowScopeHook {
        level: "COLLECTION".to_owned(),
        owner_column: "customer_id".to_owned(),
        identity: "authAMDB".to_owned(),
        identity_field: "_id".to_owned(),
        deny_unscopable_apis: true,
        stamp_owner_on_writes: true,
        guard_internal_calls: guard,
        generated_at: Some(0),
        language: Some(family),
        ..RowScopeHook::default()
    })
}

/// What the hook of the report does to the requests of every family of APIs, in one language.
async fn scopes_as_its_typescript_does(family: Family, link: &Link, code: &str) {
    let name = family.label();
    // Get all, with a filter of the caller : ANDed with the owner, never replaced.
    let answer = ran(link, code, "SCHEMA_GET_ALL", Some(7), doc! { "query": { "find": { "status": "open" } } }).await;
    assert_eq!(errors(&answer), [], "{name}");
    let find = answer
        .req
        .get_document("query")
        .and_then(|query| query.get_document("find"))
        .unwrap_or_else(|_| panic!("{name} : {:?}", answer.req));
    assert_eq!(owner_of(find), (Some(7.0), Some(doc! { "status": "open" })), "{name} : {find}");
    // A caller which names another owner gets both conditions : no row.
    let answer = ran(link, code, "GEN_GET_ALL", Some(7), doc! { "query": { "find": { "customer_id": 9 } } }).await;
    let find = answer
        .req
        .get_document("query")
        .and_then(|query| query.get_document("find"))
        .unwrap_or_else(|_| panic!("{name} : {:?}", answer.req));
    let (owner, caller) = owner_of(find);
    assert_eq!(owner, Some(7.0), "{name} : {find}");
    assert_eq!(caller.as_ref().and_then(|caller| number(caller.get("customer_id"))), Some(9.0), "{name} : {find}");
    // Get all without a filter : the owner alone.
    let answer = ran(link, code, "SCHEMA_GET_ALL", Some(7), doc! {}).await;
    let find = answer
        .req
        .get_document("query")
        .and_then(|query| query.get_document("find"))
        .unwrap_or_else(|_| panic!("{name} : {:?}", answer.req));
    assert_eq!(owner_of(find), (Some(7.0), None), "{name} : {find}");
    // Update by id : the filter of the id is scoped, and the owner of the row can not be handed over.
    let answer =
        ran(link, code, "SCHEMA_PUT_UPDATE_BY_ID", Some(7), doc! { "body": { "customer_id": 9, "total": 3 } }).await;
    assert_eq!(errors(&answer), [], "{name}");
    let body = answer.req.get_document("body").unwrap_or_else(|_| panic!("{name} : {:?}", answer.req));
    assert_eq!(number(body.get("customer_id")), Some(7.0), "{name} : {body}");
    assert_eq!(number(body.get("total")), Some(3.0), "{name} : {body}");
    // Query : body.find, ANDed.
    let answer = ran(
        link,
        code,
        "SCHEMA_POST_QUERY",
        Some(7),
        doc! { "body": { "find": { "total": { "$gt": 5 } }, "limit": 10 } },
    )
    .await;
    assert_eq!(errors(&answer), [], "{name}");
    let body = answer.req.get_document("body").unwrap_or_else(|_| panic!("{name} : {:?}", answer.req));
    let find = body.get_document("find").unwrap_or_else(|_| panic!("{name} : {body}"));
    let (owner, caller) = owner_of(find);
    assert_eq!(owner, Some(7.0), "{name} : {find}");
    assert!(caller.is_some_and(|caller| caller.contains_key("total")), "{name} : {find}");
    assert_eq!(number(body.get("limit")), Some(10.0), "{name} : the rest of the body stays");
    // Count with no body at all : a filter of the owner.
    let answer = ran(link, code, "SCHEMA_POST_COUNT", Some(7), doc! {}).await;
    assert_eq!(errors(&answer), [], "{name}");
    let find = answer
        .req
        .get_document("body")
        .and_then(|body| body.get_document("find"))
        .unwrap_or_else(|_| panic!("{name} : {:?}", answer.req));
    assert_eq!(owner_of(find), (Some(7.0), None), "{name} : {find}");
    // Update many : the rows of the person, and the owner of what is written is the person.
    let answer = ran(
        link,
        code,
        "SCHEMA_UPDATE_MANY",
        Some(7),
        doc! { "body": { "find": {}, "updateData": { "customer_id": 9, "status": "x" } } },
    )
    .await;
    assert_eq!(errors(&answer), [], "{name}");
    let body = answer.req.get_document("body").unwrap_or_else(|_| panic!("{name} : {:?}", answer.req));
    assert_eq!(
        number(body.get_document("updateData").ok().and_then(|data| data.get("customer_id"))),
        Some(7.0),
        "{name} : {body}"
    );
    assert_eq!(
        owner_of(body.get_document("find").unwrap_or_else(|_| panic!("{name} : {body}"))).0,
        Some(7.0),
        "{name} : {body}"
    );
    // Saves : every row stamped with the person, whatever the caller wrote.
    let answer = ran(
        link,
        code,
        "SCHEMA_POST_BULK_INSERT",
        Some(7),
        doc! { "body": [{ "customer_id": 9, "total": 1 }, { "total": 2 }] },
    )
    .await;
    assert_eq!(errors(&answer), [], "{name}");
    let rows = answer.req.get_array("body").unwrap_or_else(|_| panic!("{name} : {:?}", answer.req));
    assert_eq!(rows.len(), 2, "{name}");
    for row in rows {
        assert_eq!(number(row.as_document().and_then(|row| row.get("customer_id"))), Some(7.0), "{name} : {row}");
    }
    let answer = ran(link, code, "GEN_MASTER_SAVE", Some(7), doc! { "body": { "total": 4 } }).await;
    assert_eq!(errors(&answer), [], "{name}");
    assert_eq!(
        number(answer.req.get_document("body").ok().and_then(|body| body.get("customer_id"))),
        Some(7.0),
        "{name} : {:?}",
        answer.req
    );
    // Aggregate and distinct are refused : they can not be scoped.
    for api in ["SCHEMA_POST_AGGREGATE", "GEN_GET_DISTINCT"] {
        let answer = ran(link, code, api, Some(7), doc! { "body": { "pipeline": [] } }).await;
        assert_eq!(errors(&answer).len(), 1, "{name} {api} : {:?}", answer.res);
        assert_eq!(status(&answer), Some(403.0), "{name} {api} : {:?}", answer.res);
    }
    // No person token : refused.
    let answer = ran(link, code, "SCHEMA_GET_ALL", None, doc! {}).await;
    assert_eq!(errors(&answer).len(), 1, "{name} : {:?}", answer.res);
    assert_eq!(status(&answer), Some(401.0), "{name} : {:?}", answer.res);
}

/// Every language whose runner can be reached : the hook of the report scopes every family of APIs as the one of
/// TypeScript does, an internal call goes through it unscoped, and the guard the report adds to a hook without one
/// makes it so.
#[tokio::test]
async fn the_row_scope_hook_of_the_report_scopes_rows_in_every_language() {
    let runtimes = Runtimes::built_in();
    for family in Family::ALL {
        let Some(runtime) = runtimes.of_family(family, None).cloned() else { continue };
        let Some(reached) = reach(&runtime).await else {
            eprintln!("{} : no runner here (AM_TEST_SANDBOX_DOCKER=1 starts a sandbox for it)", family.label());
            continue;
        };
        let name = family.label();
        eprintln!("{name} : {}", if reached.sandbox.is_some() { "in a sandbox" } else { "on this machine" });
        let link = reached.link();
        let code = runnable(&hook_in(family, true), family).await;
        scopes_as_its_typescript_does(family, link, &code).await;
        // An internal call (a custom API, a scheduler) goes through unscoped : nothing of the request changes.
        let internal = doc! { "query": { "find": { "status": "open" } }, "isApiRequestFromUser": false };
        let answer = ran(link, &code, "SCHEMA_GET_ALL", None, internal.clone()).await;
        assert_eq!(errors(&answer), [], "{name}");
        assert!(
            answer.req.get("query").is_none_or(|query| query == &bson!({ "find": { "status": "open" } })),
            "{name} : {:?}",
            answer.req
        );
        // Without the guard an internal call is a call without a person : refused. The guard the report puts at the
        // top of main lets it through, and the hook still scopes the persons.
        let unguarded = hook_in(family, false);
        let answer = ran(link, &runnable(&unguarded, family).await, "SCHEMA_GET_ALL", None, internal.clone()).await;
        assert_eq!(errors(&answer).len(), 1, "{name} : {:?}", answer.res);
        let guarded = patch::add_internal_guard(&unguarded, family).unwrap_or_else(|| panic!("{name} : a main"));
        let guarded = runnable(&guarded, family).await;
        let answer = ran(link, &guarded, "SCHEMA_GET_ALL", None, internal).await;
        assert_eq!(errors(&answer), [], "{name} : {:?}", answer.res);
        scopes_as_its_typescript_does(family, link, &guarded).await;
        reached.leave().await;
    }
}

/// Answers `g.sys.db.query` from two tables kept here, and notes what each call asked for : `orders` (1 and 2 of the
/// person 7, 3 of the person 9) and `order_items` (10 and 12 on the orders of 7, 11 on the one of 9). A filter is one
/// `{ column: { $in: [...] } }` (or a value) per column. Any other call is refused.
#[derive(Default)]
struct Tables {
    asked: parking_lot::Mutex<Vec<Document>>,
}

impl Tables {
    fn rows(table: &str) -> Vec<Document> {
        match table {
            "orders" => vec![
                doc! { "id": 1, "customer_id": 7, "total": 5 },
                doc! { "id": 2, "customer_id": 7, "total": 6 },
                doc! { "id": 3, "customer_id": 9, "total": 7 },
            ],
            "order_items" => vec![
                doc! { "id": 10, "order_id": 1 },
                doc! { "id": 11, "order_id": 3 },
                doc! { "id": 12, "order_id": 2 },
            ],
            _ => Vec::new(),
        }
    }

    /// What the calls asked for so far, taken.
    fn taken(&self) -> Vec<Document> {
        std::mem::take(&mut *self.asked.lock())
    }
}

/// Whether two values are the same key : numbers whatever their kind, a number and the text of it.
fn same(held: &Bson, given: &Bson) -> bool {
    match (number(Some(held)), number(Some(given)), held, given) {
        (Some(held), Some(given), _, _) => (held - given).abs() < f64::EPSILON,
        (_, _, Bson::String(held), Bson::String(given)) => held == given,
        (Some(held), None, _, Bson::String(given)) | (None, Some(held), Bson::String(given), _) => {
            given.parse::<f64>().is_ok_and(|given| (held - given).abs() < f64::EPSILON)
        }
        _ => false,
    }
}

impl Calls for Tables {
    fn call<'a>(&'a self, api: &'a str, args: Vec<Bson>, there: Arc<dyn There>) -> BoxFuture<'a, Called> {
        Box::pin(async move {
            if api != "db.query" {
                return NoCalls.call(api, args, there).await;
            }
            let asked = args.first().and_then(Bson::as_document).cloned().unwrap_or_default();
            self.asked.lock().push(asked.clone());
            let find = asked.get_document("find").cloned().unwrap_or_default();
            let found: Vec<Bson> = Self::rows(asked.get_str("collection").unwrap_or_default())
                .into_iter()
                .filter(|row| {
                    find.iter().all(|(column, wanted)| {
                        let values = wanted
                            .as_document()
                            .and_then(|wanted| wanted.get_array("$in").ok())
                            .cloned()
                            .unwrap_or_else(|| vec![wanted.clone()]);
                        values.iter().any(|value| row.get(column).is_some_and(|held| same(held, value)))
                    })
                })
                .map(Bson::Document)
                .collect();
            Called { outcome: Ok(Bson::Array(found)), logs: Vec::new(), written: None }
        })
    }
}

/// The hook of the items of the orders (each hangs on an order by `order_id`, persons own the orders by
/// `customer_id`), or, two tables away, of the notes of the items (by `item_id`).
fn through_hook_in(family: Family, tables: usize) -> String {
    through_hook_with(family, tables, None)
}

/// [`through_hook_in`], with a column which says who wrote a row.
fn through_hook_with(family: Family, tables: usize, author: Option<&str>) -> String {
    let step = |collection: &str, by: &str| ThroughStep {
        instance: "mysql".to_owned(),
        database: "shop".to_owned(),
        collection: collection.to_owned(),
        by: by.to_owned(),
        key: "id".to_owned(),
    };
    let (link, through) = if tables == 1 {
        ("order_id", vec![step("orders", "customer_id")])
    } else {
        ("item_id", vec![step("orders", "customer_id"), step("order_items", "order_id")])
    };
    row_scope_hook_code(&RowScopeHook {
        level: "COLLECTION".to_owned(),
        owner_column: link.to_owned(),
        identity: "authAMDB".to_owned(),
        identity_field: "_id".to_owned(),
        deny_unscopable_apis: true,
        stamp_owner_on_writes: true,
        guard_internal_calls: true,
        generated_at: Some(0),
        language: Some(family),
        through,
        author_column: author.map(str::to_owned),
        ..RowScopeHook::default()
    })
}

/// The keys a filter keeps the rows to by `column` (`{ order_id: { $in: [1, 2] } }`), alone or ANDed with the filter
/// of the caller.
fn kept_by(filter: &Document, column: &str) -> (Option<Vec<f64>>, Option<Document>) {
    let keys = |filter: &Document| {
        filter
            .get_document(column)
            .ok()
            .and_then(|kept| kept.get_array("$in").ok())
            .map(|keys| keys.iter().filter_map(|key| number(Some(key))).collect::<Vec<f64>>())
    };
    if let Some(kept) = keys(filter) {
        return (Some(kept), None);
    }
    let parts: Vec<Document> = filter
        .get_array("$and")
        .map(|parts| parts.iter().filter_map(Bson::as_document).cloned().collect())
        .unwrap_or_default();
    match parts.as_slice() {
        [caller, scope] => (keys(scope), Some(caller.clone())),
        _ => (None, None),
    }
}

fn find_of(ran: &Ran, part: &str, name: &str) -> Document {
    ran.req
        .get_document(part)
        .and_then(|part| part.get_document("find"))
        .cloned()
        .unwrap_or_else(|_| panic!("{name} : {:?}", ran.req))
}

/// What the hook of the items does to the requests of every family of APIs, in one language : the rows of the items
/// of the orders 1 and 2 of the person 7.
async fn scopes_through_as_its_typescript_does(family: Family, link: &Link, code: &str) {
    let name = family.label();
    let tables = Arc::new(Tables::default());
    let run = |api: &'static str, person: Option<i32>, req: Document| {
        let calls: Arc<dyn Calls> = tables.clone();
        async move { ran_with(link, code, api, person, req, calls).await }
    };
    // Get all, with a filter of the caller : ANDed with the keys of the orders of the person, never replaced.
    let answer = run("SCHEMA_GET_ALL", Some(7), doc! { "query": { "find": { "status": "open" } } }).await;
    assert_eq!(errors(&answer), [], "{name}");
    let find = find_of(&answer, "query", name);
    assert_eq!(kept_by(&find, "order_id"), (Some(vec![1.0, 2.0]), Some(doc! { "status": "open" })), "{name} : {find}");
    // The orders of the person, read without the hooks of their table.
    let asked = tables.taken();
    assert_eq!(asked.len(), 1, "{name} : {asked:?}");
    let query = &asked[0];
    assert_eq!(
        (query.get_str("instance").ok(), query.get_str("database").ok(), query.get_str("collection").ok()),
        (Some("mysql"), Some("shop"), Some("orders")),
        "{name} : {query}"
    );
    let owner = query.get_document("find").ok().and_then(|find| kept_by(find, "customer_id").0);
    assert_eq!(owner, Some(vec![7.0]), "{name} : {query}");
    assert_eq!(query.get("select").map(to_text_of), Some("id".to_owned()), "{name} : {query}");
    assert_eq!(query.get_bool("skipHookRunning").ok(), Some(true), "{name} : {query}");

    // Get all without a filter : the keys alone ; a person without orders : no key, no row.
    let answer = run("GEN_GET_ALL", Some(7), doc! {}).await;
    assert_eq!(kept_by(&find_of(&answer, "query", name), "order_id"), (Some(vec![1.0, 2.0]), None), "{name}");
    let answer = run("SCHEMA_GET_ALL", Some(8), doc! {}).await;
    assert_eq!(errors(&answer), [], "{name}");
    assert_eq!(kept_by(&find_of(&answer, "query", name), "order_id"), (Some(Vec::new()), None), "{name}");

    // Update by id : the filter of the id is scoped. A row is moved under an order of the person only : the key is
    // written as the orders hold it ; under an order of another person, refused ; a change which names no order
    // leaves it alone.
    let answer = run("SCHEMA_PUT_UPDATE_BY_ID", Some(7), doc! { "body": { "order_id": "2", "qty": 3 } }).await;
    assert_eq!(errors(&answer), [], "{name}");
    let body = answer.req.get_document("body").unwrap_or_else(|_| panic!("{name} : {:?}", answer.req));
    assert_eq!(number(body.get("order_id")), Some(2.0), "{name} : {body}");
    assert!(!matches!(body.get("order_id"), Some(Bson::String(_))), "{name} : {body}");
    assert_eq!(number(body.get("qty")), Some(3.0), "{name} : {body}");
    assert_eq!(kept_by(&find_of(&answer, "query", name), "order_id").0, Some(vec![1.0, 2.0]), "{name}");
    let answer = run("GEN_PUT_REPLACE_BY_ID", Some(7), doc! { "body": { "order_id": 3, "qty": 3 } }).await;
    assert_eq!(status(&answer), Some(403.0), "{name} : {:?}", answer.res);
    let message = errors(&answer).first().and_then(|error| error.get_str("message").ok().map(str::to_owned));
    assert_eq!(message.as_deref(), Some("\"order_id\" does not name a row of \"orders\" which is yours."), "{name}");
    // (The runner hands back the parts of the request the hook changed only.)
    let answer = run("SCHEMA_PUT_UPDATE_BY_ID", Some(7), doc! { "body": { "qty": 4 } }).await;
    assert_eq!(errors(&answer), [], "{name}");
    assert!(answer.req.get("body").is_none_or(|body| body == &bson!({ "qty": 4 })), "{name} : {:?}", answer.req);

    // Query : body.find, ANDed, the rest of the body kept. Count with no body : the keys.
    let answer =
        run("SCHEMA_POST_QUERY", Some(7), doc! { "body": { "find": { "total": { "$gt": 5 } }, "limit": 10 } }).await;
    assert_eq!(errors(&answer), [], "{name}");
    let (kept, caller) = kept_by(&find_of(&answer, "body", name), "order_id");
    assert_eq!(kept, Some(vec![1.0, 2.0]), "{name}");
    assert!(caller.is_some_and(|caller| caller.contains_key("total")), "{name}");
    let answer = run("SCHEMA_POST_COUNT", Some(7), doc! {}).await;
    assert_eq!(errors(&answer), [], "{name}");
    assert_eq!(kept_by(&find_of(&answer, "body", name), "order_id"), (Some(vec![1.0, 2.0]), None), "{name}");

    // Update many : the rows of the person ; what is written moves no row under an order of another person.
    let answer =
        run("SCHEMA_UPDATE_MANY", Some(7), doc! { "body": { "find": {}, "updateData": { "status": "x" } } }).await;
    assert_eq!(errors(&answer), [], "{name}");
    assert_eq!(kept_by(&find_of(&answer, "body", name), "order_id").0, Some(vec![1.0, 2.0]), "{name}");
    let answer =
        run("GEN_UPDATE_MANY", Some(7), doc! { "body": { "find": {}, "updateData": { "order_id": 3 } } }).await;
    assert_eq!(status(&answer), Some(403.0), "{name} : {:?}", answer.res);

    // Saves : every row under an order of the person, whatever the caller wrote ; one row of another person's order,
    // or a row of an order sent in its place, and nothing is saved.
    let answer = run(
        "SCHEMA_POST_BULK_INSERT",
        Some(7),
        doc! { "body": [{ "order_id": 1, "qty": 1 }, { "order_id": "2", "qty": 2 }] },
    )
    .await;
    assert_eq!(errors(&answer), [], "{name}");
    let rows = answer.req.get_array("body").unwrap_or_else(|_| panic!("{name} : {:?}", answer.req));
    let linked: Vec<Option<f64>> =
        rows.iter().map(|row| number(row.as_document().and_then(|row| row.get("order_id")))).collect();
    assert_eq!(linked, [Some(1.0), Some(2.0)], "{name} : {rows:?}");
    for body in [bson!([{ "order_id": 1 }, { "order_id": 3 }]), bson!([{ "order_id": { "customer_id": 9 } }])] {
        let answer = run("GEN_POST_BULK_INSERT", Some(7), doc! { "body": body.clone() }).await;
        assert_eq!(status(&answer), Some(403.0), "{name} {body} : {:?}", answer.res);
    }
    let answer = run("GEN_MASTER_SAVE", Some(7), doc! { "body": { "order_id": 2, "qty": 4 } }).await;
    assert_eq!(errors(&answer), [], "{name}");
    assert!(
        answer
            .req
            .get("body")
            .is_none_or(|body| number(body.as_document().and_then(|body| body.get("order_id"))) == Some(2.0)),
        "{name} : {:?}",
        answer.req
    );

    // Aggregate and distinct are refused ; no person token : refused before anything is read.
    for api in ["SCHEMA_POST_AGGREGATE", "GEN_GET_DISTINCT"] {
        let answer = run(api, Some(7), doc! { "body": { "pipeline": [] } }).await;
        assert_eq!(status(&answer), Some(403.0), "{name} {api} : {:?}", answer.res);
    }
    tables.taken();
    let answer = run("SCHEMA_GET_ALL", None, doc! {}).await;
    assert_eq!(status(&answer), Some(401.0), "{name} : {:?}", answer.res);
    // An internal call goes through unscoped, and reads nothing.
    let internal = doc! { "query": { "find": { "status": "open" } }, "isApiRequestFromUser": false };
    let answer = run("SCHEMA_GET_ALL", None, internal).await;
    assert_eq!(errors(&answer), [], "{name}");
    assert!(
        answer.req.get("query").is_none_or(|query| query == &bson!({ "find": { "status": "open" } })),
        "{name} : {:?}",
        answer.req
    );
    assert_eq!(tables.taken(), Vec::<Document>::new(), "{name}");
}

/// What the hook does with the column which says who wrote a row : the person of the token on every new row, and in the
/// place of whoever a change names ; a change which names nobody leaves it alone, and no filter asks for it (a row
/// another person wrote under an order of the person is read).
async fn stamps_who_wrote_a_row(family: Family, link: &Link, code: &str) {
    let name = family.label();
    let run = |api: &'static str, body: Bson| async move {
        let calls: Arc<dyn Calls> = Arc::new(Tables::default());
        ran_with(link, code, api, Some(7), doc! { "body": body }, calls).await
    };
    let author = |row: Option<&Bson>| number(row.and_then(Bson::as_document).and_then(|row| row.get("written_by")));
    let answer = run("SCHEMA_POST_BULK_INSERT", bson!([{ "order_id": 1, "written_by": 9 }, { "order_id": 2 }])).await;
    assert_eq!(errors(&answer), [], "{name}");
    let rows = answer.req.get_array("body").unwrap_or_else(|_| panic!("{name} : {:?}", answer.req));
    assert_eq!(rows.iter().map(|row| author(Some(row))).collect::<Vec<_>>(), [Some(7.0), Some(7.0)], "{name}");
    let answer = run("GEN_MASTER_SAVE", bson!({ "order_id": 2, "written_by": 9 })).await;
    assert_eq!(author(answer.req.get("body")), Some(7.0), "{name} : {:?}", answer.req);
    let answer = run("SCHEMA_PUT_UPDATE_BY_ID", bson!({ "written_by": 9, "qty": 1 })).await;
    assert_eq!(author(answer.req.get("body")), Some(7.0), "{name} : {:?}", answer.req);
    let answer = run("SCHEMA_PUT_UPDATE_BY_ID", bson!({ "qty": 1 })).await;
    assert_eq!(errors(&answer), [], "{name}");
    assert_eq!(author(answer.req.get("body")), None, "{name} : {:?}", answer.req);
    let answer = run("SCHEMA_UPDATE_MANY", bson!({ "find": {}, "updateData": { "written_by": 9 } })).await;
    let changed = answer.req.get_document("body").ok().and_then(|body| body.get("updateData")).cloned();
    assert_eq!(author(changed.as_ref()), Some(7.0), "{name} : {:?}", answer.req);
    assert!(!am_value::json::document_to_string(&find_of(&answer, "body", name)).contains("written_by"), "{name}");
}

/// What the hook of the notes of the items does, two tables away : the notes of the items of the orders of the person.
async fn scopes_two_tables_away(family: Family, link: &Link, code: &str) {
    let name = family.label();
    let tables = Arc::new(Tables::default());
    let calls = || -> Arc<dyn Calls> { tables.clone() };
    let answer = ran_with(link, code, "SCHEMA_POST_QUERY", Some(7), doc! { "body": { "find": {} } }, calls()).await;
    assert_eq!(errors(&answer), [], "{name}");
    assert_eq!(kept_by(&find_of(&answer, "body", name), "item_id"), (Some(vec![10.0, 12.0]), None), "{name}");
    // The orders of the person, then the items on them.
    let asked = tables.taken();
    let tables_asked: Vec<&str> = asked.iter().filter_map(|query| query.get_str("collection").ok()).collect();
    assert_eq!(tables_asked, ["orders", "order_items"], "{name}");
    assert_eq!(
        asked[1].get_document("find").ok().and_then(|find| kept_by(find, "order_id").0),
        Some(vec![1.0, 2.0]),
        "{name} : {asked:?}"
    );
    let note = |item: i32| doc! { "body": [{ "item_id": item, "text": "hi" }] };
    let answer = ran_with(link, code, "SCHEMA_POST_BULK_INSERT", Some(7), note(12), calls()).await;
    assert_eq!(errors(&answer), [], "{name}");
    let answer = ran_with(link, code, "SCHEMA_POST_BULK_INSERT", Some(7), note(11), calls()).await;
    assert_eq!(status(&answer), Some(403.0), "{name} : {:?}", answer.res);
    let message = errors(&answer).first().and_then(|error| error.get_str("message").ok().map(str::to_owned));
    assert_eq!(
        message.as_deref(),
        Some("\"item_id\" does not name a row of \"order_items\" which is yours."),
        "{name}"
    );
}

/// A value as a text : what `select` was given.
fn to_text_of(value: &Bson) -> String {
    match value {
        Bson::String(text) => text.clone(),
        other => other.to_string(),
    }
}

/// Every language whose runner can be reached : the hook of a collection whose rows hang on rows persons own reads the
/// keys of the rows of the person with `g.sys.db.query` (without the hooks of those tables), keeps every family of
/// APIs to the rows which hang on them, and checks the row each write names, one or two tables away.
#[tokio::test]
async fn the_hook_through_the_rows_of_the_person_scopes_rows_in_every_language() {
    let runtimes = Runtimes::built_in();
    for family in Family::ALL {
        let Some(runtime) = runtimes.of_family(family, None).cloned() else { continue };
        let Some(reached) = reach(&runtime).await else {
            eprintln!("{} : no runner here (AM_TEST_SANDBOX_DOCKER=1 starts a sandbox for it)", family.label());
            continue;
        };
        eprintln!(
            "{} : {}",
            family.label(),
            if reached.sandbox.is_some() { "in a sandbox" } else { "on this machine" }
        );
        let link = reached.link();
        let code = runnable(&through_hook_in(family, 1), family).await;
        scopes_through_as_its_typescript_does(family, link, &code).await;
        let code = runnable(&through_hook_in(family, 2), family).await;
        scopes_two_tables_away(family, link, &code).await;
        let code = runnable(&through_hook_with(family, 1, Some("written_by")), family).await;
        scopes_through_as_its_typescript_does(family, link, &code).await;
        stamps_who_wrote_a_row(family, link, &code).await;
        reached.leave().await;
    }
}

/// A MongoDB which answers every aggregate with one row, and keeps what it was asked.
#[derive(Default)]
struct Counted {
    asked: parking_lot::Mutex<Vec<Document>>,
}

impl Calls for Counted {
    fn call<'a>(&'a self, api: &'a str, args: Vec<Bson>, there: Arc<dyn There>) -> BoxFuture<'a, Called> {
        Box::pin(async move {
            if api != "db.aggregate" {
                return NoCalls.call(api, args, there).await;
            }
            self.asked.lock().push(args.first().and_then(Bson::as_document).cloned().unwrap_or_default());
            Called { outcome: Ok(bson!([{ "_id": "Pune", "count": 3 }])), logs: Vec::new(), written: None }
        })
    }
}

/// Every language whose runner can be reached : the custom API which takes the place of an aggregate API runs the
/// pipeline of its code with the value of the caller, and refuses an operator in the place of the value before anything
/// is asked of the database.
#[tokio::test]
async fn the_code_in_the_place_of_an_aggregate_api_runs_in_every_language() {
    let runtimes = Runtimes::built_in();
    for family in Family::ALL {
        let Some(runtime) = runtimes.of_family(family, None).cloned() else { continue };
        let Some(reached) = reach(&runtime).await else {
            eprintln!("{} : no runner here (AM_TEST_SANDBOX_DOCKER=1 starts a sandbox for it)", family.label());
            continue;
        };
        let name = family.label();
        let code = aggregate_api_code(family, ["mongodb", "shop", "orders"], "status", "city");
        let code = runnable(&code, family).await;
        let link = reached.link();

        let database = Arc::new(Counted::default());
        let given = doc! { "body": { "status": "it's \"PAID\"" } };
        let answered = ran_with(link, &code, "CUSTOM_API", None, given, Arc::clone(&database) as Arc<dyn Calls>).await;
        assert!(errors(&answered).is_empty(), "{name} : {:?}", errors(&answered));
        let asked = database.asked.lock().clone();
        let [asked] = &asked[..] else { panic!("{name} : one aggregate, not {asked:?}") };
        let of = |key: &str| asked.get_str(key).unwrap_or_default().to_owned();
        assert_eq!([of("instance"), of("database"), of("collection")], ["mongodb", "shop", "orders"], "{name}");
        let stages = am_value::json::to_string(asked.get("aggregateQuery").expect("a pipeline"));
        let sorted = |text: &str| {
            let mut letters: Vec<char> = text.chars().collect();
            letters.sort_unstable();
            letters
        };
        let expected = r#"[{"$match":{"status":"it's \"PAID\""}},{"$group":{"_id":"$city","count":{"$sum":1}}},{"$sort":{"count":-1}},{"$limit":100}]"#;
        // (A map of some languages keeps no order of its keys.)
        assert_eq!(sorted(&stages), sorted(expected), "{name} : {stages}");
        let rows = answered.res.get("output").map(am_value::json::to_string).unwrap_or_default();
        assert!(rows.contains("Pune"), "{name} : {rows}");

        for body in [doc! { "status": { "$ne": Bson::Null } }, doc! {}] {
            let database = Arc::new(Counted::default());
            let given = doc! { "body": body.clone() };
            let refused =
                ran_with(link, &code, "CUSTOM_API", None, given, Arc::clone(&database) as Arc<dyn Calls>).await;
            assert_eq!(status(&refused), Some(400.0), "{name} : {body} : {:?}", refused.res);
            assert_eq!(
                errors(&refused)[0].get_str("message").ok(),
                Some("Please give the status as a text."),
                "{name}"
            );
            assert!(database.asked.lock().is_empty(), "{name} : nothing is asked");
        }
        eprintln!("{name} : runs");
        reached.leave().await;
    }
}

/// The secrets of an account, and its check of signatures : only `good` is one. Keeps what it was asked to check.
#[derive(Default)]
struct Signatures {
    checked: parking_lot::Mutex<Vec<Document>>,
}

impl Calls for Signatures {
    fn call<'a>(&'a self, api: &'a str, args: Vec<Bson>, there: Arc<dyn There>) -> BoxFuture<'a, Called> {
        Box::pin(async move {
            let answer = match api {
                "system.getSecret" => Bson::from(format!("the {}", args.first().map(to_text_of).unwrap_or_default())),
                "system.verifySignature" => {
                    let asked = args.first().and_then(Bson::as_document).cloned().unwrap_or_default();
                    let is_good = asked.get_str("signature").ok() == Some("good");
                    self.checked.lock().push(asked);
                    Bson::Boolean(is_good)
                }
                _ => return NoCalls.call(api, args, there).await,
            };
            Called { outcome: Ok(answer), logs: Vec::new(), written: None }
        })
    }
}

/// Every language whose runner can be reached : the first lines the report shows for a public custom API let the caller
/// through whose signature (or key) is right, and refuse every other one with 401.
#[tokio::test]
async fn the_check_of_a_public_api_runs_in_every_language() {
    let runtimes = Runtimes::built_in();
    for family in Family::ALL {
        let Some(runtime) = runtimes.of_family(family, None).cloned() else { continue };
        let Some(reached) = reach(&runtime).await else {
            eprintln!("{} : no runner here (AM_TEST_SANDBOX_DOCKER=1 starts a sandbox for it)", family.label());
            continue;
        };
        let (name, link) = (family.label(), reached.link());
        for (is_signature, header, secret, wrong) in [
            (true, "x-signature", "the partner.webhookSecret", "Wrong signature."),
            (false, "x-api-key", "the partner.apiKey", "Wrong key."),
        ] {
            let code = runnable(&caller_check_code(family, is_signature), family).await;
            for (given, is_let_in) in [(Some("good"), true), (Some("bad"), false), (None, false)] {
                let mut headers = Document::new();
                if let Some(given) = given {
                    headers.insert(header, given);
                }
                let asked = Arc::new(Signatures::default());
                let request = doc! { "body": {}, "rawBody": "e30=", "headers": headers };
                let calls = Arc::clone(&asked) as Arc<dyn Calls>;
                let answered = ran_with(link, &code, "CUSTOM_API", None, request, calls).await;
                let told = errors(&answered);
                if is_let_in {
                    assert!(told.is_empty(), "{name} {header} : {told:?}");
                } else {
                    assert_eq!(status(&answered), Some(401.0), "{name} {header} {given:?} : {told:?}");
                    assert_eq!(told[0].get_str("message").ok(), Some(wrong), "{name} {header} {given:?}");
                }
                let checked = asked.checked.lock().clone();
                let [checked] = &checked[..] else { panic!("{name} {header} {given:?} : one check, not {checked:?}") };
                assert_eq!(checked.get_str("secret").ok(), Some(secret), "{name} {header}");
                let body = [checked.get_str("payload").ok(), checked.get_str("payloadEncoding").ok()];
                assert_eq!(
                    body,
                    if is_signature { [Some("e30="), Some("base64")] } else { [None, None] },
                    "{name} {header}"
                );
            }
        }
        eprintln!("{name} : runs");
        reached.leave().await;
    }
}

/// The users of an account, one of whom has the key `good`. Keeps what it was asked for.
#[derive(Default)]
struct Keys {
    asked: parking_lot::Mutex<Vec<Document>>,
}

impl Calls for Keys {
    fn call<'a>(&'a self, api: &'a str, args: Vec<Bson>, there: Arc<dyn There>) -> BoxFuture<'a, Called> {
        Box::pin(async move {
            if api != "db.query" {
                return NoCalls.call(api, args, there).await;
            }
            let asked = args.first().and_then(Bson::as_document).cloned().unwrap_or_default();
            // (A database gives any row for `{ $ne: null }` : the code may send it nothing but a text.)
            let key = asked.get_document("find").ok().and_then(|find| find.get("api_token_hash")).cloned();
            self.asked.lock().push(asked);
            let is_found = !matches!(key, Some(Bson::String(ref key)) if key != "good");
            let rows = if is_found { bson!([{ "id": 7, "email": "diya@example.com" }]) } else { bson!([]) };
            Called { outcome: Ok(rows), logs: Vec::new(), written: None }
        })
    }
}

/// Every language whose runner can be reached : the first lines the report shows for callers with a key of their own let the one
/// through whose key stands in the table, and refuse every other one with 401.
#[tokio::test]
async fn the_code_for_a_key_of_each_caller_runs_in_every_language() {
    let runtimes = Runtimes::built_in();
    for family in Family::ALL {
        let Some(runtime) = runtimes.of_family(family, None).cloned() else { continue };
        let Some(reached) = reach(&runtime).await else {
            eprintln!("{} : no runner here (AM_TEST_SANDBOX_DOCKER=1 starts a sandbox for it)", family.label());
            continue;
        };
        let (name, link) = (family.label(), reached.link());
        let code = runnable(&stored_key_code(family, ["sql", "shop", "users"], "api_token_hash"), family).await;
        for (given, is_let_in) in [(Some("good"), true), (Some("bad"), false), (Some(""), false), (None, false)] {
            let mut headers = Document::new();
            if let Some(given) = given {
                headers.insert("x-api-key", given);
            }
            let asked = Arc::new(Keys::default());
            let calls = Arc::clone(&asked) as Arc<dyn Calls>;
            let answered =
                ran_with(link, &code, "CUSTOM_API", None, doc! { "body": {}, "headers": headers }, calls).await;
            let told = errors(&answered);
            if is_let_in {
                assert!(told.is_empty(), "{name} {given:?} : {told:?}");
            } else {
                assert_eq!(status(&answered), Some(401.0), "{name} {given:?} : {told:?}");
                assert_eq!(told[0].get_str("message").ok(), Some("Wrong key."), "{name} {given:?}");
            }
            let asked = asked.asked.lock().clone();
            // Without a key nothing is asked of the database.
            assert_eq!(
                asked.len(),
                usize::from(given.is_some_and(|given| !given.is_empty())),
                "{name} {given:?} : {asked:?}"
            );
            for asked in asked {
                let place = ["instance", "database", "collection"]
                    .map(|part| asked.get_str(part).unwrap_or_default().to_owned());
                assert_eq!(place, ["sql", "shop", "users"], "{name}");
                assert_eq!(
                    asked.get_document("find").ok(),
                    Some(&doc! { "api_token_hash": given.unwrap_or_default() }),
                    "{name}"
                );
            }
        }
        eprintln!("{name} : runs");
        reached.leave().await;
    }
}

/// What a call of the server asks of the runner of the code : nothing, here.
#[derive(Debug)]
struct NoRunner;

impl There for NoRunner {
    fn runtime(&self) -> &str {
        "node"
    }

    fn ask<'a>(&'a self, what: &'a str, _of: Bson) -> BoxFuture<'a, Result<Bson, am_sandbox::Wrong>> {
        Box::pin(async move { Err(am_sandbox::Wrong::said(&format!("nothing is asked here : {what}"))) })
    }
}

/// An account of a real installation (`AM_TEST_MONGODB`, `AM_TEST_REDIS`) : its secret names the MongoDB of the tests,
/// its instance `db` is that MongoDB, and the schemas of `orders` (persons own them by `customer_id`) and `order_items`
/// (each refers to its order by `order_id`) are in `database`, as the panel keeps them.
struct Shop {
    app: Arc<crate::app::App>,
    _root: tempfile::TempDir,
    account: bson::oid::ObjectId,
    api_path: String,
    mongodb: String,
    database: String,
}

impl Shop {
    async fn of(name: &str) -> Option<Self> {
        use crate::app::collection;
        let mongodb = std::env::var("AM_TEST_MONGODB").ok()?;
        let (host, port) = std::env::var("AM_TEST_REDIS")
            .ok()?
            .split_once(':')
            .map(|(host, port)| (host.to_owned(), port.to_owned()))?;
        let nodes = format!(r#"{{nodes: [{{port: {port}, host: "{host}", pass: ""}}]}}"#);
        let (app, root) = crate::testing::installation_with(name, &[("am__redisExternal", nodes.as_str())]).await?;
        let account = bson::oid::ObjectId::new();
        let kept = app.meta.database();
        let user = doc! {
            "_id": account, "name": name, "apiPath": name, "email": format!("{name}@through.test"), "userType": "ADMIN",
            "active": true,
        };
        kept.collection::<Document>(collection::USERS).insert_one(user).await.expect("the account");
        let keys = doc! {
            "db": { "url": &mongodb },
            "common": {
                "hashingAlgorithm": "SHA256", "nonce": "the-nonce-of-the-test",
                "encryptionAlgorithmFETransfer": "AES", "secretFETransfer": "the-secret-of-the-test",
            },
        };
        let keys =
            am_crypto::fixed_iv::encrypt(&am_value::json::to_string(&Bson::Document(keys)), crate::testing::DB_KEY)
                .expect("a key of the right length");
        let secret = doc! { "user": account, "name": "Default", "isDefault": true, "active": true, "keys": keys };
        kept.collection::<Document>(collection::SECRETS).insert_one(secret).await.expect("the secret");
        let instance =
            doc! { "user": account, "active": true, "name": "db", "type": "MONGO_DB", "connectionString": "db.url" };
        kept.collection::<Document>(collection::INSTANCES).insert_one(instance).await.expect("the instance");
        let database = format!("am_through_{}", std::process::id());
        let id = doc! { "__type": "objectId", "isPrimaryKey": true };
        for (table, properties) in [
            (
                "orders",
                doc! { "_id": id.clone(), "customer_id": { "__type": "objectId" }, "total": { "__type": "number" } },
            ),
            (
                "order_items",
                doc! {
                    "_id": id.clone(),
                    "order_id": { "__type": "objectId", "collection": "orders" },
                    "written_by": { "__type": "objectId" },
                    "qty": { "__type": "number" },
                },
            ),
        ] {
            let schema = doc! {
                "instanceName": "db", "databaseName": &database, "collectionName": table, "user": account,
                "properties": properties, "calculated": { "primaryKey": "_id" },
            };
            kept.collection::<Document>(collection::SCHEMAS).insert_one(schema).await.expect("a schema");
        }
        app.meta.cache().invalidate_all();
        Some(Self { app, _root: root, account, api_path: name.to_owned(), mongodb, database })
    }

    /// The rows of the tables.
    async fn rows(&self) -> mongodb::Database {
        mongodb::Client::with_uri_str(&self.mongodb).await.expect("MongoDB").database(&self.database)
    }

    /// A run of the hook for the person `person` on the API `api`, the server answering its calls.
    async fn ran(&self, link: &Link, code: &str, api: &str, person: &str, mut req: Document) -> Ran {
        req.insert("auth", doc! { "authAMDB": { "_id": person, "email": "p@through.test" } });
        req.insert("reqInfo", doc! { "apiInfo": { "id": api } });
        req.insert("isApiRequestFromUser", true);
        for part in ["query", "params", "headers"] {
            if !req.contains_key(part) {
                req.insert(part, doc! {});
            }
        }
        let job = Job {
            admin: self.account.to_hex(),
            admin_path: self.api_path.clone(),
            codes: vec![Code {
                api_category: "INSTANCES".to_owned(),
                code: code.to_owned(),
                kind: Some("pre_hook".to_owned()),
                name: Some("Row scope - order_items".to_owned()),
                ..Code::default()
            }],
            req,
            res: doc! { "errors": [] },
            plain: false,
            ..Job::default()
        };
        let sys = crate::sys::Sys::new(Arc::clone(&self.app), "INSTANCES", &self.api_path, &job.req);
        link.run(&job, Arc::new(sys), Some(PATIENCE)).await.expect("a run")
    }

    /// The ids of the items a filter gives, as the query API of the items reads them.
    async fn items_of(&self, find: &Document) -> Vec<String> {
        let sys = crate::sys::Sys::new(Arc::clone(&self.app), "CUSTOM_APIS", &self.api_path, &doc! {});
        let asked =
            doc! { "instance": "db", "database": &self.database, "collection": "order_items", "find": find.clone() };
        let called = sys.call("db.query", vec![Bson::Document(asked)], Arc::new(NoRunner)).await;
        // Rows straight from the database come written already, in the form of the runner.
        let rows = match (called.written, called.outcome) {
            (Some(written), _) => {
                let read = am_value::json::parse(&String::from_utf8_lossy(&written.json)).unwrap_or(Bson::Null);
                if written.plain { read } else { am_sandbox::value::read(read) }
            }
            (None, Ok(rows)) => rows,
            (None, Err(errors)) => panic!("the items of {find} : {errors:?}"),
        };
        let mut ids: Vec<String> = rows
            .as_array()
            .map(|rows| {
                rows.iter()
                    .filter_map(|row| row.as_document().and_then(|row| row.get("_id")).and_then(hex_of))
                    .collect()
            })
            .unwrap_or_default();
        ids.sort();
        ids
    }

    async fn end(self) {
        let _ = self.rows().await.drop().await;
        crate::testing::drop_database(&self.app).await;
    }
}

/// An id of MongoDB as a text : an ObjectId, or the text of one (the plain JSON of every runner but the one of
/// JavaScript).
fn hex_of(value: &Bson) -> Option<String> {
    match value {
        Bson::ObjectId(id) => Some(id.to_hex()),
        Bson::String(text) => Some(text.clone()),
        _ => None,
    }
}

/// The ids a filter keeps the rows to by `order_id`, sorted.
fn ids_kept(find: &Document) -> Option<Vec<String>> {
    let mut ids: Vec<String> =
        find.get_document("order_id").ok()?.get_array("$in").ok()?.iter().filter_map(hex_of).collect();
    ids.sort();
    Some(ids)
}

/// On a real installation, in every language whose runner can be reached : the hook through the orders reads the keys
/// of the orders of the person with `g.sys.db.query` answered by the server (MongoDB, ObjectIds), and the filter it
/// writes, run by the query API of the items, gives the items of those orders only. A write which names an order of
/// another person is refused ; one which names an order of the person keeps it, as the orders hold it.
#[tokio::test]
async fn the_hook_through_the_orders_keeps_a_person_to_their_items_on_a_real_installation() {
    let Some(shop) = Shop::of("through_live").await else { return };
    let (diya, kabir) = (bson::oid::ObjectId::new(), bson::oid::ObjectId::new());
    let orders = [bson::oid::ObjectId::new(), bson::oid::ObjectId::new(), bson::oid::ObjectId::new()];
    let items = [bson::oid::ObjectId::new(), bson::oid::ObjectId::new(), bson::oid::ObjectId::new()];
    let rows = shop.rows().await;
    rows.collection::<Document>("orders")
        .insert_many([
            doc! { "_id": orders[0], "customer_id": diya, "total": 5 },
            doc! { "_id": orders[1], "customer_id": diya, "total": 6 },
            doc! { "_id": orders[2], "customer_id": kabir, "total": 7 },
        ])
        .await
        .expect("the orders");
    rows.collection::<Document>("order_items")
        .insert_many([
            // Written by Kabir on an order of Diya : one of her items all the same.
            doc! { "_id": items[0], "order_id": orders[0], "written_by": kabir, "qty": 1 },
            doc! { "_id": items[1], "order_id": orders[2], "written_by": kabir, "qty": 2 },
            doc! { "_id": items[2], "order_id": orders[1], "qty": 3 },
        ])
        .await
        .expect("the items");
    let sorted = |ids: &[bson::oid::ObjectId]| {
        let mut ids: Vec<String> = ids.iter().map(|id| id.to_hex()).collect();
        ids.sort();
        ids
    };
    let runtimes = Runtimes::built_in();
    for family in Family::ALL {
        let Some(runtime) = runtimes.of_family(family, None).cloned() else { continue };
        let Some(reached) = reach(&runtime).await else { continue };
        let name = family.label();
        let code = runnable(
            &row_scope_hook_code(&RowScopeHook {
                level: "COLLECTION".to_owned(),
                owner_column: "order_id".to_owned(),
                identity: "authAMDB".to_owned(),
                identity_field: "_id".to_owned(),
                deny_unscopable_apis: true,
                stamp_owner_on_writes: true,
                guard_internal_calls: true,
                generated_at: Some(0),
                language: Some(family),
                through: vec![ThroughStep {
                    instance: "db".to_owned(),
                    database: shop.database.clone(),
                    collection: "orders".to_owned(),
                    by: "customer_id".to_owned(),
                    key: "_id".to_owned(),
                }],
                author_column: Some("written_by".to_owned()),
                ..RowScopeHook::default()
            }),
            family,
        )
        .await;
        let link = reached.link();
        // Diya's orders, then her items only, ANDed with her own filter.
        let answer = shop.ran(link, &code, "SCHEMA_GET_ALL", &diya.to_hex(), doc! {}).await;
        assert_eq!(errors(&answer), [], "{name}");
        let find = find_of(&answer, "query", name);
        assert_eq!(ids_kept(&find), Some(sorted(&orders[..2])), "{name} : {find}");
        assert_eq!(shop.items_of(&find).await, sorted(&[items[0], items[2]]), "{name}");
        let answer = shop
            .ran(
                link,
                &code,
                "SCHEMA_POST_QUERY",
                &kabir.to_hex(),
                doc! { "body": { "find": { "qty": { "$gte": 1 } } } },
            )
            .await;
        assert_eq!(errors(&answer), [], "{name}");
        let find = find_of(&answer, "body", name);
        assert_eq!(shop.items_of(&find).await, sorted(&[items[1]]), "{name} : {find}");
        // A write which names Kabir's order is refused for Diya ; her own order is kept as the orders hold it.
        let theirs = doc! { "body": [{ "order_id": orders[2].to_hex(), "qty": 9 }] };
        let answer = shop.ran(link, &code, "SCHEMA_POST_BULK_INSERT", &diya.to_hex(), theirs).await;
        assert_eq!(status(&answer), Some(403.0), "{name} : {:?}", answer.res);
        let hers = doc! { "body": { "order_id": orders[1].to_hex(), "qty": 9 } };
        let answer = shop.ran(link, &code, "SCHEMA_PUT_UPDATE_BY_ID", &diya.to_hex(), hers).await;
        assert_eq!(errors(&answer), [], "{name}");
        let kept = answer.req.get_document("body").ok().and_then(|body| body.get("order_id")).and_then(hex_of);
        assert!(kept.is_none_or(|kept| kept == orders[1].to_hex()), "{name} : {:?}", answer.req);
        eprintln!("{name} : the items of the person only, on a real installation");
        reached.leave().await;
    }
    shop.end().await;
}
