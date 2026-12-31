//! What the functions of a database leave on the connection they are called on ([`super::super::pg_functions`]), on a server :
//! `AM_TEST_POSTGRESQL` (a scratch one), else the tests do nothing.

use std::collections::BTreeMap;

use super::settings_live_tests::{
    Database, FIRST, PROCESS, SECOND, TENANT, ask, ask_as, counted, made_for, run, said, streamed,
};
use super::*;
use crate::engine::tests_let_pass;

/// What calls a function which leaves something, and what of it the server needs. (Each `{}` is the name of the test.)
const MAKES: [&str; 17] = [
    "CREATE FUNCTION {}.sql_of(tenant text) RETURNS text LANGUAGE sql AS $$ SELECT set_config('app.tenant', $1, false) $$",
    "CREATE FUNCTION {}.standard_of(tenant text) RETURNS text RETURN set_config('app.tenant', tenant, false)",
    "CREATE FUNCTION {}.body_of(tenant text) RETURNS void LANGUAGE plpgsql AS $$ BEGIN PERFORM pg_catalog.set_config('app.tenant', tenant, false); END $$",
    "CREATE FUNCTION {}.put_together_of(tenant text) RETURNS void LANGUAGE plpgsql AS $$ BEGIN EXECUTE format('SET app.tenant = %L', tenant); END $$",
    "CREATE FUNCTION {}.any_of(name text, value text) RETURNS void LANGUAGE plpgsql AS $$ BEGIN PERFORM set_config(name, value, false); END $$",
    "CREATE FUNCTION {}.part_of(name text, value text) RETURNS void LANGUAGE plpgsql AS $$ BEGIN PERFORM set_config('app.' || name, value, false); END $$",
    "CREATE PROCEDURE {}.done_of(tenant text) LANGUAGE plpgsql AS $$ BEGIN PERFORM set_config('app.tenant', tenant, false); END $$",
    "CREATE FUNCTION {}.\"Of whom (it is) $1\"(tenant text) RETURNS text LANGUAGE sql AS $$ SELECT set_config('app.tenant', $1, false) $$",
    "CREATE FUNCTION {}.\"CalledOf\"(tenant text) RETURNS text LANGUAGE sql AS $$ SELECT {}.sql_of($1) $$",
    "CREATE FUNCTION {}.deep_of(tenant text) RETURNS text LANGUAGE plpgsql AS $$ BEGIN RETURN {}.\"CalledOf\"(tenant); END $$",
    "CREATE FUNCTION {}.calls_signs(tenant text) RETURNS text LANGUAGE sql AS $$ SELECT {}.\"Of whom (it is) $1\"($1) $$",
    "CREATE VIEW {}.view_of AS SELECT {}.sql_of('7') AS tenant",
    "CREATE FUNCTION {}.trigger_of() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN PERFORM {}.deep_of(NEW.tenant); RETURN NEW; END $$",
    "CREATE TABLE {}.with_a_trigger_of (tenant text)",
    "CREATE TRIGGER each_of BEFORE INSERT OR UPDATE ON {}.with_a_trigger_of FOR EACH ROW EXECUTE FUNCTION {}.trigger_of()",
    "CREATE FUNCTION {}.writes_of(tenant text) RETURNS void LANGUAGE sql AS $$ INSERT INTO {}.with_a_trigger_of VALUES ($1) $$",
    "CREATE TABLE {}.with_a_default_of (n int, tenant text DEFAULT {}.sql_of('7'))",
];

