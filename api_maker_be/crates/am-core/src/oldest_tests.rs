use std::collections::BTreeSet;

use super::*;
use crate::code::Exchange;

fn at(server: &str, port: u16, since: i64) -> Registered {
    Registered { server: server.to_owned(), port, since }
}

fn picked(server: &str, count: usize) -> Option<(String, usize)> {
    Some((server.to_owned(), count))
}

#[test]
fn the_oldest_sandboxes_of_every_server_take_the_runs_in_turn() {
    let all = vec![at("b", 41_000, 300), at("a", 42_000, 100), at("b", 41_001, 200), at("c", 43_000, 400)];
    // `1` : the oldest one, at every turn ; its server runs the run among its own oldest one.
    for turn in 0..5 {
        assert_eq!(choose(all.clone(), 1, turn), picked("a", 1), "{turn}");
    }
    // `3` : the three oldest in turn ; the server which has two of them runs its runs among its two oldest.
    let turns: Vec<Option<(String, usize)>> = (0..3).map(|turn| choose(all.clone(), 3, turn)).collect();
    assert_eq!(turns, [picked("a", 1), picked("b", 2), picked("b", 2)]);
    // More than there are : the ones there are. `0` counts as one. Nothing anywhere : none.
    assert_eq!(choose(all.clone(), 10, 3), picked("c", 1));
    assert_eq!(choose(all, 0, 7), picked("a", 1));
    assert_eq!(choose(Vec::new(), 1, 0), None);
    // Started at the same moment : their servers, then their ports, tell them apart, the same way on every server.
    let same = vec![at("b", 1, 50), at("a", 2, 50), at("a", 1, 50)];
    assert_eq!(choose(same.clone(), 1, 0), picked("a", 1));
    let mut reversed = same;
    reversed.reverse();
    assert_eq!(choose(reversed.clone(), 2, 1), picked("a", 2));
    assert_eq!(choose(reversed, 3, 2), picked("b", 1));
}

#[test]
fn what_a_server_says_of_its_sandboxes_is_read_back() {
    let since = |millis: u64| UNIX_EPOCH + Duration::from_millis(millis);
    let taking = [
        am_sandbox::Taking { port: 41_000, since: since(1_765_400_000_000) },
        am_sandbox::Taking { port: 41_007, since: since(1_765_400_000_500) },
    ];
    let said = written(&taking);
    assert_eq!(said, "41000:1765400000000,41007:1765400000500");
    assert_eq!(read("b", &said), [at("b", 41_000, 1_765_400_000_000), at("b", 41_007, 1_765_400_000_500)]);
    // What is no sandbox is left out.
    assert_eq!(read("b", "x,41000:,:5,70000:5,41001:0,41002:-3, 41003 : 7 "), [at("b", 41_003, 7)]);
    assert!(read("b", "").is_empty());
    assert_eq!(written(&[]), "");
    assert_eq!(registry_key("s1"), "AM:important:sandboxes:s1");
    assert_eq!(channel_of("s1"), "AM:run-in-sandbox:s1");
}

#[test]
fn a_piece_of_code_handed_on_keeps_where_it_runs_and_its_file() {
    let piece = CodeToRun {
        code: am_sandbox::Code {
            api_category: "CUSTOM_APIS".to_owned(),
            code: "module.exports = async () => 1;".to_owned(),
            source_map: Some("{}".to_owned()),
            ..am_sandbox::Code::default()
        },
        native: Bson::Boolean(false),
        language: Some("typescript".to_owned()),
        runtime: Some("bun".to_owned()),
        separate: Some(doc! { "enableSeparateSandboxForThis": "reports" }),
    };
    let told = crate::agent::written_code(&piece);
    assert_eq!(read_code(&told), piece);
}

#[test]
fn a_request_with_files_is_known_by_them() {
    assert!(crate::files::carries_uploads(&doc! { "body": { "files": [{ "path": "/tmp/a" }] } }));
    assert!(crate::files::carries_uploads(&doc! { "body": { "files2": { "path": "/tmp/a" } } }));
    assert!(!crate::files::carries_uploads(&doc! { "body": { "files": [] } }));
    assert!(!crate::files::carries_uploads(&doc! { "body": { "files": "none" } }));
    assert!(!crate::files::carries_uploads(&doc! { "body": { "name": "files" } }));
    assert!(!crate::files::carries_uploads(&doc! { "body": "text" }));
    assert!(!crate::files::carries_uploads(&doc! {}));
}

