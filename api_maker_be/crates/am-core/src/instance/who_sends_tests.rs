//! Whose the statements of code are, by whichever way the code runs ([`crate::request::Sender`]) : all the code which runs for
//! one request finds its connection where an earlier piece of it went (`USE two`), and reads and writes by what it set there
//! (`SET app.tenant`). The code of no other request does, and nobody is given what was kept of the answers of another one.
//!
//! The tests need what the ones of [`super::kept_follow_tests`] need, and Node.js when they run code.

use std::sync::Arc;

use am_sandbox::{Calls as _, There, Wrong};
use bson::oid::ObjectId;
use bson::{Bson, Document, bson, doc};
use futures_util::future::BoxFuture;

use super::Handled;
use super::kept_deep_tests::plain;
use super::kept_follow_tests::{on_a_server_of, on_every_server, with_code_on_a_server_of};
use super::where_statements_run_tests::{By, EACH, Servers, WHERE};
use crate::agent::{Asked, FOR_REQUEST, RUN_ELSEWHERE, SYS_ELSEWHERE};
use crate::app::collection;
use crate::consts::{InstanceApiKind as K, path};
use crate::request::ApiRequest;
use crate::ssr::kept_tests::website;
use crate::ssr::tests::{Browser, text};
use crate::supabase::Context;
use crate::sys::Sys;
use crate::system::SystemApi;

/// A runner which keeps the rows it is handed as they arrive.
#[derive(Debug, Default)]
struct Runner(parking_lot::Mutex<Vec<Bson>>);

impl There for Runner {
    fn runtime(&self) -> &str {
        "node"
    }

    fn ask<'a>(&'a self, what: &'a str, of: Bson) -> BoxFuture<'a, Result<Bson, Wrong>> {
        Box::pin(async move {
            match of {
                Bson::Document(mut of) if what == "rows" => {
                    self.0.lock().extend(of.get_array_mut("rows").map(std::mem::take).unwrap_or_default());
                    Ok(Bson::Null)
                }
                _ => Err(Wrong::said(&format!("the runner of the test does not do '{what}'"))),
            }
        })
    }
}

/// What code is answered by a call of `g.sys`, as a value.
pub(super) async fn call(sys: &Sys, name: &str, args: &[Bson]) -> Bson {
    let runner = Arc::new(Runner::default());
    let called = sys.call(name, args.to_vec(), Arc::clone(&runner) as Arc<dyn There>).await;
    let answer = match called.written {
        Some(written) => am_value::json::parse(std::str::from_utf8(&written.json).expect("text")).expect("JSON"),
        None => called.outcome.unwrap_or_else(|errors| panic!("{name} : {errors:?}")),
    };
    let rows = std::mem::take(&mut *runner.0.lock());
    if rows.is_empty() { answer } else { Bson::Array(rows) }
}

/// Code of an account as the panel stores it. It looks at its process, so it runs in a sandbox. `run` runs a statement on the
/// instance `three`, `where` says which database it is in.
fn code(statements: &str) -> String {
    let helpers = format!(
        "const run = async (query) => await g.sys.system.executeQuery({{ instance: 'three', database: '', query }}); const where = async () => (await run('{WHERE}'))[0].name;"
    );
    format!(
        "\"use strict\";\nasync function main(g) {{ void process.pid; {helpers} {statements} }}\nmodule.exports = main;\n"
    )
}

/// The code which goes to a database.
fn goes_to(servers: &Servers, database: &str) -> String {
    code(&format!("await run({});", am_value::json::to_string(&Bson::from(servers.goes_to(database)))))
}

pub(super) fn hook(code: String) -> Document {
    doc! { "name": "of the test", "isActive": true, "hookCodeJS": code }
}

/// Which of the two databases an answer names.
fn named_in(answer: &Bson) -> Vec<&'static str> {
    let text = am_value::json::to_string(answer);
    ["home", "two"].into_iter().filter(|name| text.contains(&format!("\"{name}\""))).collect()
}

impl Servers {
    pub(super) async fn event(&self, name: &str, listeners: &[String]) {
        let listeners: Vec<Document> =
            listeners.iter().map(|code| doc! { "name": "of the test", "apiCodeStrJS": code }).collect();
        let event = doc! { "user": self.place.shop.account, "active": true, "name": name, "eventListeners": listeners };
        self.place.shop.store(collection::EVENTS, vec![event]).await;
    }