/// The ways to call one : each sets `app.tenant` to 7.
const CALLS: [&str; 19] = [
    "SELECT {}.sql_of('7')",
    "SELECT * FROM {}.SQL_OF('7')",
    "SELECT {}.standard_of('7')",
    "SELECT {}.body_of('7')",
    "SELECT {}.put_together_of('7')",
    "SELECT {}.any_of('app.tenant', '7')",
    "SELECT {}.part_of('tenant', '7')",
    "CALL {}.done_of('7')",
    "SELECT {}.\"Of whom (it is) $1\"('7')",
    "SELECT {}.\"CalledOf\"('7')",
    "SELECT {}.deep_of('7')",
    "SELECT {}.calls_signs('7')",
    "SELECT * FROM {}.view_of",
    "INSERT INTO {}.with_a_trigger_of VALUES ('7')",
    "UPDATE {}.with_a_trigger_of SET tenant = tenant",
    "SELECT {}.writes_of('7')",
    "INSERT INTO {}.with_a_default_of (n) VALUES (1)",
    "DO $$ BEGIN PERFORM {}.sql_of('7'); END $$",
    "SELECT 1; SELECT {}.sql_of('7')",
];

/// Makes the functions of a test. Gives the calls the server knows. (A body which is no text is new in PostgreSQL 14.)
async fn made(database: &Database) -> Vec<String> {
    let mut unknown = Vec::new();
    for makes in MAKES {
        if let Err(thrown) = rows(&database.admin, &database.text(makes), &[], false).await {
            assert!(makes.contains("standard_of"), "{makes} : {thrown:?}");
            unknown.push("standard_of");
        }
    }
    let is_known = |call: &&&str| !unknown.iter().any(|name| call.contains(name));
    CALLS.iter().filter(is_known).map(|call| database.text(call)).collect()
}

fn request(request: u64) -> Option<Sender> {
    Some(Sender { request, caller: None })
}

/// The request is over : what it left goes.
async fn is_over(pool: &Arc<Pool>, sender: Option<Sender>) {
    pool.kept.over(sender.expect("a request").request);
    // (It is taken off beside the statements which follow.)
    tokio::time::sleep(Duration::from_millis(30)).await;
}