/// A server alone runs the code here, as the request asks : it asks Redis nothing, and does not look at what it saw of
/// the other servers long ago.
#[tokio::test]
async fn a_server_alone_runs_the_oldest_sandboxes_here() {
    let (app, _root) = crate::testing::app().await;
    let account = am_sandbox::Account {
        id: "a".repeat(24),
        max: 1,
        environment: am_sandbox::Environment::plain(Arc::new(am_sandbox::Node)),
        among_oldest: Some(1),
        restart: None,
    };
    assert_eq!(place_of(&app, &account, 1).await, Where::Here(None));
    let other = Server { id: "other".to_owned(), process: "p".to_owned(), ..Server::default() };
    if let Some(long_ago) = Instant::now().checked_sub(servers::GONE_AFTER * 2) {
        *app.oldest.others.write() = (vec![other.clone()], Some(long_ago));
        assert!(others(&app).is_empty());
    }
    *app.oldest.others.write() = (vec![other], Some(Instant::now()));
    assert_eq!(others(&app).len(), 1);
    // Nobody listens for the answers : nothing is handed on.
    let handing = Handing {
        category: "CUSTOM_APIS",
        user: &doc! {},
        codes: &[],
        req: &doc! {},
        res: &doc! {},
        as_is: false,
        quiet: false,
        for_answers: None,
        made_of: None,
        for_request: None,
        timeout_ms: 1_000,
    };
    assert!(relay(&app, &Server::default(), 1, &handing).await.is_none());
}

// ─────────────────────────────── two servers, one Redis (`AM_TEST_REDIS`), sandboxes of this machine ───────────────

/// The code of the test : the process of the runner which ran it.
const PID: &str = "module.exports = async () => process.pid;";

/// Runs the code of the test on a server, for a request which asks for one of the `asked` oldest sandboxes (any
/// sandbox without), with the meta data : the process which ran it, and what `runBy` says (server, port, handed on).
async fn ran(app: &Arc<App>, user: &Document, asked: Option<&str>) -> (i64, Vec<(String, Option<i32>, bool)>) {
    ran_for(app, user, asked, PID, None).await
}

/// [`ran`] with code of its own, which runs for answers which are kept once they are made ([`Exchange::for_answers`]).
async fn ran_for(
    app: &Arc<App>,
    user: &Document,
    asked: Option<&str>,
    code: &str,
    for_answers: Option<&str>,
) -> (i64, Vec<(String, Option<i32>, bool)>) {
    ran_with(app, user, asked, code, (for_answers, None)).await
}

/// Runs code of its own as [`ran`] does, and gives what it left. `exchange` says what it runs for, not what it is asked.
async fn left_by(app: &Arc<App>, user: &Document, asked: Option<&str>, code: &str, exchange: Exchange) -> Exchange {
    let code = CodeToRun {
        code: am_sandbox::Code {
            api_category: "CUSTOM_APIS".to_owned(),
            code: code.to_owned(),
            ..am_sandbox::Code::default()
        },
        native: Bson::Boolean(false),
        runtime: Some("node".to_owned()),
        ..CodeToRun::default()
    };
    let mut headers = doc! { "x-am-meta": "true" };
    if let Some(asked) = asked {
        headers.insert(crate::consts::header::RUN_IN_SANDBOX, asked);
    }
    let mut exchange = Exchange {
        req: doc! { "body": {}, "params": {}, "query": {}, "headers": headers },
        res: doc! { "errors": [] },
        ..exchange
    };
    crate::code::run(app, "CUSTOM_APIS", user, std::slice::from_ref(&code), &mut exchange, 60_000)
        .await
        .unwrap_or_else(|thrown| panic!("the code did not run : {thrown:?}"));
    exchange
}

