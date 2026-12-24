//! Whose a transaction is, by whichever way the code runs which opened it (`BEGIN` of `executeQuery`), and whose what a hook set
//! before an API is : the API writes in the transaction of its hook, and reads by what the hook set. What nobody ended is gone
//! once the request is over, the run of a scheduler, the page, whether its code ran in a sandbox or beside the agent of a runner.
//!
//! The tests need what the ones of [`super::open_transactions_tests`] need, and Node.js. The one of the agents needs the
//! libraries built for this machine as well (`crate::native_agent_tests`).

use std::sync::Arc;
use std::time::Duration;

use bson::oid::ObjectId;
use bson::{Bson, Document, bson, doc};
use futures_util::future::join_all;

use super::kept_deep_tests::{plain, schema};
use super::kept_follow_tests::{Place, with_agents_on_a_server_of, with_code_on_a_server_of};
use super::open_transactions_tests::{POSTGRESQL, said_by, writes};
use super::where_statements_run_tests::{By, Runner, Servers};
use super::who_sends_tests::{hook, tenants};
use crate::app::collection;
use crate::consts::InstanceApiKind as K;
use crate::ssr::kept_tests::website;
use crate::ssr::tests::{Browser, text};
use crate::system::SystemApi;

/// How long what somebody left open can take after its request is over. (One whose end nobody hears gives way after 5 seconds.)
const ENDS: Duration = Duration::from_secs(4);

/// The number of a lock of PostgreSQL, for each row another one.
fn lock_of(row: &str) -> u32 {
    row.bytes().fold(7, |number, letter| (number * 31 + u32::from(letter)) % 1_000_003)
}

impl Servers {
    /// Code which looks at its process, so it runs in a sandbox. `run` runs a statement on an instance, `number` gives the `n` of its
    /// first row.
    pub(super) fn text(&self, instance: &str, statements: &str) -> String {
        let database = &self.place.server.database;
        format!(
            "\"use strict\";\nasync function main(g) {{ void process.pid; const run = (query) => g.sys.system.executeQuery({{ instance: '{instance}', database: '{database}', query }}); const number = async (query) => (await run(query))[0].n; {statements} }}\nmodule.exports = main;\n"
        )
    }

    /// What code does which takes a lock for its session and does not give it back ; and, but for two of them, opens a transaction,
    /// writes a row in it, and does not end it.
    fn leaving(&self, row: &str) -> String {
        let locks = format!("SELECT pg_advisory_lock({})", lock_of(row));
        let opens = format!("await run(\"{}\"); await run(\"{}\");", self.opens(), writes(row));
        format!("await run(\"{locks}\"); {}", if ["after", "listener"].contains(&row) { "" } else { &opens })
    }

    fn leaves_open(&self, instance: &str, row: &str) -> String {
        self.text(instance, &self.leaving(row))
    }

    /// The hooks of a table of an instance.
    pub(super) async fn hooks_of(&self, instance: &str, table: &str, before: Vec<Document>, after: Vec<Document>) {
        let hooks = doc! {
            "user": self.place.shop.account, "active": true, "instanceName": instance,
            "databaseName": &self.place.server.database, "collectionName": table, "preHooks": before, "postHooks": after,
        };
        self.place.shop.store(collection::COLLECTION_HOOKS, vec![hooks]).await;
    }

    /// The table by its whole name.
    fn whole(&self, table: &str) -> String {
        format!("public.{table}")
    }

    /// Nothing is left of what code left open : somebody else takes the whole table for a row of theirs, on the only connection of
    /// the instance `one`, and does not wait. That row is there for everybody, and the one of the code for nobody. The lock it took
    /// is free.
    async fn has_ended(&self, wrong: &mut Vec<String>, what: &str, row: &str) {
        let mine = uuid::Uuid::new_v4().simple().to_string()[..12].to_owned();
        let takes_all = { format!("DO $$ BEGIN LOCK TABLE here; {}; END $$", writes(&mine)) };
        let asks = self.ask(&By::Nobody, "one", &takes_all);
        let said = tokio::time::timeout(ENDS, asks).await.unwrap_or_else(|_| "it waits".to_owned());
        let seen = [self.seen(row).await, self.seen(&mine).await];
        let is_free = {
            let lock = lock_of(row);
            format!("SELECT CASE WHEN pg_try_advisory_lock({lock}) AND pg_advisory_unlock({lock}) THEN 1 ELSE 0 END")
        };
        let is_free = self.ask(&By::Nobody, "sql", &is_free).await;
        if said != "done" || seen != ["0", "1"] || is_free != "1" {
            wrong.push(format!(
                "{} : {what} : {said}, and of the rows of both {seen:?} are there ; the lock is free : {is_free}",
                self.place.server.kind
            ));
        }
    }
}