/// Waits until nothing is left on any connection. What a request left is taken off beside the statements which follow : a
/// server with much to do takes a while for it.
async fn nothing_is_left(pool: &Arc<Pool>, what: &str) {
    for _ in 0..1000 {
        if !pool.kept.any() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("{what} : something is left");
}

/// What a function sets holds for the statements of the request which called it, on whichever connection they run, and for nobody
/// else, also when the text does not say what is set.
#[tokio::test]
async fn on_a_server_what_a_function_sets_is_nobody_elses() {
    let Some(database) = Database::open("fn_sets").await else { return };
    let calls = made(&database).await;
    for connections in [1, 2] {
        let pool = database.pool(connections);
        for (at, call) in calls.iter().enumerate() {
            let sender = request(100 + at as u64);
            let what = format!("{connections}, {call}");
            run(&pool, sender, call).await;
            for round in 0..2 {
                assert_eq!(ask(&pool, sender, TENANT, &[]).await, "7", "{what}, {round}");
                assert_eq!(made_for(&pool, sender, TENANT).await, "7", "{what}, {round} : made for it");
                if connections == 1 && (call.contains("any_of") || call.contains("part_of")) {
                    // (Others wait for the one connection until the request is over : nobody can give that setting back.)
                    continue;
                }
                for other in [SECOND, None] {
                    assert_eq!(ask(&pool, other, TENANT, &[]).await, "", "{what}, {round} : another one");
                }
                assert_eq!(said(rows(&pool, TENANT, &[], true).await), "", "{what}, {round} : API Maker");
                assert_eq!(streamed(&pool, None, TENANT).await, "", "{what}, {round} : its rows");
            }
            is_over(&pool, sender).await;
            for other in [sender, SECOND, None] {
                if other != sender {
                    assert_eq!(ask(&pool, other, TENANT, &[]).await, "", "{what} : once it is over");
                }
            }
        }
    }
    database.clear().await;
}

/// The same for the statements API Maker makes : what a trigger, a view or a default sets for one of them is not there for the
/// next one, whichever way it was sent.
#[tokio::test]
async fn on_a_server_what_a_function_sets_for_a_statement_of_api_maker_is_nobody_elses() {
    let Some(database) = Database::open("fn_own").await else { return };
    made(&database).await;
    let pool = database.pool(1);
    // (The functions are known once a text of somebody ran.)
    run(&pool, FIRST, "SELECT 1").await;
    let own = async |pool: &Arc<Pool>, way: &str, sql: &str, sender: Option<Sender>| match way {
        "alone" => made_for(pool, sender, sql).await,
        "as rows" => streamed(pool, sender, sql).await,
        way => {
            let mut transaction = Transaction::open(Arc::clone(pool), "BEGIN").await.expect("a connection");
            let ran = transaction.run(&[(sql, &[])], way == "committed at once").await;
            let found = ran.unwrap_or_else(|failed| panic!("{sql} : {failed:?}"));
            match way {
                "committed" => transaction.commit().await.expect("committed"),
                "rolled back" => transaction.rollback().await,
                _ => {}
            }
            said(Ok(found.into_iter().next().unwrap_or_default()))
        }
    };
    let ways = ["alone", "as rows", "committed at once", "committed", "rolled back"];
    for call in [
        "SELECT * FROM {}.view_of",
        "INSERT INTO {}.with_a_trigger_of VALUES ('7') RETURNING tenant",
        "INSERT INTO {}.with_a_default_of (n) VALUES (1) RETURNING tenant",
        "SELECT {}.deep_of('7')",
    ] {
        let call = database.text(call);
        for way in ways {
            for sender in [None, FIRST] {
                assert_eq!(own(&pool, way, &call, sender).await, "7", "{way}, {call}");
                for other in [SECOND, None] {
                    assert_eq!(ask(&pool, other, TENANT, &[]).await, "", "{way}, {call}, {sender:?} : another one");
                }
                assert_eq!(said(rows(&pool, TENANT, &[], true).await), "", "{way}, {call}, {sender:?} : API Maker");
                run(&pool, FIRST, "RESET app.tenant").await;
            }
        }
    }
    // As the role of a caller, for whom it stays until the request is over.
    for grants in
        ["GRANT EXECUTE ON ALL FUNCTIONS IN SCHEMA {} TO {}", "GRANT SELECT, INSERT ON ALL TABLES IN SCHEMA {} TO {}"]
    {
        database.run(grants).await;
    }
    for call in ["SELECT {}.deep_of('7')", "INSERT INTO {}.with_a_trigger_of VALUES ('7')"] {
        ask_as(&pool, FIRST, &database.name, &database.text(call)).await;
        for round in 0..2 {
            assert_eq!(ask_as(&pool, FIRST, &database.name, TENANT).await, "7", "{call}, {round}");
            assert_eq!(ask_as(&pool, SECOND, &database.name, TENANT).await, "", "{call}, {round}");
            assert_eq!(ask(&pool, None, TENANT, &[]).await, "", "{call}, {round}");
        }
        run(&pool, FIRST, "RESET app.tenant").await;
    }
    database.clear().await;
}

/// A table of the session, a lock, a prepared statement, a channel : what a function makes is there for the request which called
/// it, and goes with it. What a function gives back is looked for where it is.
#[tokio::test]
async fn on_a_server_what_a_function_makes_goes_with_its_request() {
    let Some(database) = Database::open("fn_makes").await else { return };
    for makes in [
        "CREATE FUNCTION {}.makes_a_table() RETURNS void LANGUAGE plpgsql AS $$ BEGIN CREATE TEMP TABLE IF NOT EXISTS of_{} (n int); INSERT INTO of_{} VALUES (1); END $$",
        "CREATE FUNCTION {}.makes_and_drops() RETURNS void LANGUAGE plpgsql AS $$ BEGIN CREATE TEMP TABLE of_{} (n int) ON COMMIT DROP; END $$",
        "CREATE FUNCTION {}.takes_a_lock(n bigint) RETURNS void LANGUAGE sql AS $$ SELECT pg_advisory_lock(471100, $1::int) $$",
        "CREATE FUNCTION {}.gives_it_back(n bigint) RETURNS boolean LANGUAGE sql AS $$ SELECT pg_advisory_unlock(471100, $1::int) $$",
        "CREATE FUNCTION {}.listens() RETURNS void LANGUAGE plpgsql AS $$ BEGIN LISTEN of_{}; END $$",
        "CREATE FUNCTION {}.calls_both(n bigint) RETURNS void LANGUAGE plpgsql AS $$ BEGIN PERFORM {}.makes_a_table(); PERFORM {}.takes_a_lock(n); END $$",
    ] {
        database.run(makes).await;
    }
    let pool = database.pool(3);
    let rows_there = database.text("SELECT count(*) FROM of_{}");
    let locks = "SELECT count(*) FROM pg_locks WHERE locktype = 'advisory' AND classid = 471100";
    let channels = "SELECT count(*) FROM pg_listening_channels()";
    let is_none = |said: &str| said == "0" || said.starts_with("refused : relation");
    for (at, (call, asks)) in [
        ("SELECT {}.makes_a_table()", vec![rows_there.as_str()]),
        ("SELECT {}.listens()", vec![channels]),
        ("SELECT {}.calls_both(1)", vec![rows_there.as_str(), "SELECT pg_advisory_unlock(471100, 1)::int"]),
    ]
    .into_iter()
    .enumerate()
    {
        let sender = request(200 + at as u64);
        run(&pool, sender, &database.text(call)).await;
        for asked in &asks {
            for other in [SECOND, None] {
                let said = ask(&pool, other, asked, &[]).await;
                assert!(is_none(&said), "{call}, {asked} : {said} for another one");
            }
            assert_eq!(ask(&pool, sender, asked, &[]).await, "1", "{call}, {asked}");
        }
        is_over(&pool, sender).await;
        for asked in &asks {
            for other in [request(299), None, None, None] {
                let said = ask(&pool, other, asked, &[]).await;
                assert!(is_none(&said), "{call}, {asked} : {said} once it is over");
            }
        }
        assert_eq!(ask(&pool, None, locks, &[]).await, "0", "{call}");
    }
    // (A lock which is given back on another connection stays.)
    for round in 0..3 {
        run(&pool, FIRST, &database.text("SELECT {}.takes_a_lock(2)")).await;
        let both = [ask(&pool, SECOND, PROCESS, &[]), ask(&pool, None, PROCESS, &[])];
        futures_util::future::join_all(both).await;
        let gives = database.text("SELECT {}.gives_it_back(2)");
        assert_eq!(ask(&pool, FIRST, &gives, &[]).await, "t", "{round}");
        assert_eq!(ask(&pool, None, locks, &[]).await, "0", "{round}");
    }
    // What ends with its transaction is nothing which is kept.
    is_over(&pool, FIRST).await;
    run(&pool, FIRST, &database.text("SELECT {}.makes_and_drops()")).await;
    nothing_is_left(&pool, "at the end").await;
    database.clear().await;
}

/// Everybody waits for the server once : whoever comes first, however many come at the same time. The other statements take one
/// round trip each, whether a function which leaves something is there or not.
#[tokio::test]
async fn on_a_server_the_functions_are_read_once() {
    let Some(database) = Database::open("fn_once").await else { return };
    made(&database).await;
    let (through, trips) = counted(&database.server, None).await;
    let pool = Database::pool_of(&through, 1);
    run(&pool, FIRST, "SELECT 1").await;
    let first = trips.load(Ordering::SeqCst);
    let asks = futures_util::future::join_all((0..20).map(|at| ask(&pool, request(at), "SELECT 1", &[]))).await;
    assert!(asks.iter().all(|said| said == "1"));
    // (Each request of the ones which run after each other is a round trip.)
    assert_eq!(trips.load(Ordering::SeqCst) - first, 20);
    // (The first time a server gives settings back, it is made sure that it can.)
    let call = database.text("SELECT {}.deep_of('7')");
    run(&pool, FIRST, &call).await;
    run(&pool, SECOND, "SELECT 1").await;
    for round in 10..15 {
        for (sender, sql, expected) in [
            (request(round), call.as_str(), "7"),
            (request(round), TENANT, "7"),
            (SECOND, TENANT, ""),
            (request(round + 100), call.as_str(), "7"),
            (None, TENANT, ""),
        ] {
            let before = trips.load(Ordering::SeqCst);
            assert_eq!(ask(&pool, sender, sql, &[]).await, expected, "{round}, {sql}");
            assert_eq!(trips.load(Ordering::SeqCst) - before, 1, "round trips of {sql}, {round}");
        }
    }
    // Many which come first at the same time.
    let pool = Database::pool_of(&through, 10);
    let before = trips.load(Ordering::SeqCst);
    let asks = futures_util::future::join_all((0..10).map(|at| ask(&pool, request(at), "SELECT 1", &[]))).await;
    assert!(asks.iter().all(|said| said == "1"));
    let all = trips.load(Ordering::SeqCst) - before;
    // (Ten connections, each with its greeting and its statement, and one reading of a few statements.)
    assert!(all < 10 * 5 + first, "{all} round trips");
    database.clear().await;
}

/// A function which is made or changed is known to the next text, once its transaction is committed. One which somebody else made
/// is known a while later, and nobody waits for that.
#[tokio::test]
async fn on_a_server_functions_which_are_changed_are_read_again() {
    let Some(database) = Database::open("fn_changed").await else { return };
    let pool = database.pool(2);
    let makes = |name: &str, does: &str| {
        let text =
            format!("CREATE OR REPLACE FUNCTION {{}}.{name}_{{}}() RETURNS text LANGUAGE sql AS $$ SELECT {does} $$");
        database.text(&text)
    };
    let sets = "set_config('app.tenant', '7', false)";
    let is_followed = async |name: &str, sender: u64| {
        let sender = request(sender);
        assert_eq!(ask(&pool, sender, &database.text(&format!("SELECT {{}}.{name}_{{}}()")), &[]).await, "7", "{name}");
        let mut others = BTreeSet::new();
        for other in [SECOND, None, SECOND, None] {
            others.insert(ask(&pool, other, TENANT, &[]).await);
        }
        is_over(&pool, sender).await;
        database.run("SELECT 1").await;
        others == BTreeSet::from([String::new()])
    };
    run(&pool, FIRST, "SELECT 1").await;

    // By a text of somebody, by one of nobody, in one which changes it, and in a transaction.
    run(&pool, FIRST, &makes("one", sets)).await;
    assert!(is_followed("one", 300).await);
    run(&pool, None, &format!("{}; SELECT 1", makes("two", &database.text("{}.one_{}()")))).await;
    assert!(is_followed("two", 301).await);
    run(&pool, FIRST, &makes("three", "'7'::text")).await;
    assert!(is_followed("three", 302).await);
    run(&pool, FIRST, &makes("three", sets)).await;
    assert!(is_followed("three", 303).await);
    run(&pool, FIRST, "BEGIN").await;
    run(&pool, FIRST, &makes("four", sets)).await;
    // (Somebody else asks meanwhile, and does not see it.)
    run(&pool, SECOND, "SELECT 1").await;
    run(&pool, FIRST, "COMMIT").await;
    assert!(is_followed("four", 304).await);

    // By a later text of the transaction it was made in, where nobody can know it.
    for ends in ["COMMIT", "ROLLBACK"] {
        let sender = request(if ends == "COMMIT" { 310 } else { 311 });
        run(&pool, sender, "BEGIN").await;
        run(&pool, sender, &makes("inside", sets)).await;
        assert_eq!(ask(&pool, sender, &database.text("SELECT {}.inside_{}()"), &[]).await, "7");
        run(&pool, sender, ends).await;
        let is = if ends == "COMMIT" { "7" } else { "" };
        assert_eq!(ask(&pool, sender, TENANT, &[]).await, is, "{ends}");
        for other in [SECOND, None, SECOND, None] {
            assert_eq!(ask(&pool, other, TENANT, &[]).await, "", "{ends}");
        }
        is_over(&pool, sender).await;
        for other in [SECOND, None, SECOND, None] {
            assert_eq!(ask(&pool, other, TENANT, &[]).await, "", "{ends}, once it is over");
        }
        run(&pool, None, &database.text("DROP FUNCTION IF EXISTS {}.inside_{}()")).await;
    }

    // By somebody else.
    // (A name is one of this run : the server can have functions of others.)
    let is_known = |name: &str| pool.functions.called_by(&database.text(&format!("SELECT {name}_{{}}()"))).0.is_some();
    pool.functions.are_changed();
    run(&pool, SECOND, "SELECT 1").await;
    rows(&database.admin, &makes("five", sets), &[], false).await.expect("made");
    tests_let_pass(50);
    run(&pool, SECOND, "SELECT 1").await;
    assert!(is_known("one") && !is_known("five"));
    // (It holds for longer when the server took its time.)
    tests_let_pass(3600);
    run(&pool, SECOND, "SELECT 1").await;
    until(|| is_known("five")).await;
    assert!(is_followed("five", 305).await);
    database.clear().await;
}

/// Waits until something is so.
async fn until(is_so: impl Fn() -> bool) {
    for _ in 0..500 {
        if is_so() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("it is not so");
}

/// Where nobody ever writes a text, the statements of API Maker wait for nothing : the functions are asked for beside them. While
/// what is known is old, they go by it.
#[tokio::test]
async fn on_a_server_the_statements_of_api_maker_learn_the_functions_beside() {
    let Some(database) = Database::open("fn_beside").await else { return };
    made(&database).await;
    let (through, trips) = counted(&database.server, None).await;
    let pool = Database::pool_of(&through, 1);
    let writes = database.text("INSERT INTO {}.with_a_trigger_of VALUES ('7') RETURNING tenant");
    assert_eq!(made_for(&pool, None, "SELECT 'one'").await, "one");
    until(|| pool.functions.called_by(&writes).0.is_some()).await;
    let is_followed = async |what: &str| {
        assert_eq!(made_for(&pool, None, &writes).await, "7", "{what}");
        assert_eq!(said(rows(&pool, TENANT, &[], true).await), "", "{what}");
    };
    is_followed("at first").await;
    let before = trips.load(Ordering::SeqCst);
    for _ in 0..5 {
        is_followed("later").await;
    }
    assert_eq!(trips.load(Ordering::SeqCst) - before, 10, "nothing else is asked");
    pool.functions.are_changed();
    is_followed("while the functions change").await;
    until(|| !pool.functions.called_by(&writes).1).await;
    is_followed("once they are known again").await;
    database.clear().await;
}

/// The server can need longer to look through its functions than somebody waits : whatever runs meanwhile can leave anything.
#[tokio::test]
async fn on_a_server_which_looks_for_long_a_text_can_leave_anything() {
    let Some(database) = Database::open("fn_slow").await else { return };
    let calls = made(&database).await;
    // (Enough of them for a server which may look for a thousandth of a second.)
    database
        .run("DO $do$ BEGIN FOR n IN 1..400 LOOP EXECUTE format('CREATE FUNCTION {}.f_%s() RETURNS void LANGUAGE plpgsql AS %L', n, 'BEGIN PERFORM 1; /* ' || repeat('nothing of interest ', 300) || ' */ END'); END LOOP; END $do$")
        .await;
    let is_slow: &'static [[&'static str; 2]] = &[
        ["SET LOCAL statement_timeout = 1000;", "SET LOCAL statement_timeout = 1   ;"],
        ["SET LOCAL statement_timeout = 60000;", "SELECT pg_sleep(2)                 ;"],
    ];
    let (through, _) = counted(&database.server, Some((is_slow, Arc::new(AtomicBool::new(true))))).await;
    // (One for each request which runs, and one for the others.)
    let pool = Database::pool_of(&through, 3);
    let is_known =
        || pool.functions.called_by(&database.text("SELECT {}.sql_of('7')")).0.is_some_and(|it| it.sets.is_some());
    for (at, call) in calls.iter().enumerate() {
        let sender = request(600 + at as u64);
        run(&pool, sender, call).await;
        assert_eq!(ask(&pool, sender, TENANT, &[]).await, "7", "{call}");
        for other in [SECOND, None, SECOND, None] {
            assert_eq!(ask(&pool, other, TENANT, &[]).await, "", "{call}");
        }
        is_over(&pool, sender).await;
        is_over(&pool, SECOND).await;
        for other in [None, SECOND, None] {
            assert_eq!(ask(&pool, other, TENANT, &[]).await, "", "{call} : once it is over");
        }
        is_over(&pool, SECOND).await;
        if at == 0 {
            assert!(!is_known(), "the server still looks for them");
        }
    }
    until(is_known).await;
    database.clear().await;
}