    /// A custom API everybody may call, with the hooks of its version.
    pub(super) async fn custom_api(&self, name: &str, code: String, before: Vec<Document>, after: Vec<Document>) {
        let version =
            doc! { "name": "Original", "version": "-1", "isActive": true, "preHooks": before, "postHooks": after };
        let custom_api = doc! {
            "user": self.place.shop.account, "active": true, "name": name, "path": format!("/{name}"),
            "requestMethod": "GET", "apiAccessType": "IS_PUBLIC", "functionCode": &code, "functionCodeJS": code,
            "versions": [version],
        };
        self.place.shop.store(collection::CUSTOM_APIS, vec![custom_api]).await;
    }

    /// The hooks of the API which runs statements.
    pub(super) async fn hooks_of_statements(&self, before: Vec<Document>, after: Vec<Document>) {
        let shop = &self.place.shop;
        let stored = shop.app.meta.database().collection::<Document>(collection::SYSTEM_API_HOOKS);
        stored.delete_many(doc! { "user": shop.account }).await.expect("removed");
        let api = SystemApi::ExecutePlainQuery.id();
        let hooks = doc! { "user": shop.account, "active": true, "apiId": api, "preHooks": before, "postHooks": after };
        shop.store(collection::SYSTEM_API_HOOKS, vec![hooks]).await;
    }

    /// What a custom API answers somebody from outside.
    pub(super) async fn asks(&self, name: &str) -> Bson {
        let request = ApiRequest {
            method: "GET".to_owned(),
            url: format!("{}/shop/{name}", path::CUSTOM_API),
            params: doc! { "apiPath": "shop", "tail": format!("/{name}") },
            request_id: uuid::Uuid::new_v4().to_string(),
            ..ApiRequest::default()
        };
        match Box::pin(crate::custom::handle(&self.place.shop.app, request)).await {
            Handled::Answer(answer) => {
                let text = std::str::from_utf8(&answer.body).expect("text");
                let Ok(Bson::Document(mut envelope)) = am_value::json::parse(text) else { panic!("{name} : {text}") };
                assert_eq!(envelope.get("success"), Some(&Bson::Boolean(true)), "{name} : {text}");
                envelope.remove("data").unwrap_or(Bson::Null)
            }
            other => panic!("{name} : {other:?}"),
        }
    }

    /// What a system API answers somebody from outside.
    pub(super) async fn system(&self, api: SystemApi, body: Bson) -> Bson {
        let text = self.place.shop.system(api, body).await;
        am_value::json::parse(&text).expect("JSON")
    }
}

/// What code calls belongs to the request the code runs for : the listeners of an event, the hooks of the API of a table. (The
/// answers of the table are kept : nobody is given the one of somebody who is elsewhere.)
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_what_code_calls_runs_where_the_code_went() {
    with_code_on_a_server_of("MYSQL_DB", "calls", "47974", async |place| {
        let mut wrong = Vec::new();
        let Some(servers) = Servers::of(place, &["MYSQL_DB"]).await else { return wrong };
        servers.instance("three", 3, true).await;
        let database = servers.place.server.database.clone();
        servers.event("asks", &[code("return await where();")]).await;
        let marks = code("const name = await where(); for (const row of g.res.output) row.name = name;");
        let hooks = doc! {
            "user": servers.place.shop.account, "active": true, "instanceName": "sql", "databaseName": &database,
            "collectionName": "notes", "preHooks": [], "postHooks": [hook(marks)],
        };
        servers.place.shop.store(collection::COLLECTION_HOOKS, vec![hooks]).await;
        let of_the_notes =
            bson!({ "instance": "sql", "database": &database, "collection": "notes", "skipHookRunning": false });
        let calls: [(&str, Vec<Bson>); 2] =
            [("system.emitEvent", vec![Bson::from("asks"), bson!({})]), ("db.gen.getAllGen", vec![of_the_notes])];
        let other = servers.code(Some("other"));
        for (who, sys) in [("a request", servers.code(Some("first"))), ("code without one", servers.code(None))] {
            for (database, is) in [(None, "home"), (Some(&servers.two), "two"), (Some(&servers.home), "home")] {
                if let Some(database) = database {
                    let goes = doc! { "instance": "three", "database": "", "query": servers.goes_to(database) };
                    call(&sys, "system.executeQuery", &[Bson::Document(goes)]).await;
                }
                for (name, args) in &calls {
                    let (mine, others) = tokio::join!(call(&sys, name, args), call(&other, name, args));
                    if named_in(&mine) != [is] || named_in(&others) != ["home"] {
                        wrong.push(format!("{who}, in {is}, {name} : {mine} ; another one : {others}"));
                    }
                }
            }
        }
        servers.place.close().await;
        wrong
    })
    .await;
}