/// What a hook set before an API of a table holds for what the API reads and writes for a caller outside, on whichever connection
/// it runs : the rows of the tenant the hook named, as the role it named. Whoever calls at the same time reads their own, or none.
/// The same when the hook calls a function of the database which sets it, and the text does not say that anything is set.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_an_api_goes_by_what_its_hook_set() {
    with_code_on_a_server_of(POSTGRESQL, "hook_sets", "47979", async |place| {
        let mut wrong = Vec::new();
        let Some(servers) = Servers::of(place, &[POSTGRESQL]).await.map(Servers::naming_it) else { return wrong };
        tenants(&servers).await;
        for makes in [
            "CREATE TABLE by_role (id INT PRIMARY KEY, who TEXT DEFAULT current_user)",
            "GRANT ALL ON by_role TO pg_monitor",
            "CREATE FUNCTION set_one(name TEXT, value TEXT) RETURNS VOID LANGUAGE plpgsql AS $$ BEGIN PERFORM set_config(name, value, false); END $$",
            "CREATE FUNCTION set_tenant(tenant TEXT) RETURNS VOID LANGUAGE sql AS $$ SELECT set_one('app.tenant', tenant) $$",
        ] {
            servers.place.run(makes).await;
        }
        let ways = [
            ("one", 1, "SET app.tenant = '${tenant}'", "SET ROLE ${role}"),
            ("three", 3, "SET app.tenant = '${tenant}'", "SET ROLE ${role}"),
            ("one_calls", 1, "SELECT set_tenant('${tenant}')", "SELECT set_one('role', '${role}')"),
            ("three_calls", 3, "SELECT set_tenant('${tenant}')", "SELECT set_one('role', '${role}')"),
        ];
        for (instance, connections, tenant, role) in ways {
            servers.instance(instance, connections, true).await;
            servers.opens_to_all(instance).await;
            let sets = &format!(
                "const {{ 'x-tenant': tenant, 'x-role': role }} = g.req.headers; if (tenant) await run(`{tenant}`); if (role) await run(`{role}`);"
            );
            for table in ["mine", "rows_of", "by_role"] {
                let before = vec![hook(servers.text(instance, sets))];
                servers.hooks_of(instance, &servers.whole(table), before, Vec::new()).await;
            }
        }
        let (place, database) = (&servers.place, servers.place.server.database.as_str());
        let names = |answer: &str| {
            ["of 1", "of 2", "of 2 too"].iter().filter(|name| answer.contains(&format!("\"{name}\""))).count()
        };
        let of_tenant = |tenant: &str| {
            if tenant.is_empty() {
                Document::new()
            } else {
                doc! { "x-tenant": tenant }
            }
        };
        let apis = [
            (K::GetAll, bson!({})),
            (K::Query, bson!({ "sort": { "name": 1 } })),
            (K::QueryStream, bson!({})),
            (K::Count, bson!({ "find": {} })),
        ];
        for (instance, ..) in ways {
            for (at, (api, body)) in apis.iter().enumerate() {
                let calls = ["1", "2", "", "3", "2", "1", "", "2"].map(async |tenant| {
                    let named = (instance, database, "public.mine");
                    (tenant, place.sends(named, plain(*api), body.clone(), of_tenant(tenant)).await)
                });
                for (tenant, answer) in join_all(calls).await {
                    let wanted = ["", "1", "2"].iter().position(|known| *known == tenant).unwrap_or(0);
                    let is_right = if *api == K::Count {
                        answer.contains(&format!(r#""data":{wanted}"#))
                            || answer.contains(&format!(r#""data": {wanted}"#))
                    } else {
                        answer.contains(r#""success":true"#) | answer.contains(r#""success": true"#)
                            && names(&answer) == wanted
                    };
                    if !is_right {
                        wrong.push(format!("{instance}, {api:?}, tenant {tenant:?} : {answer}, not {wanted}"));
                    }
                }
                // A row is of the tenant of the one who writes it, as the database makes it.
                let written = ["1", "2", ""].iter().enumerate().map(async |(n, tenant)| {
                    let id = i32::try_from(100 * (at + 1) + 10 * n).expect("a number");
                    let row = bson!([{ "id": id, "name": "new" }]);
                    let named = (instance, database, "public.rows_of");
                    let answer = place.call_with(named, plain(K::BulkInsert), row, of_tenant(tenant)).await;
                    let is = place
                        .says(&format!("SELECT coalesce(tenant, '') AS tenant FROM rows_of WHERE id = {id}"))
                        .await;
                    (is != format!(r#"[{{"tenant":"{tenant}"}}]"#))
                        .then(|| format!("{instance}, a row of {tenant:?} : {is} ; {answer}"))
                });
                wrong.extend(join_all(written).await.into_iter().flatten());
                place.run("DELETE FROM rows_of WHERE id >= 100").await;
            }
            let as_a_role = ["pg_monitor", "", "pg_monitor", "", ""].iter().enumerate().map(async |(id, role)| {
                let row = bson!([{ "id": i32::try_from(id).expect("a number") }]);
                let headers = if role.is_empty() { Document::new() } else { doc! { "x-role": *role } };
                let named = (instance, database, "public.by_role");
                let answer = place.call_with(named, plain(K::BulkInsert), row, headers).await;
                let asks = format!("SELECT count(*) AS n FROM by_role WHERE id = {id} AND who = 'pg_monitor'");
                let is = servers.ask(&By::Nobody, "sql", &asks).await;
                (is != if role.is_empty() { "0" } else { "1" } || answer.get("success") != Some(&Bson::Boolean(true)))
                    .then(|| format!("{instance}, as {role:?} : {is} ; {answer}"))
            });
            wrong.extend(join_all(as_a_role).await.into_iter().flatten());
            place.run("DELETE FROM by_role").await;
        }
        servers.place.close().await;
        wrong
    })
    .await;
}

/// Runs a test with code on PostgreSQL, whose connections can be left in a transaction.
async fn on_postgresql(name: &str, port: &str, test: impl AsyncFn(&Servers) -> Vec<String>) {
    with_code_on_a_server_of(POSTGRESQL, name, port, async |place| on_one(place, &test).await).await;
}

async fn on_one(place: Place, test: &impl AsyncFn(&Servers) -> Vec<String>) -> Vec<String> {
    let Some(servers) = Servers::of(place, &[POSTGRESQL]).await.map(Servers::naming_it) else { return Vec::new() };
    let wrong = test(&servers).await;
    servers.place.close().await;
    wrong
}

/// An API of a table writes in the transaction a hook of it opened : what the hook wrote and what the API did are there once a hook
/// after the API committed them, and nothing of it otherwise. What is kept of the table is what everybody sees.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_an_api_writes_in_the_transaction_of_its_hook() {
    on_postgresql("hook_tx", "47980", async |servers| {
        let mut wrong = Vec::new();
        servers.instance("two", 2, true).await;
        servers.opens_to_all("two").await;
        let of_the_hook = "INSERT INTO notes (id, name) VALUES (${g.req.headers['x-id']}, 'of the hook')";
        let before = format!("await run('{}'); await run(`{of_the_hook}`);", servers.opens());
        let after = "if (g.req.headers['x-ends']) await run(g.req.headers['x-ends']);";
        let hooks = |statements: &str| vec![hook(servers.text("two", statements))];
        servers.hooks_of("two", servers.notes(), hooks(&before), hooks(after)).await;
        let (place, database) = (&servers.place, servers.place.server.database.as_str());
        let there = async || servers.place.says("SELECT id, name FROM notes ORDER BY id").await;
        let first = there().await;
        let new = || bson!({ "name": "of the api" });
        let one = || bson!({ "find": { "id": 1 } });
        let of = |rows: &[(i32, &str)]| {
            let rows: Vec<Document> = rows.iter().map(|(id, name)| doc! { "id": *id, "name": *name }).collect();
            am_value::json::to_string(&Bson::from(rows))
        };
        let (hooks, api) = ("of the hook", "of the api");
        for (at, (kind, body, becomes)) in [
            (K::BulkInsert, bson!([{ "id": 70, "name": api }]), vec![(1, "first"), (50, hooks), (70, api)]),
            (K::UpdateById, new(), vec![(1, api), (51, hooks)]),
            (K::UpdateMany, bson!({ "find": { "id": 1 }, "updateData": new() }), vec![(1, api), (52, hooks)]),
            (K::DeleteById, Bson::Undefined, vec![(53, hooks)]),
            (K::QueryDelete, one(), vec![(54, hooks)]),
        ]
        .into_iter()
        .enumerate()
        {
            for ends in ["ROLLBACK", "", "COMMIT"] {
                let headers = doc! { "x-id": (50 + at).to_string(), "x-ends": ends };
                let named = ("two", database, servers.notes());
                let answer = place.call_with(named, plain(kind), body.clone(), headers).await;
                if answer.get("success") != Some(&Bson::Boolean(true)) {
                    wrong.push(format!("{kind:?}, {ends:?} : {answer}"));
                }
                if ends.is_empty() {
                    // (The transaction is rolled back once the answer is made : beside it.)
                    let holds = format!("UPDATE notes SET name = name WHERE id = {}", 1);
                    servers.at_once(&mut wrong, "after nobody ended it", &By::Nobody, ("two", &holds), "done").await;
                }
                let (is, wanted) = (there().await, if ends == "COMMIT" { of(&becomes) } else { first.clone() });
                let kept = place.rows(servers.notes()).await;
                if is != wanted || kept != wanted {
                    wrong.push(format!("{kind:?}, {ends:?} : {is}, kept {kept}, not {wanted}"));
                }
            }
            place.run("DELETE FROM notes").await;
            servers
                .expect(
                    &mut wrong,
                    "at first",
                    &By::Request("fills"),
                    ("two", "INSERT INTO notes (id, name) VALUES (1, 'first')"),
                    "done",
                )
                .await;
        }
        wrong
    })
    .await;
}

/// An API reads in the transaction a hook of it opened : its rows, and the ones of other tables they refer to (`deep`), which are
/// asked for beside each other, on the one connection the transaction has.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_a_deep_read_is_in_the_transaction_of_its_hook() {
    on_postgresql("hook_deep", "48007", async |servers| {
        let mut wrong = Vec::new();
        let (place, database) = (&servers.place, servers.place.server.database.as_str());
        let (orders, customers) = (servers.whole("orders"), servers.whole("customers"));
        for (instance, connections) in [("one", 1), ("three", 3)] {
            servers.instance(instance, connections, true).await;
            servers.opens_to_all(instance).await;
            // (The rows a row of SQL refers to are read by the schemas of both tables.)
            let of = |table: &str, more: Document| {
                let mut properties = doc! {
                    "id": { "__type": "number", "isPrimaryKey": true }, "name": { "__type": "string" },
                };
                properties.extend(more);
                doc! {
                    "user": place.shop.account, "active": true, "instanceName": instance, "databaseName": database,
                    "collectionName": table, "properties": properties, "calculated": { "primaryKey": "id" },
                }
            };
            let refers = doc! { "customer_id": { "__type": "number", "table": &customers } };
            place.shop.store(collection::SCHEMAS, vec![of(&orders, refers), of(&customers, doc! {})]).await;
        }
        let writes = "INSERT INTO customers (id, name) VALUES (70, 'of the hook'), (71, 'of it too'); INSERT INTO orders (id, name, customer_id) VALUES (70, 'a', 70), (71, 'b', 71), (72, 'c', 70)";
        let before = format!("await run('{}'); await run(`{writes}`);", servers.opens());
        let after = "if (g.req.headers['x-ends']) await run(g.req.headers['x-ends']);";
        let body = bson!({
            "find": { "id": { "$gte": 70 } }, "sort": { "id": 1 }, "select": "id,customer_id",
            "deep": [{ "s_key": "customer_id", "select": "id,name" }],
        });
        let customer = |id: i32, name: &str| doc! { "id": id, "name": name };
        let (of_the_hook, of_it_too) = (customer(70, "of the hook"), customer(71, "of it too"));
        let wanted = bson!([
            { "id": 70, "customer_id": of_the_hook.clone() },
            { "id": 71, "customer_id": of_it_too },
            { "id": 72, "customer_id": of_the_hook },
        ]);
        for instance in ["one", "three"] {
            let hooks = |statements: &str| vec![hook(servers.text(instance, statements))];
            servers.hooks_of(instance, &orders, hooks(&before), hooks(after)).await;
            for ends in ["ROLLBACK", "", "COMMIT"] {
                let asked = (instance, database, orders.as_str());
                let answer = place.call_with(asked, schema(K::Query), body.clone(), doc! { "x-ends": ends }).await;
                let same = |one: &Bson| am_value::json::to_string(one);
                if answer.get("data").map(same) != Some(same(&wanted)) {
                    wrong.push(format!("{instance}, {ends:?} : {answer}"));
                }
                // (One nobody ended is rolled back once the answer is made : beside it.)
                servers.at_once(&mut wrong, "after it", &By::Nobody, (instance, "SELECT 1"), "1").await;
                let there = servers.ask(&By::Nobody, "sql", "SELECT COUNT(*) FROM orders WHERE id >= 70").await;
                if there != if ends == "COMMIT" { "3" } else { "0" } {
                    wrong.push(format!("{instance}, {ends:?} : {there} rows are there"));
                }
            }
            for table in ["orders", "customers"] {
                place.run(&format!("DELETE FROM {table} WHERE id >= 70")).await;
            }
        }
        wrong
    })
    .await;
}

/// A row which is saved with a row of another table, in the transaction of a hook : both are there, or none. One which can not be
/// saved takes the other one back in the same transaction, and what the hook wrote stays. (PostgreSQL takes nothing back in a
/// transaction in which something failed : `COMMIT` ends it as `ROLLBACK` does.)
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_rows_which_are_saved_together_are_in_the_transaction_of_a_hook() {
    on_postgresql("nested_tx", "47982", async |servers| {
        let mut wrong = Vec::new();
        servers.instance("two", 2, true).await;
        servers.opens_to_all("two").await;
        let (place, database) = (&servers.place, servers.place.server.database.as_str());
        let (orders, customers) = (servers.whole("orders"), servers.whole("customers"));
        let key = || doc! { "__type": "number", "isPrimaryKey": true };
        let name = || doc! { "__type": "string" };
        let schemas = [
            (&customers, doc! { "id": key(), "name": name() }),
            (&orders, doc! { "id": key(), "name": name(), "customer_id": { "__type": "number", "table": &customers } }),
        ]
        .map(|(table, properties)| {
            doc! {
                "user": place.shop.account, "active": true, "instanceName": "two", "databaseName": database,
                "collectionName": table, "properties": properties, "calculated": { "primaryKey": "id" },
            }
        });
        place.shop.store(collection::SCHEMAS, schemas.to_vec()).await;
        let of_the_hook = "INSERT INTO notes (id, name) VALUES (${g.req.headers['x-id']}, 'of the hook')";
        let before = format!("await run('{}'); await run(`{of_the_hook}`);", servers.opens());
        let ends = "await run(g.req.headers['x-ends']);";
        servers
            .hooks_of("two", &orders, vec![hook(servers.text("two", &before))], vec![hook(servers.text("two", ends))])
            .await;
        let counts = async |table: &str, id: i32| {
            servers.ask(&By::Nobody, "sql", &format!("SELECT count(*) AS n FROM {table} WHERE id = {id}")).await
        };
        for (at, (order, ends, wanted)) in [
            (80, "COMMIT", ["1", "1", "1"]),
            (81, "ROLLBACK", ["0", "0", "0"]),
            // (There is an order 1 : its customer is saved before that is known.)
            (1, "COMMIT", ["1", "0", "0"]),
            (82, "COMMIT", ["1", "1", "1"]),
        ]
        .into_iter()
        .enumerate()
        {
            let id = 90 + i32::try_from(at).expect("a number");
            let row = bson!([{ "id": order, "name": "nested", "customer_id": { "id": id, "name": "nested" } }]);
            let headers = doc! { "x-id": id.to_string(), "x-ends": ends };
            let answer = place.call_with(("two", database, &orders), schema(K::BulkInsert), row, headers).await;
            let is_saved = answer.get("success") == Some(&Bson::Boolean(true));
            // (A hook after an API which failed does not run : nobody ended the transaction.)
            let wanted = if order == 1 { ["1", "0", "0"] } else { wanted };
            let is = [counts("orders", order).await, counts("customers", id).await, counts("notes", id).await];
            if is_saved != (order != 1) || is != wanted {
                wrong.push(format!("{order}, {ends} : {is:?}, not {wanted:?} : {answer}"));
            }
            servers
                .at_once(&mut wrong, "after it", &By::Nobody, ("two", "UPDATE orders SET name = name"), "done")
                .await;
        }
        wrong
    })
    .await;
}

/// A statement of a caller outside runs in the transaction a hook of the API opened, which a hook after it ends. The caller has none
/// of their own then : what they write next is there at once.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_a_statement_of_a_caller_is_in_the_transaction_of_a_hook() {
    on_postgresql("around_tx", "47984", async |servers| {
        let mut wrong = Vec::new();
        servers.instance("two", 2, true).await;
        for (round, ends) in ["COMMIT", "ROLLBACK", ""].into_iter().enumerate() {
            let [before, mine] = ["before", "mine"].map(|name| format!("{name} {round}"));
            let opens = format!("await run('{}'); await run(\"{}\");", servers.opens(), writes(&before));
            let after = if ends.is_empty() {
                Vec::new()
            } else {
                vec![hook(servers.text("two", &format!("await run('{ends}');")))]
            };
            servers.hooks_of_statements(vec![hook(servers.text("two", &opens))], after).await;
            servers.expect(&mut wrong, ends, &By::Caller("around-tx"), ("two", &writes(&mine)), "done").await;
            let stays = if ends == "COMMIT" { "1" } else { "0" };
            let seen = (servers.seen(&before).await, servers.seen(&mine).await);
            if seen != (stays.to_owned(), stays.to_owned()) {
                wrong.push(format!("{ends:?} : {seen:?} are there"));
            }
            servers.hooks_of_statements(Vec::new(), Vec::new()).await;
            servers.expect(&mut wrong, "the next one", &By::Caller("around-tx"), ("two", &writes(&mine)), "done").await;
            let seen = servers.seen(&mine).await;
            if seen != if ends == "COMMIT" { "2" } else { "1" } {
                wrong.push(format!("{ends:?}, the next one : {seen} are there"));
            }
        }
        wrong
    })
    .await;
}

/// Code which leaves a transaction open on the only connection of a pool, by each way it can run : who comes after the request,
/// the run or the page finds the connection free, and nothing of what was written.
#[test]
fn on_a_server_what_code_left_open_is_gone_with_what_it_ran_for() {
    crate::testing::on_a_worker_stack(async || {
        on_postgresql("left_ways", "47986", async |servers| leaves_open_by_each_way(servers, false).await).await;
    });
}

/// The same for the code which runs on the machine of the server, beside an agent which has a pool of its own : the server tells
/// the agent when the request is over.
#[test]
fn on_a_server_what_code_left_open_in_an_agent_is_gone_with_what_it_ran_for() {
    crate::testing::on_a_worker_stack(async || {
        let ways = async |servers: &Servers| leaves_open_by_each_way(servers, true).await;
        with_agents_on_a_server_of(POSTGRESQL, "left_agent", "47988", async |place| on_one(place, &ways).await).await;
    });
}

/// `native` : the code runs on the machine of the server. (The one of a test case always runs in a sandbox, and the custom API it
/// runs where that one belongs.)
async fn leaves_open_by_each_way(servers: &Servers, native: bool) -> Vec<String> {
    let mut wrong = Vec::new();
    servers.instance("one", 1, true).await;
    servers.opens_to_all("one").await;
    let (place, app) = (&servers.place, &servers.place.shop.app);
    let (account, shop) = (place.shop.account, &place.shop);
    let on = |mut what: Document| {
        what.insert("runOnNativeProcess", native);
        what
    };
    let leaves = |row: &str| servers.leaves_open("one", row);
    let hooks = |row: &str| vec![on(hook(leaves(row)))];
    let nothing = || servers.text("one", "return 'nothing';");
    // (The hook after an API goes on in what the one before it left open.)
    let goes_on = format!(
        "const there = await number(\"SELECT count(*) AS n FROM here WHERE name = 'around'\"); await run(\"{}\"); g.res.output = 'there ' + there;",
        writes("around")
    );
    let id = "pg_backend_pid()";
    let connection = format!("return String(await number('SELECT {id} AS n'));");
    for (name, code, before, after) in [
        ("connection", servers.text("one", &connection), Vec::new(), Vec::new()),
        ("itself", leaves("itself"), Vec::new(), Vec::new()),
        ("around", nothing(), hooks("around"), vec![on(hook(servers.text("one", &goes_on)))]),
        ("after", nothing(), Vec::new(), hooks("after")),
    ] {
        let version =
            doc! { "name": "Original", "version": "-1", "isActive": true, "preHooks": before, "postHooks": after };
        let custom_api = on(doc! {
            "user": account, "active": true, "name": name, "path": format!("/{name}"), "requestMethod": "GET",
            "apiAccessType": "IS_PUBLIC", "functionCode": &code, "functionCodeJS": code, "versions": [version],
        });
        shop.store(collection::CUSTOM_APIS, vec![custom_api]).await;
    }
    let listeners =
        [leaves("listener"), nothing()].map(|code| on(doc! { "name": "of the test", "apiCodeStrJS": code }));
    let event = doc! { "user": account, "active": true, "name": "left", "eventListeners": listeners.to_vec() };
    shop.store(collection::EVENTS, vec![event]).await;
    let open =
        |api: SystemApi| doc! { "user": account, "apiId": api.id(), "active": true, "apiAccessType": "IS_PUBLIC" };
    shop.store(collection::SYSTEM_API_SETTINGS, vec![open(SystemApi::EmitEvent)]).await;
    servers.hooks_of("one", servers.notes(), hooks("table"), Vec::new()).await;
    let opens = servers.leaves_open("one", "test");
    let tests = format!(
        "{}\nmodule.exports = [{{ name: 'leaves', code: main }}, {{ name: 'runs', code: async (g) => {{ await g.sys.test.runCustomApi({{ name: 'itself' }}); }} }}];\n",
        opens.trim_end().trim_end_matches("module.exports = main;")
    );
    let test_case = doc! { "user": account, "active": true, "name": "left", "testCaseCodeJS": tests };
    shop.store(collection::TEST_CASES, vec![test_case]).await;
    let person = app.find_one(collection::USERS, doc! { "_id": account }).await.expect("read").expect("the account");

    // Whose connection the code has : the one of the server, or the one of its agent.
    let of_server = servers.ask(&By::Nobody, "one", &format!("SELECT {id} AS n")).await;
    let of_code = servers.asks("connection").await;
    if (of_code == Bson::from(of_server.as_str())) == native {
        wrong.push(format!("the connection of the code is {of_code}, the one of the server {of_server}"));
    }

    let database = place.server.database.as_str();
    for round in 0..2 {
        for (api, answers) in [("itself", Bson::Null), ("around", "there 1".into()), ("after", "nothing".into())] {
            let answer = servers.asks(api).await;
            if answer != answers {
                wrong.push(format!("round {round}, a custom API, {api} : {answer}"));
            }
            servers.has_ended(&mut wrong, &format!("round {round}, a custom API, {api}"), api).await;
        }

        let named = ("one", database, servers.notes());
        let answer = place.call_with(named, plain(K::Query), bson!({}), Document::new()).await;
        if answer.get("success") != Some(&Bson::Boolean(true)) {
            wrong.push(format!("round {round}, a table with a hook : {answer}"));
        }
        servers.has_ended(&mut wrong, &format!("round {round}, a hook of a table"), "table").await;

        servers.hooks_of_statements(hooks("statement"), Vec::new()).await;
        let asks = format!("SELECT count(*) AS n FROM here WHERE name = 'statement' AND {round} = {round}");
        // (It runs where the server has its connection : it sees what its hook wrote when that is the same one.)
        let wanted = if native { "0" } else { "1" };
        servers.expect(&mut wrong, "a statement with a hook", &By::Caller("left-ways"), ("one", &asks), wanted).await;
        servers.has_ended(&mut wrong, &format!("round {round}, a hook of a statement"), "statement").await;
        servers.hooks_of_statements(Vec::new(), Vec::new()).await;

        servers.system(SystemApi::EmitEvent, bson!({ "name": "left", "eventData": {} })).await;
        app.background.wait_for_all().await;
        servers.has_ended(&mut wrong, &format!("round {round}, a listener"), "listener").await;

        let options = crate::test_cases::Options::of(Some(&doc! { "coverage": false }));
        let ran = crate::test_cases::run(app, &person, options).await.expect("a run of the tests");
        if ran.get_str("status").ok() != Some("PASSED") {
            wrong.push(format!("round {round}, a test case : {ran}"));
        }
        for row in ["test", "itself"] {
            servers.has_ended(&mut wrong, &format!("round {round}, a test case, {row}"), row).await;
        }

        let scheduler = on(doc! {
            "_id": ObjectId::new(), "user": account, "active": true, "name": "left", "schedulerCodeJS": leaves("scheduler"),
        });
        crate::jobs::schedulers::fire_now(app, scheduler).await;
        servers.has_ended(&mut wrong, &format!("round {round}, a scheduler"), "scheduler").await;
    }
    if !native {
        wrong.extend(leaves_open_by_a_page(servers).await);
    }
    wrong
}

/// A page of a website whose account reaches the same database. (Its code runs in the server.)
async fn leaves_open_by_a_page(servers: &Servers) -> Vec<String> {
    let mut wrong = Vec::new();
    let (app, database) = (&servers.place.shop.app, &servers.place.server.database);
    let run = |statement: &str| {
        format!(
            "await ctx.sys.system.executeQuery({{ instance: 'one', database: '{database}', query: \"{statement}\" }}).catch(() => null);"
        )
    };
    let asks = format!(
        "await ctx.sys.system.executeQuery({{ instance: 'one', database: '{database}', query: \"SELECT count(*) AS n FROM here WHERE name = 'page'\" }}) as any"
    );
    let page = format!(
        "import type {{ PageContext }} from 'am-ssr';\nexport async function loader(ctx: PageContext) {{\n    {}\n    {}\n    const found = {asks};\n    return {{ is: String((found.recordset ?? found)[0].n) }};\n}}\nexport default function Left({{ data }}: {{ data: {{ is: string }} }}) {{\n    return <p>it is [{{data.is}}]</p>;\n}}\n",
        run(servers.opens()),
        run(&writes("page"))
    );
    website(app, "data: { allowSys: true }", &[("pages/left.tsx", &page)]).await;
    let stored = app.meta.database().collection::<Document>(collection::INSTANCES);
    let mut instance = stored.find_one(doc! { "name": "one" }).await.expect("read").expect("the instance");
    let owner = app.find_one(collection::USERS, doc! { "apiPath": "owner" }).await.expect("read").expect("a person");
    instance.extend(doc! { "_id": ObjectId::new(), "user": owner.get_object_id("_id").expect("an id") });
    servers.place.shop.store(collection::INSTANCES, vec![instance]).await;
    for round in 0..2 {
        let page = text(&Browser::new(app).get("/ssr/owner/demo/left").await);
        if !page.contains("it is [1]") {
            wrong.push(format!("round {round}, the page : {page}"));
        }
        servers.has_ended(&mut wrong, &format!("round {round}, a page"), "page").await;
    }
    wrong
}

/// What API Maker does for a request besides its statements is done in the transaction of the request, or beside it when the pool
/// has no other connection : an index is made, a script runs, the tables are listed. Nobody waits for themself.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_what_a_request_does_in_its_transaction_waits_for_nobody() {
    on_postgresql("beside_tx", "47990", async |servers| {
        let mut wrong = Vec::new();
        // (Who writes waits a moment for what is asked on the connection the request holds.)
        servers.place.shop.app.links.wait_as_in_use();
        let database = servers.place.server.database.clone();
        for (instance, connections) in [("one", 1), ("two", 2)] {
            servers.instance(instance, connections, true).await;
            for ends in ["COMMIT", "ROLLBACK"] {
                let id = format!("beside-tx-{instance}-{ends}");
                let sys = servers.code(Some(&id));
                let by = By::Run(Box::new(servers.code(Some(&id))));
                let what = |step: &str| format!("{instance}, {ends}, {step}");
                servers.turns(&mut wrong, &what("opens"), &by, (instance, servers.opens())).await;
                let made = format!("made_{instance}_{}", ends.to_lowercase());
                let makes = format!("CREATE TABLE {made} (id INT NOT NULL, name VARCHAR(20))");
                servers.expect(&mut wrong, &what("makes a table"), &by, (instance, &makes), "done").await;
                let table = servers.whole(&made);
                let asked = |more: Document| {
                    let mut asked = doc! { "instance": instance, "database": &database, "collection": &table };
                    asked.extend(more);
                    asked
                };
                let index =
                    asked(doc! { "name": format!("by_name_{made}"), "fields": [{ "name": "name", "order": "ASC" }] });
                for (name, args, says) in [
                    ("system.createIndexes", doc! { "indexes": [index] }, made.as_str()),
                    ("system.getIndexes", asked(Document::new()), made.as_str()),
                    ("system.getTableMeta", asked(Document::new()), "originalDBType"),
                ] {
                    let runner: Arc<dyn am_sandbox::There> = Arc::new(Runner);
                    let called = am_sandbox::Calls::call(&sys, name, vec![Bson::Document(args)], runner);
                    match tokio::time::timeout(ENDS * 2, called).await {
                        Err(_) => wrong.push(format!("{} : it waits", what(name))),
                        Ok(called) => {
                            let said = said_by(called);
                            if !said.contains(says) {
                                wrong.push(format!("{} : {said}", what(name)));
                            }
                        }
                    }
                }
                // A script has a connection of its own, on the place of another one or, when there is none, beside them all.
                let said = tokio::time::timeout(
                    ENDS * 2,
                    servers.runs_a_script(instance, &id, &format!("s {instance} {ends}")),
                )
                .await;
                if !matches!(&said, Ok(Ok(1))) {
                    wrong.push(format!("{} : {said:?}", what("a script")));
                }
                servers.turns(&mut wrong, &what("ends"), &by, (instance, ends)).await;
                let is_there = servers.ask(&By::Nobody, "sql", &format!("SELECT count(*) AS n FROM {made}")).await;
                if is_there != if ends == "COMMIT" { "0" } else { "refused" }
                    && !(ends == "ROLLBACK" && is_there.starts_with("refused"))
                {
                    wrong.push(format!("{} : {is_there}", what("its table afterwards")));
                }
                let seen = servers.seen(&format!("s {instance} {ends}")).await;
                if seen != "1" {
                    wrong.push(format!("{} : {seen} rows of the script", what("afterwards")));
                }
            }
        }
        wrong
    })
    .await;
}

impl Servers {
    /// A script of one statement, for the request with this id : how many statements were done.
    async fn runs_a_script(&self, instance: &str, id: &str, row: &str) -> Result<usize, String> {
        let app = &self.place.shop.app;
        let of = doc! { "user": self.place.shop.account, "name": instance };
        let stored = app.meta.database().collection::<Document>(collection::INSTANCES);
        let found = Arc::new(stored.find_one(of).await.expect("read").expect("the instance"));
        let (mut am, engine) = self.place.reach_by(&found).await;
        let request = crate::request::Sender::number_of(id);
        am.common.internals.sender = Some(crate::request::Sender { request, caller: None });
        let statements = [crate::engine::script::Statement::Sql(writes(row))];
        let ran =
            engine.catalog().run_script(app, &am, &self.place.server.database, &statements, Default::default()).await;
        ran.map(|report| report.counts()[0]).map_err(|thrown| format!("{thrown:?}"))
    }
}