/// Before the server said for the first time which functions leave something, statements of API Maker run, however many : one of
/// them asks it, and the others leave it at that.
#[tokio::test]
async fn on_a_server_one_of_many_statements_asks_for_the_functions() {
    let Some(database) = Database::open("fn_many").await else { return };
    made(&database).await;
    let is_slow: &'static [[&'static str; 2]] =
        &[["SET LOCAL statement_timeout = 1000; ", "SELECT pg_sleep(0.9)              ; "]];
    let (through, trips) = counted(&database.server, Some((is_slow, Arc::new(AtomicBool::new(true))))).await;
    let pool = Database::pool_of(&through, 4);
    let counts = database.text("SELECT count(*)::text FROM {}.here");
    let known = || pool.functions.called_by(&database.text("SELECT {}.sql_of('7')")).0.is_some();
    for _ in 0..50 {
        made_for(&pool, None, &counts).await;
    }
    assert!(!known(), "the server still looks for them");
    until(known).await;
    // (Who asked is done with it once it noted the answer.)
    tokio::time::sleep(Duration::from_millis(50)).await;
    let before = trips.load(Ordering::SeqCst);
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(trips.load(Ordering::SeqCst), before, "nobody asks for them once more");
    made_for(&pool, None, &counts).await;
    assert_eq!(trips.load(Ordering::SeqCst) - before, 1, "nor beside the next statement");
    database.clear().await;
}