/// The code of an API is one with the hooks which run before and after it, and the listeners of an event are one with each
/// other, for whoever calls from outside. The next request begins at home.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_what_runs_around_an_api_runs_where_its_hook_went() {
    with_code_on_a_server_of("MYSQL_DB", "around", "47975", async |place| {
        let mut wrong = Vec::new();
        let Some(servers) = Servers::of(place, &["MYSQL_DB"]).await else { return wrong };
        servers.instance("three", 3, true).await;
        let (goes, asks) = (goes_to(&servers, &servers.two), code("return await where();"));
        let after = || vec![hook(code("g.res.output = { of: g.res.output, after: await where() };"))];
        servers.custom_api("asks", asks.clone(), Vec::new(), Vec::new()).await;
        servers.custom_api("goes", asks.clone(), vec![hook(goes.clone())], after()).await;
        servers.event("asks", std::slice::from_ref(&asks)).await;
        servers.event("goes", &[goes.clone(), asks]).await;
        let open = doc! {
            "user": servers.place.shop.account, "apiId": SystemApi::EmitEvent.id(), "active": true,
            "apiAccessType": "IS_PUBLIC",
        };
        servers.place.shop.store(collection::SYSTEM_API_SETTINGS, vec![open]).await;
        servers.hooks_of_statements(vec![hook(goes)], after()).await;
        let statement = || bson!({ "instance": "three", "database": "", "query": WHERE });
        for round in 0..3 {
            let around = [
                ("a custom API", servers.asks("goes").await),
                ("a statement", servers.system(SystemApi::ExecutePlainQuery, statement()).await),
                ("an event", servers.system(SystemApi::EmitEvent, bson!({ "name": "goes", "eventData": {} })).await),
            ];
            for (what, answer) in around {
                if named_in(&answer) != ["two"] {
                    wrong.push(format!("round {round}, {what} : {answer}"));
                }
            }
            let next = [
                ("a custom API", servers.asks("asks").await),
                ("an event", servers.system(SystemApi::EmitEvent, bson!({ "name": "asks", "eventData": {} })).await),
            ];
            for (what, answer) in next {
                if named_in(&answer) != ["home"] {
                    wrong.push(format!("round {round}, the next request, {what} : {answer}"));
                }
            }
        }
        servers.place.close().await;
        wrong
    })
    .await;
}