/// [`ran_for`] with the place where the tables are noted whose rows the code reads ([`Exchange::made_of`]).
async fn ran_with(
    app: &Arc<App>,
    user: &Document,
    asked: Option<&str>,
    code: &str,
    (for_answers, made_of): (Option<&str>, Option<&Arc<MadeOf>>),
) -> (i64, Vec<(String, Option<i32>, bool)>) {
    let made_for =
        Exchange { for_answers: for_answers.map(Arc::from), made_of: made_of.cloned(), ..Exchange::default() };
    let exchange = left_by(app, user, asked, code, made_for).await;
    let process = exchange.res.get("output").and_then(as_number).expect("the process of the runner");
    let ran_by = exchange
        .res
        .get_array("runBy")
        .map(|list| {
            list.iter()
                .filter_map(Bson::as_document)
                .map(|by| {
                    (
                        by.get_str("serverId").unwrap_or_default().to_owned(),
                        by.get_i32("port").ok(),
                        by.get_bool("publishToRedis").unwrap_or_default(),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    #[expect(clippy::cast_possible_truncation, reason = "the id of a process")]
    let process = process as i64;
    (process, ran_by)
}

/// Waits until a server sees the others, as they are now, and listens on its channel.
async fn until_seen(app: &App, others_there: &[&Arc<App>]) {
    let waited = Instant::now();
    loop {
        look(app).await;
        let seen = others(app);
        let all = others_there.iter().all(|other| {
            seen.iter().any(|server| server.id == other.server.id && server.process == other.server.process)
        });
        if all && app.oldest.listening.load(Ordering::Acquire) {
            return;
        }
        assert!(waited.elapsed() < Duration::from_secs(20), "{} never saw the others", app.server.id);
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// Two servers of one installation (one store, one Redis : `AM_TEST_REDIS`), whose sandboxes are processes of this
/// machine (`AM_SANDBOX_HOST=local`) : every request which asks for the oldest sandbox (`x-am-run-in-sandbox: 1`)
/// meets the same runner, on the server which started it first, whichever server the request arrives at ; `2` spreads
/// the runs over the two oldest sandboxes of the installation, one on each server. A server which does not take what
/// it is handed has it taken back : the run runs where it arrived. Nothing is done without Redis or Node.js.
///
/// ```sh
/// AM_TEST_REDIS=127.0.0.1:6391 cargo test -p am-core --lib oldest
/// ```
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn every_run_which_asks_for_the_oldest_sandbox_meets_it_on_whichever_server_it_arrives() {
    let Ok(redis) = std::env::var("AM_TEST_REDIS") else { return };
    if !crate::testing::has_node() {
        return;
    }
    let (host, port) = redis.split_once(':').expect("host:port");
    let nodes = format!(r#"{{nodes: [{{port: {port}, host: "{host}", pass: ""}}]}}"#);
    let unique = uuid::Uuid::new_v4().simple().to_string();
    let ids = ["first", "second", "silent"].map(|name| format!("oldest-{name}-{unique}"));
    let (first, _first_root) = crate::testing::app_on_store_with(
        "oldest_sandboxes",
        &[
            ("am__redisInternal", nodes.as_str()),
            ("am__redisExternal", nodes.as_str()),
            ("uniqueServerId", ids[0].as_str()),
            ("AM_SANDBOX_HOST", "local"),
            ("am__port", "47961"),
        ],
    )
    .await
    .expect("a store");
    let (second, _second_root) =
        crate::testing::another_server(&first, &[("uniqueServerId", ids[1].as_str()), ("am__port", "47962")]).await;
    let user_id = bson::oid::ObjectId::new();
    let user = doc! {
        "_id": user_id, "name": "oldest", "apiPath": "oldest", "userType": "ADMIN", "active": true,
        "settings": { "sandbox": { "sandboxCount": 1 } },
    };
    first.meta.database().collection::<Document>(collection::USERS).insert_one(&user).await.expect("the account");
    first.meta.cache().invalidate(collection::USERS);
    let account =
        crate::sandbox_env::account_of(&first, &user, None, am_sandbox::Family::JavaScript, Some("node"), None)
            .expect("the account");
    let pool = account.pool_key();
    for app in [&first, &second] {
        servers::start(app);
        super::start(app);
    }
    until_seen(&first, &[&second]).await;
    until_seen(&second, &[&first]).await;

    // The first server starts the oldest sandbox : its run asks for one, and there is none anywhere yet.
    let (oldest, said) = ran(&first, &user, Some("1")).await;
    let oldest_port = said.first().and_then(|(_, port, _)| *port).expect("a sandbox of the first server");
    // The other servers hear of it at once, not at the next beat.
    let waited = Instant::now();
    while crate::kv::field(&second, &registry_key(&first.server.id), &pool).await.is_none_or(|said| said.is_empty()) {
        assert!(waited.elapsed() < Duration::from_secs(15), "the first server never said its sandbox");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    // Every run of the second server which asks for the oldest sandbox meets it, on the first server : the one which
    // ran it says so, then the one which handed it on. The second server starts no sandbox for them.
    let handed =
        [(first.server.id.clone(), Some(oldest_port), false), (second.server.id.clone(), Some(oldest_port), true)];
    for _ in 0..5 {
        let (process, said) = ran(&second, &user, Some("1")).await;
        assert_eq!((process, &said[..]), (oldest, &handed[..]));
    }
    // Handed on, code runs for the answers it ran for where it arrived : what it drops is dropped by them.
    let report = bson::oid::ObjectId::new();
    let custom_api = doc! { "_id": report, "user": user_id, "active": true, "name": "report", "enableCaching": true };
    first.meta.database().collection::<Document>(collection::CUSTOM_APIS).insert_one(custom_api).await.expect("stored");
    first.meta.cache().invalidate(collection::CUSTOM_APIS);
    let drops =
        "module.exports = async (g) => { await g.sys.cache.resetCacheCustomApis('report'); return process.pid; };";
    let of_report = format!("AM:temp:user:{}:custom-api:{}", user_id.to_hex(), report.to_hex());
    for (ids, wanted) in [(Some("mine"), true), (Some("other"), false), (None, false)] {
        let key = format!("{of_report}:mine");
        let crate::cache::Looked::Nothing(making) = second.answers.look_up(key.clone(), false).await else {
            panic!("nothing is kept yet");
        };
        // (As who runs code for an answer says : `cache::for_answers`.)
        if ids == Some("mine") {
            making.has_code();
        }
        assert_eq!(ran_for(&second, &user, Some("1"), drops, ids).await.0, oldest);
        let answer = crate::cache::Kept { body: "[]".to_owned(), status: Some(200), ..crate::cache::Kept::default() };
        second.answers.put(&making, &answer).await;
        let found = second.answers.look_up(key, false).await;
        assert_eq!(matches!(found, crate::cache::Looked::Kept(_)), wanted, "{ids:?}");
        first.answers.remove(&format!("{of_report}:*")).await;
    }
    // The tables it reads for them there are noted here. (The database is not there : the table was noted before it was asked.)
    first.answers.every_write_tells();
    let away = doc! {
        "user": user_id, "active": true, "name": "away", "type": "MONGO_DB",
        "connectionStringForTesting": "mongodb://127.0.0.1:1/?serverSelectionTimeoutMS=50",
    };
    first.meta.database().collection::<Document>(collection::INSTANCES).insert_one(away).await.expect("stored");
    first.meta.cache().invalidate(collection::INSTANCES);
    let reads = "module.exports = async (g) => { try { await g.sys.db.gen.getAllGen({ instance: 'away', database: 'far', collection: 'notes' }); } catch { } return process.pid; };";
    for (code, fields) in [(PID, 0), (reads, 1)] {
        let made_of = MadeOf::for_another(Some(&bson::bson!([]))).expect("a list");
        assert_eq!(ran_with(&second, &user, Some("1"), code, (None, Some(&made_of))).await.0, oldest);
        let noted = made_of.noted();
        assert_eq!(noted.as_array().map(Vec::len), Some(fields), "{noted}");
        assert_eq!(noted.to_string().contains("far:notes"), fields == 1, "{noted}");
    }
    // What it sends a database there is sent for the request it runs for here : it goes on where earlier code of the request
    // went. (Any MySQL has this database. The connection string names none.)
    if let Ok(server) = std::env::var("AM_TEST_MYSQL") {
        let instance = doc! {
            "user": user_id, "active": true, "name": "sql", "type": "MYSQL_DB", "connectionStringForTesting": server,
        };
        first.meta.database().collection::<Document>(collection::INSTANCES).insert_one(instance).await.expect("stored");
        first.meta.cache().invalidate(collection::INSTANCES);
        let runs = async |number: u64, statement: &str| {
            let code = format!(
                "module.exports = async (g) => {{ const rows = await g.sys.system.executeQuery({{ instance: 'sql', database: '', query: '{statement}' }}); return {{ pid: process.pid, rows }}; }};"
            );
            let of_request = Exchange { for_request: Some(number), ..Exchange::default() };
            let left = left_by(&second, &user, Some("1"), &code, of_request).await;
            let output = left.res.get_document("output").expect("what it returned").clone();
            assert_eq!(output.get("pid").and_then(as_number), i32::try_from(oldest).ok().map(f64::from));
            output.get_array("rows").ok().and_then(|rows| rows.first().cloned())
        };
        let (one, other) = (u64::MAX - 9_000_001, u64::MAX - 9_000_002);
        runs(one, "USE information_schema").await;
        for _ in 0..2 {
            for (number, database) in [(one, Bson::from("information_schema")), (other, Bson::Null)] {
                let said = runs(number, "SELECT DATABASE() AS name").await;
                assert_eq!(said, Some(Bson::Document(doc! { "name": database })));
            }
        }
    }
    assert!(second.sandboxes.taking_runs().is_empty(), "the second server started no sandbox");
    // On the first server they run where they arrive, in the same runner.
    let here =
        [(first.server.id.clone(), Some(oldest_port), false), (first.server.id.clone(), Some(oldest_port), true)];
    for _ in 0..3 {
        let (process, said) = ran(&first, &user, Some("1")).await;
        assert_eq!((process, &said[..]), (oldest, &here[..]));
    }

    // A run which asks for no sandbox runs where it arrives : the second server starts one of its own.
    let (own, said) = ran(&second, &user, None).await;
    assert_ne!(own, oldest);
    assert_eq!(said.len(), 1, "{said:?}");
    assert_eq!(said[0].0, second.server.id);
    assert!(said[0].1.is_some_and(|port| port != oldest_port), "a sandbox of the second server : {said:?}");
    say(&second).await;
    // It is the newer one : the runs which ask for the oldest still meet the one of the first server.
    for _ in 0..3 {
        assert_eq!(ran(&second, &user, Some("1")).await.0, oldest);
        assert_eq!(ran(&first, &user, Some("1")).await.0, oldest);
    }
    // `2` : the two oldest of the installation, one on each server, take the runs in turn, from either server.
    for app in [&first, &second] {
        let mut met = BTreeSet::new();
        for _ in 0..8 {
            met.insert(ran(app, &user, Some("2")).await.0);
        }
        assert_eq!(met, BTreeSet::from([oldest, own]), "{}", app.server.id);
    }

    // A third server says it has an older sandbox of the account, and hears its channel, but takes nothing : the run is
    // taken back after a while and runs where it arrived, among the oldest of that server.
    let (silent, _silent_root) =
        crate::testing::another_server(&first, &[("uniqueServerId", ids[2].as_str()), ("am__port", "47963")]).await;
    servers::start(&silent);
    let mut connection = silent.events.connection().await.expect("Redis");
    let _: i64 = redis::cmd("HSET")
        .arg(registry_key(&silent.server.id))
        .arg("process")
        .arg(&silent.server.process)
        .arg(&pool)
        .arg("41999:1")
        .query_async(&mut connection)
        .await
        .expect("written");
    let client = redis::Client::open(format!("redis://{redis}/")).expect("a client");
    let mut deaf = client.get_async_pubsub().await.expect("a subscription");
    deaf.subscribe(channel_of(&silent.server.id)).await.expect("subscribed");
    until_seen(&second, &[&first, &silent]).await;
    let started = Instant::now();
    assert_eq!(ran(&second, &user, Some("1")).await.0, own);
    assert!(started.elapsed() >= TAKE_PATIENCE, "{:?}", started.elapsed());
    // Nobody hears its channel any more : nothing is handed, the run runs here at once.
    drop(deaf);
    tokio::time::sleep(Duration::from_millis(300)).await;
    let started = Instant::now();
    assert_eq!(ran(&second, &user, Some("1")).await.0, own);
    assert!(started.elapsed() < TAKE_PATIENCE, "{:?}", started.elapsed());

    for app in [&first, &second, &silent] {
        servers::leave(app).await;
    }
    let _: redis::RedisResult<i64> = redis::cmd("DEL")
        .arg(registry_key(&first.server.id))
        .arg(registry_key(&second.server.id))
        .arg(registry_key(&silent.server.id))
        .query_async(&mut connection)
        .await;
    first.sandboxes.shutdown().await;
    second.sandboxes.shutdown().await;
    crate::testing::drop_database(&first).await;
    for port in [47961, 47962, 47963] {
        for folder in [format!("sandboxes-{port}"), format!("server-{port}")] {
            let _ = std::fs::remove_dir_all(std::env::temp_dir().join("api-maker").join(folder));
        }
    }
}