/// In a transaction nobody waits for another connection of the pool : there can be none.
#[tokio::test]
async fn on_a_server_functions_are_followed_in_a_transaction() {
    let Some(database) = Database::open("fn_inside").await else { return };
    let calls = made(&database).await;
    let pool = database.pool(1);
    let mut next = 400;
    for call in &calls {
        for ends in ["COMMIT", "ROLLBACK"] {
            for is_changed in [false, true] {
                next += 1;
                let sender = request(next);
                let what = format!("{call}, {ends}, {is_changed}");
                run(&pool, sender, "BEGIN").await;
                if is_changed {
                    pool.functions.are_changed();
                }
                let ran = tokio::time::timeout(Duration::from_secs(3), async {
                    run(&pool, sender, call).await;
                    assert_eq!(ask(&pool, sender, TENANT, &[]).await, "7", "{what}");
                    run(&pool, sender, ends).await;
                    let is = if ends == "COMMIT" { "7" } else { "" };
                    assert_eq!(ask(&pool, sender, TENANT, &[]).await, is, "{what} : after it");
                    is_over(&pool, sender).await;
                    for other in [SECOND, None] {
                        assert_eq!(ask(&pool, other, TENANT, &[]).await, "", "{what} : another one");
                    }
                });
                assert!(ran.await.is_ok(), "{what} : somebody waits");
            }
        }
    }
    database.clear().await;
}