/// What code set on PostgreSQL holds for all it reads and writes with the APIs of the tables, on whichever connection they run.
/// Whoever else asks the same at the same time reads without it, also when the answers of the table are kept.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_what_code_set_holds_for_all_its_calls() {
    on_a_server_of("POSTGRE_SQL_DB", "sets", async |place| {
        let mut wrong = Vec::new();
        let Some(servers) = Servers::of(place, &["POSTGRE_SQL_DB"]).await else { return wrong };
        let (place, database) = (&servers.place, servers.place.server.database.as_str());
        tenants(&servers).await;
        let of = |table: &str, more: Document| {
            let mut asked = doc! { "instance": "sql", "database": database, "collection": format!("public.{table}") };
            asked.extend(more);
            [Bson::Document(asked)]
        };
        let sorted = || doc! { "sort": { "name": 1 } };
        let ways = [
            ("db.gen.getAllGen", of("mine", Document::new())),
            ("db.gen.queryGen", of("mine", sorted())),
            ("db.gen.distinctGen", of("mine", doc! { "distinctField": "name" })),
            ("db.gen.getAllByStreamGen", of("mine", Document::new())),
            ("db.gen.queryByStreamGen", of("mine", sorted())),
            ("db.gen.countGen", of("mine", Document::new())),
        ];
        let names = |answer: &Bson| {
            let text = am_value::json::to_string(answer);
            ["of 1", "of 2", "of 2 too"].into_iter().filter(|name| text.contains(&format!("\"{name}\""))).count()
        };
        let set = |tenant: &str| {
            let sets = format!("SET app.tenant = '{tenant}'");
            [Bson::Document(doc! { "instance": "sql", "database": database, "query": sets })]
        };
        let nobody = servers.code(Some("nobody"));
        for round in 0..2 {
            let (first, second, without_id) =
                (servers.code(Some("first")), servers.code(Some("second")), servers.code(None));
            for (sys, tenant, count) in [(&first, "1", 1), (&second, "2", 2), (&without_id, "2", 2), (&first, "3", 0)] {
                call(sys, "system.executeQuery", &set(tenant)).await;
                for (name, args) in &ways {
                    let from_outside = place.call("public.mine", plain(K::Query), bson!({}));
                    let (mine, others, outside) =
                        tokio::join!(call(sys, name, args), call(&nobody, name, args), from_outside);
                    let (is, there_are) = match name.contains("count") {
                        true => (am_value::js::value::to_text(&mine), count.to_string()),
                        false => (names(&mine).to_string(), count.to_string()),
                    };
                    if is != there_are || names(&others) != 0 || outside != "[]" {
                        wrong.push(format!(
                            "round {round}, tenant {tenant}, {name} : {mine} ; another one : {others}, from outside : {outside}"
                        ));
                    }
                }
                // A row it writes is of its tenant, as the database makes it.
                let id = format!("{round}{tenant}{}", if std::ptr::eq(sys, &raw const without_id) { 9 } else { 0 });
                let row = doc! { "saveData": { "id": id.parse::<i32>().expect("a number"), "name": "new" } };
                call(sys, "db.gen.saveSingleOrMultipleGen", &of("rows_of", row)).await;
                let is = place.says(&format!("SELECT tenant FROM rows_of WHERE id = {id}")).await;
                if is != format!(r#"[{{"tenant":"{tenant}"}}]"#) {
                    wrong.push(format!("round {round}, tenant {tenant}, a row it wrote : {is}"));
                }
                place.run(&format!("DELETE FROM rows_of WHERE id = {id}")).await;
            }
        }
        // What is kept for the others is still kept for them : a change nobody told is not seen. Who set something is given
        // nothing of it.
        let all = of("rows_of", Document::new());
        let first = servers.code(Some("the first one"));
        call(&first, "system.executeQuery", &set("1")).await;
        let before = call(&nobody, "db.gen.getAllGen", &all).await;
        place.run("UPDATE rows_of SET name = 'unseen'").await;
        for _ in 0..2 {
            let (mine, others) =
                tokio::join!(call(&first, "db.gen.getAllGen", &all), call(&nobody, "db.gen.getAllGen", &all));
            if names(&mine) != 0 || others != before {
                wrong.push(format!("what was kept : {mine} ; another one : {others}, not {before}"));
            }
        }
        servers.place.close().await;
        wrong
    })
    .await;
}

/// Rows of two tenants, and a view which shows the ones of the tenant its reader set.
pub(super) async fn tenants(servers: &Servers) {
    for statement in [
        "CREATE TABLE rows_of (id INT PRIMARY KEY, name TEXT, tenant TEXT DEFAULT current_setting('app.tenant', true))",
        "INSERT INTO rows_of (id, name, tenant) VALUES (1, 'of 1', '1'), (2, 'of 2', '2'), (3, 'of 2 too', '2')",
        "CREATE VIEW mine AS SELECT id, name, tenant FROM rows_of WHERE tenant = current_setting('app.tenant', true)",
        "CREATE VIEW many AS SELECT n AS id, current_setting('app.tenant', true) AS name FROM generate_series(1, 5000) n",
    ] {
        servers.place.run(statement).await;
    }
}

/// Code which runs in the server itself reads by what a hook in a sandbox set before it, also when its rows are too many for it
/// and it goes on in a sandbox.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_code_in_the_server_reads_by_what_a_sandbox_set() {
    with_code_on_a_server_of("POSTGRE_SQL_DB", "lean", "47976", async |place| {
        let mut wrong = Vec::new();
        let Some(servers) = Servers::of(place, &["POSTGRE_SQL_DB"]).await else { return wrong };
        tenants(&servers).await;
        let database = servers.place.server.database.clone();
        let sets = || {
            let query = "SET app.tenant = '2'";
            vec![hook(format!(
                "\"use strict\";\nasync function main(g) {{ void process.pid; await g.sys.system.executeQuery({{ instance: 'sql', database: '{database}', query: \"{query}\" }}); }}\nmodule.exports = main;\n"
            ))]
        };
        let reads = |view: &str, then: &str| {
            let code = format!(
                "\"use strict\";\nasync function main(g) {{ const rows = await g.sys.db.gen.getAllGen({{ instance: 'sql', database: '{database}', collection: 'public.{view}' }}); {then} }}\nmodule.exports = main;\n"
            );
            assert!(crate::lean::known(&code.as_str().into()).is_lean(), "{code}");
            code
        };
        let statement = || bson!({ "instance": "sql", "database": &database, "query": "SELECT 1 AS one" });
        for (view, is) in [("mine", "2 of 2"), ("many", "5000 2")] {
            // (The hooks of a system API are not told the id of their request.)
            let says = "rows.length + ' ' + rows[0].name";
            servers.custom_api(view, reads(view, &format!("return {says};")), sets(), Vec::new()).await;
            let after = reads(view, &format!("g.res.output = {says};"));
            servers.hooks_of_statements(sets(), vec![hook(after)]).await;
            for (what, answer) in [
                ("a custom API", servers.asks(view).await),
                ("a statement", servers.system(SystemApi::ExecutePlainQuery, statement()).await),
            ] {
                if answer != Bson::from(is) {
                    wrong.push(format!("{view}, {what} : {answer}, not {is}"));
                }
            }
        }
        servers.place.close().await;
        wrong
    })
    .await;
}

/// What an agent hands its server is done for the request the agent names, a call and a piece of code.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_an_agent_says_whose_a_statement_is() {
    with_code_on_a_server_of("MYSQL_DB", "agent", "47977", async |place| {
        let mut wrong = Vec::new();
        let Some(servers) = Servers::of(place, &["MYSQL_DB"]).await else { return wrong };
        servers.instance("three", 3, true).await;
        let asked = Asked::of(&servers.place.shop.app);
        let account = servers.place.shop.account.to_hex();
        let number = |told: Option<&str>| told.map_or_else(Document::new, |told| doc! { FOR_REQUEST: told });
        let a_call = async |told: Option<&str>, statement: &str| {
            let mut head = doc! { "category": "CUSTOM_APIS", "adminPath": "shop", "req": {} };
            head.extend(number(told));
            let query = bson!([{ "instance": "three", "database": "", "query": statement }]);
            let args = vec![Bson::Document(head), Bson::from("system.executeQuery"), query];
            asked.call(SYS_ELSEWHERE, args, Arc::new(Runner::default())).await.outcome.expect("done")
        };
        let code_of = async |told: Option<&str>, code: String| {
            let mut head = doc! {
                "category": "SYSTEM_APIS", "user": &account, "req": {}, "res": { "errors": [] }, "timeoutMs": 60_000,
                "codes": [{ "apiCategory": "SYSTEM_APIS", "code": code, "runtime": "node", "native": false }],
            };
            head.extend(number(told));
            let args = vec![Bson::Document(head)];
            let left = asked.call(RUN_ELSEWHERE, args, Arc::new(Runner::default())).await.outcome.expect("done");
            left.as_document().and_then(|left| left.get("res")).cloned().expect("what it left")
        };
        let asks = || code("return await where();");
        let goes = servers.goes_to(&servers.two);
        a_call(Some("ffffffffffffffff"), &goes).await;
        code_of(Some("2"), goes_to(&servers, &servers.two)).await;
        for (told, is) in [
            (Some("ffffffffffffffff"), "two"),
            (Some("1"), "home"),
            (Some("2"), "two"),
            (None, "home"),
            (Some("no number"), "home"),
        ] {
            let (call, code) = tokio::join!(a_call(told, WHERE), code_of(told, asks()));
            if named_in(&call) != [is] || named_in(&code) != [is] {
                wrong.push(format!("{told:?} : a call {call}, code {code}, not {is}"));
            }
        }
        servers.place.close().await;
        wrong
    })
    .await;
}