/// Not every server which speaks like PostgreSQL has its catalog : the statements run all the same, each once. One which is not
/// reached is asked once for each statement.
#[tokio::test]
async fn on_a_server_which_says_nothing_of_its_functions_the_statements_run_all_the_same() {
    let Some(database) = Database::open("fn_less").await else { return };
    made(&database).await;
    let has_none = Some((&[["pg_get_functiondef", "pg_get_functionnot"]][..], Arc::new(AtomicBool::new(true))));
    let (through, trips) = counted(&database.server, has_none).await;
    let pool = Database::pool_of(&through, 1);
    let writes = database.text("INSERT INTO {}.here VALUES ('new') RETURNING name");
    assert_eq!(ask(&pool, FIRST, &writes, &[]).await, "new");
    let before = trips.load(Ordering::SeqCst);
    for round in 2..=4 {
        assert_eq!(ask(&pool, FIRST, &writes, &[]).await, "new");
        let count = database.text("SELECT count(*) FROM {}.here WHERE name = 'new'");
        assert_eq!(said(rows(&database.admin, &count, &[], true).await), round.to_string());
    }
    assert_eq!(trips.load(Ordering::SeqCst) - before, 3, "it is not asked again");

    let target = Target::parse(&database.server).expect("a connection string");
    let nowhere = Pools::new(Duration::from_secs(600));
    for (wrong, refused) in [
        (database.server.replacen(&format!(":{}", target.port), ":1", 1), "ECONNREFUSED"),
        (database.server.replacen(&target.password, "wrong", 2), "password authentication failed"),
    ] {
        let pool = nowhere.get(&wrong, "postgres", 1).expect("a connection string");
        for _ in 0..2 {
            let said = ask(&pool, FIRST, "SELECT 1", &[]).await;
            assert!(said.contains(refused) || refused != "ECONNREFUSED" && !said.starts_with("1"), "{said}");
        }
    }
    database.clear().await;
}