/// A program which calls `g.sys` from outside (`/am/v1/sys`) finds a connection where it left it, as a caller of the API which
/// runs statements does. A program at another address is at home, and so is the first one on another connection.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_a_program_finds_a_connection_where_it_left_it() {
    on_a_server_of("MYSQL_DB", "programs", async |place| {
        let mut wrong = Vec::new();
        let Some(servers) = Servers::of(place, &["MYSQL_DB"]).await else { return wrong };
        servers.instance("one", 1, true).await;
        let folder = tempfile::tempdir().expect("a folder");
        let config = "[project]\nname = \"p\"\nadmin_path = \"shop\"\n\n[api]\nport = 1\n\n[db]\nurl = \"postgresql://nobody@127.0.0.1:1/none\"\n";
        std::fs::write(folder.path().join("config.toml"), config).expect("written");
        let context = Arc::new(Context::of_folder(folder.path(), &|_| None).expect("a project"));
        context.set_account(servers.place.shop.account);
        context.read_its_items();
        let app = &servers.place.shop.app;
        let calls = async |address: &str, statement: &str| {
            let asked = crate::supabase::Asked {
                method: "POST".to_owned(),
                path: "/am/v1/sys/system.executeQuery".to_owned(),
                query: String::new(),
                headers: vec![("apikey".to_owned(), context.keys.service_role_key.clone())],
                body: serde_json::json!([{ "instance": "one", "database": "", "query": statement }]).to_string().into(),
                remote: address.parse().expect("an address"),
            };
            let now = chrono::Utc::now().timestamp();
            let reply = crate::supabase::g_sys::handle(app, &context, &asked, now).await.whole().await;
            am_value::json::parse(std::str::from_utf8(&reply.body).expect("text")).expect("JSON")
        };
        let (first, second) = ("203.0.113.1", "203.0.113.2");
        for (statement, is) in [
            (servers.goes_to(&servers.two), "two"),
            (servers.goes_to(&servers.home), "home"),
        ] {
            let went = calls(first, &statement).await;
            assert!(went.to_string().contains("true"), "{went}");
            for round in 0..3 {
                let (mine, other) = (calls(first, WHERE).await, calls(second, WHERE).await);
                if named_in(&mine) != [is] || named_in(&other) != ["home"] {
                    wrong.push(format!("round {round}, in {is} : {mine} ; another one : {other}"));
                }
            }
        }
        servers.place.close().await;
        wrong
    })
    .await;
}

/// All the calls a page of a website makes are the ones of one request, whichever connection they run on. Another page, and the
/// same one the next time, begins at home.
#[test]
fn on_a_server_a_page_reads_where_it_went() {
    crate::testing::on_a_worker_stack(async || {
        on_a_server_of("MYSQL_DB", "pages", async |place| {
            let mut wrong = Vec::new();
            let Some(servers) = Servers::of(place, &["MYSQL_DB"]).await else { return wrong };
            servers.instance("three", 3, true).await;
            let app = &servers.place.shop.app;
            let goes = am_value::json::to_string(&Bson::from(servers.goes_to(&servers.two)));
            let page = format!(
                "import type {{ PageContext }} from 'am-ssr';\nexport async function loader(ctx: PageContext) {{\n    const run = async (query: string) => await ctx.sys.system.executeQuery({{ instance: 'three', database: '', query }}) as {{ name: string }}[];\n    if (ctx.query.goes) await run({goes});\n    const said = await Promise.all([1, 2, 3, 4].map(() => run('{WHERE}')));\n    return {{ names: said.map((rows) => rows[0].name) }};\n}}\nexport default function Where({{ data }}: {{ data: {{ names: string[] }} }}) {{\n    return <p>in [{{data.names.join('+')}}]</p>;\n}}\n"
            );
            website(app, "data: { allowSys: true }", &[("pages/where.tsx", &page)]).await;
            // The account of the website reaches the same database.
            let stored = app.meta.database().collection::<Document>(collection::INSTANCES);
            let mut instance = stored.find_one(doc! { "name": "three" }).await.expect("read").expect("the instance");
            let owner = app.find_one(collection::USERS, doc! { "apiPath": "owner" }).await.expect("read").expect("a person");
            instance.extend(doc! { "_id": ObjectId::new(), "user": owner.get_object_id("_id").expect("an id") });
            servers.place.shop.store(collection::INSTANCES, vec![instance]).await;
            for round in 0..3 {
                let (mut first, mut second) = (Browser::new(app), Browser::new(app));
                let (goes, stays) =
                    tokio::join!(first.get("/ssr/owner/demo/where?goes=1"), second.get("/ssr/owner/demo/where"));
                let next = first.get("/ssr/owner/demo/where").await;
                for (what, response, is) in [("goes", goes, "two"), ("stays", stays, "home"), ("the next", next, "home")] {
                    let page = text(&response);
                    let said = page.split("in [").nth(1).and_then(|rest| rest.split(']').next()).unwrap_or(&page);
                    if said != [is; 4].join("+") {
                        wrong.push(format!("round {round}, {what} : {said}, not {is}"));
                    }
                }
            }
            servers.place.close().await;
            wrong
        })
        .await;
    });
}

/// A statement whose answer is kept is one of the database it ran in : whoever is in another one is not given it, and gives
/// theirs to nobody.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_an_answer_of_somebody_who_is_elsewhere_is_kept_for_nobody() {
    on_every_server("kept_there", async |place| {
        let mut wrong = Vec::new();
        let Some(servers) = Servers::of(place, &EACH).await else { return wrong };
        servers.instance("one", 1, true).await;
        servers.place.shop.keep_system(&[SystemApi::ExecutePlainQuery]).await;
        let (goes, back) = (servers.goes_to(&servers.two), servers.goes_to(&servers.home));
        // (Who is elsewhere on one server is so for all of them, and this runs on all at the same time : each has its own.)
        let of_its_own = servers.place.server.kind;
        for (who, by) in [
            ("a request", By::Request(of_its_own)),
            ("code without one", By::Run(Box::new(servers.code(None)))),
            ("a caller", By::Caller(of_its_own)),
        ] {
            // (Another text of the same question for each : nothing was kept of it.)
            let asked = [format!("{WHERE} /* {who}, 1 */"), format!("{WHERE} /* {who}, 2 */")];
            let others = [By::Request("second"), By::Run(Box::new(servers.code(None))), By::Caller("second")];
            servers.expect(&mut wrong, &format!("{who}, at first"), &by, ("one", &asked[0]), "home").await;
            servers.expect(&mut wrong, who, &by, ("one", &goes), "done").await;
            for round in 0..2 {
                for text in &asked {
                    servers.expect(&mut wrong, &format!("{who}, round {round}"), &by, ("one", text), "two").await;
                    for other in &others {
                        let what = format!("another one after {who}, round {round}");
                        servers.expect(&mut wrong, &what, other, ("one", text), "home").await;
                    }
                }
            }
            servers.expect(&mut wrong, who, &by, ("one", &back), "done").await;
            // Back at home it is one of them, and is given what was kept : a change nobody told is not seen. (On PostgreSQL it
            // has settings of its own from then on, whatever they are.)
            if servers.place.server.kind == "POSTGRE_SQL_DB" {
                continue;
            }
            let here = servers.table_in(&servers.home);
            for name in ["unseen", "home"] {
                servers.expect(&mut wrong, &format!("{who}, back at home"), &by, ("one", &asked[0]), "home").await;
                servers.place.run(&format!("UPDATE {here} SET name = '{name}'")).await;
            }
        }
        servers.place.close().await;
        wrong
    })
    .await;
}

/// What somebody writes where they went is written there : what is kept of that table goes, whoever asked for it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_a_write_of_somebody_who_is_elsewhere_reaches_what_is_kept() {
    on_every_server("writes_there", async |place| {
        let mut wrong = Vec::new();
        let Some(servers) = Servers::of(place, &EACH).await else { return wrong };
        servers.instance("three", 3, true).await;
        servers.place.shop.keep_system(&[SystemApi::ExecutePlainQuery]).await;
        let there = servers.table_in(&servers.two);
        let (goes, asks) = (servers.goes_to(&servers.two), format!("SELECT name FROM {there}"));
        let other = By::Request("second");
        for (who, by) in
            [("a request", By::Request("first")), ("code without one", By::Run(Box::new(servers.code(None))))]
        {
            servers.expect(&mut wrong, who, &by, ("three", &goes), "done").await;
            for (is, becomes) in [("two", "new"), ("new", "two")] {
                servers.expect(&mut wrong, "at first", &other, ("three", &asks), is).await;
                // (What is kept is what is answered : a change nobody told is not seen.)
                servers.place.run(&format!("UPDATE {there} SET name = 'unseen'")).await;
                servers.expect(&mut wrong, "kept", &other, ("three", &asks), is).await;
                let write = format!("UPDATE here SET name = '{becomes}'");
                servers.expect(&mut wrong, who, &by, ("three", &write), "done").await;
                servers.expect(&mut wrong, &format!("after {who}"), &other, ("three", &asks), becomes).await;
            }
        }
        servers.place.close().await;
        wrong
    })
    .await;
}