/// The bodies in languages which are not read here are looked over for the statements they send.
#[tokio::test]
async fn on_a_server_functions_in_other_languages_are_followed_by_their_words() {
    let Some(database) = Database::open("fn_other").await else { return };
    let languages = "SELECT coalesce(string_agg(name, ' '), '') FROM pg_available_extensions WHERE name IN ('plperl', 'plpython3u', 'pltcl')";
    let available = said(rows(&database.admin, languages, &[], true).await);
    let bodies = BTreeMap::from([
        ("plperl", "my $r = spi_exec_query(\"SET app.tenant = '7'\"); return '7';"),
        ("plpython3u", "plpy.execute(\"SET app.tenant = '7'\")\nreturn '7'"),
        ("pltcl", "spi_exec \"SET app.tenant = '7'\"; return 7"),
    ]);
    let pool = database.pool(2);
    for (at, language) in available.split_whitespace().enumerate() {
        database.run(&format!("CREATE EXTENSION IF NOT EXISTS {language}")).await;
        let body = bodies[language];
        database
            .run(&format!("CREATE FUNCTION {{}}.in_{language}() RETURNS text LANGUAGE {language} AS $$ {body} $$"))
            .await;
        pool.functions.are_changed();
        let sender = request(500 + at as u64);
        assert_eq!(ask(&pool, sender, &database.text(&format!("SELECT {{}}.in_{language}()")), &[]).await, "7");
        assert_eq!(ask(&pool, sender, TENANT, &[]).await, "7", "{language}");
        for other in [SECOND, None, SECOND, None] {
            assert_eq!(ask(&pool, other, TENANT, &[]).await, "", "{language}");
        }
        is_over(&pool, sender).await;
        assert_eq!(ask(&pool, None, TENANT, &[]).await, "", "{language}, once it is over");
    }
    database.clear().await;
}
