//! The settings a statement somebody wrote leaves on its connection ([`super::super::pg_settings`]), on a server :
//! `AM_TEST_POSTGRESQL` (a scratch one), else the tests do nothing. Each test makes a schema and a role of its own, both with
//! its name, and removes them.

use tokio::net::{TcpListener, TcpStream};

use super::*;

/// Two requests.
pub(super) const FIRST: Option<Sender> = Some(Sender { request: 1, caller: None });
pub(super) const SECOND: Option<Sender> = Some(Sender { request: 2, caller: None });

const PATH: &str = "SELECT current_schema()";
const USER: &str = "SELECT current_user";
pub(super) const TENANT: &str = "SELECT current_setting('app.tenant', true)";
/// The process of the server a statement runs in : one for each connection.
pub(super) const PROCESS: &str = "SELECT pg_backend_pid()";

pub(super) struct Database {
    /// One which nobody of the test sets anything on.
    pub(super) admin: Arc<Pool>,
    pub(super) server: String,
    /// The schema, and the role.
    pub(super) name: String,
    /// Whether the login may do anything.
    is_superuser: bool,
}

impl Database {
    pub(super) async fn open(test: &str) -> Option<Self> {
        let server = std::env::var("AM_TEST_POSTGRESQL").ok()?;
        let name = format!("am_left_{test}_{}", std::process::id());
        let admin = Self::pool_of(&server, 1);
        let is_superuser = said(rows(&admin, "SELECT current_setting('is_superuser')", &[], true).await) == "on";
        let database = Self { admin, server, name, is_superuser };
        database.clear().await;
        for statement in [
            "CREATE SCHEMA {}",
            "CREATE ROLE {}",
            "GRANT {} TO CURRENT_USER",
            "GRANT USAGE ON SCHEMA {} TO {}",
            "CREATE TABLE {}.here (name text)",
            "INSERT INTO {}.here VALUES ('two')",
        ] {
            database.run(statement).await;
        }
        Some(database)
    }

    pub(super) fn pool_of(server: &str, connections: usize) -> Arc<Pool> {
        Pools::new(Duration::from_secs(600)).get(server, "postgres", connections).expect("a connection string")
    }

    pub(super) fn pool(&self, connections: usize) -> Arc<Pool> {
        Self::pool_of(&self.server, connections)
    }

    /// A text with the name of the schema and the role in the place of each `{}`.
    pub(super) fn text(&self, text: &str) -> String {
        text.replace("{}", &self.name)
    }

    pub(super) async fn run(&self, statement: &str) {
        let statement = self.text(statement);
        let ran = rows(&self.admin, &statement, &[], false).await;
        ran.unwrap_or_else(|thrown| panic!("{statement} : {thrown:?}"));
    }

    pub(super) async fn clear(&self) {
        self.run("DROP SCHEMA IF EXISTS {} CASCADE").await;
        self.run("DROP ROLE IF EXISTS {}").await;
    }
}

/// The first value a statement gives, else the message of the error.
pub(super) fn said(ran: Outcome<Rows>) -> String {
    match ran {
        Ok(rows) => rows.rows.into_iter().next().and_then(|row| row.into_iter().next()).flatten().unwrap_or_default(),
        Err(Thrown::Exception(exception)) => format!("refused : {}", exception.message),
        Err(other) => panic!("{other:?}"),
    }
}

fn of(sender: Option<Sender>) -> Theirs<'static> {
    Theirs { inside: Inside { sender, made_of: None }, sender, ..Theirs::default() }
}

/// Runs a statement `sender` wrote.
pub(super) async fn ask(pool: &Arc<Pool>, sender: Option<Sender>, sql: &str, values: &[Bson]) -> String {
    let inside = Inside { sender, made_of: None };
    let is_read = reads_only(&Bson::String(sql.to_owned()));
    said(rows_of_a_text(Arc::clone(pool), inside, None, (sql, values), is_read).await)
}

/// The same for one which is not refused.
pub(super) async fn run(pool: &Arc<Pool>, sender: Option<Sender>, sql: &str) {
    let said = ask(pool, sender, sql, &[]).await;
    assert!(!said.starts_with("refused"), "{sql} : {said}");
}

/// The same as the role of a caller.
pub(super) async fn ask_as(pool: &Arc<Pool>, sender: Option<Sender>, role: &str, sql: &str) -> String {
    let caller = Caller { role: role.to_owned(), claims: "{}".to_owned() };
    let inside = Inside { sender, made_of: None };
    said(rows_of_a_text(Arc::clone(pool), inside, Some(&caller), (sql, &[]), false).await)
}

/// What API Maker answers with a statement it makes for `sender`, and with one of its own.
pub(super) async fn made_for(pool: &Arc<Pool>, sender: Option<Sender>, sql: &str) -> String {
    said(rows_of_values(pool, sql, &[], true, of(sender)).await)
}

/// A role a request takes is the one of its own statements. Nobody else runs with its rights, nor does API Maker.
#[tokio::test]
async fn on_a_server_the_role_a_statement_took_is_nobody_elses() {
    let Some(database) = Database::open("role").await else { return };
    let pool = database.pool(1);
    let own = ask(&pool, SECOND, USER, &[]).await;
    let process = ask(&pool, SECOND, PROCESS, &[]).await;
    for takes in ["SET ROLE {}", "SELECT set_config('role', '{}', false)", "SET SESSION AUTHORIZATION {}"] {
        if takes.contains("AUTHORIZATION") && !database.is_superuser {
            continue;
        }
        run(&pool, FIRST, &database.text(takes)).await;
        assert_eq!(ask(&pool, FIRST, USER, &[]).await, database.name, "{takes}");
        assert_eq!(ask(&pool, SECOND, USER, &[]).await, own, "{takes}");
        assert_eq!(ask(&pool, FIRST, USER, &[]).await, database.name, "{takes}, afterwards");
        assert_eq!(made_for(&pool, FIRST, USER).await, database.name, "{takes}, made for it");
        assert_eq!(ask(&pool, None, USER, &[]).await, own, "{takes}, nobody");
        assert_eq!(said(rows(&pool, USER, &[], true).await), own, "{takes}, API Maker");
        run(&pool, FIRST, "RESET SESSION AUTHORIZATION; RESET ROLE").await;
        assert_eq!(ask(&pool, FIRST, USER, &[]).await, own, "{takes}, given back");
    }
    assert_eq!(ask(&pool, SECOND, PROCESS, &[]).await, process, "on the same connection");
    database.clear().await;
}

/// What the policies of the tables ask for (`current_setting('app.tenant')`) is the one of its request, with its other settings,
/// however it was set.
#[tokio::test]
async fn on_a_server_the_settings_of_a_request_are_nobody_elses() {
    let Some(database) = Database::open("tenant").await else { return };
    let pool = database.pool(1);
    let text = |text: &str| Bson::String(text.to_owned());
    let sets: [(&str, Vec<Bson>); 5] = [
        ("SET app.tenant = '7'", vec![]),
        ("SELECT set_config('app.tenant', '7', false)", vec![]),
        ("SELECT set_config('app.tenant', $1, false)", vec![text("7")]),
        ("SELECT set_config($1, $2, false)", vec![text("app.tenant"), text("7")]),
        ("DO $$ BEGIN PERFORM set_config('app.tenant', '7', false); END $$", vec![]),
    ];
    for (at, (sql, values)) in sets.iter().enumerate() {
        let request = Some(Sender { request: 10 + at as u64, caller: None });
        ask(&pool, request, sql, values).await;
        run(&pool, request, &database.text("SET search_path TO {}")).await;
        for round in 0..2 {
            assert_eq!(ask(&pool, request, TENANT, &[]).await, "7", "{sql}, {round}");
            assert_eq!(ask(&pool, request, PATH, &[]).await, database.name, "{sql}, {round}");
            assert_eq!(made_for(&pool, request, TENANT).await, "7", "{sql}, {round} : made for it");
            for other in [SECOND, None] {
                assert_eq!(ask(&pool, other, TENANT, &[]).await, "", "{sql}, {round} : another one");
                assert_eq!(ask(&pool, other, PATH, &[]).await, "public", "{sql}, {round} : another one");
            }
        }
        // One of them, or all, are given back by the request itself.
        run(&pool, request, "RESET app.tenant").await;
        ask(&pool, SECOND, "SELECT 1", &[]).await;
        assert_eq!(ask(&pool, request, TENANT, &[]).await, "", "{sql}, one given back");
        assert_eq!(ask(&pool, request, PATH, &[]).await, database.name, "{sql}, one given back");
        for all in ["RESET ALL", "DISCARD ALL"] {
            run(&pool, request, &database.text("SET search_path TO {}")).await;
            run(&pool, request, all).await;
            ask(&pool, SECOND, "SELECT 1", &[]).await;
            assert_eq!(ask(&pool, request, PATH, &[]).await, "public", "{sql}, {all}");
        }
    }
    // What holds as long as a transaction is left to nobody.
    for sql in ["SELECT set_config('app.tenant', '8', true)", "BEGIN; SET LOCAL app.tenant = '8'; COMMIT"] {
        run(&pool, FIRST, sql).await;
        assert_eq!(ask(&pool, FIRST, TENANT, &[]).await, "", "{sql}");
    }
    database.clear().await;
}

/// The statements of a request which run at the same time have its settings on every connection, others have none of them.
#[tokio::test]
async fn on_a_server_the_settings_of_a_request_are_on_every_connection_it_gets() {
    let Some(database) = Database::open("each").await else { return };
    let pool = database.pool(4);
    let settings = "SELECT current_schema() || ' ' || current_user || ' ' || pg_backend_pid() FROM pg_sleep(0.02)";
    let own = ask(&pool, SECOND, USER, &[]).await;
    run(&pool, FIRST, &database.text("SET search_path TO {}; SET ROLE {}")).await;
    let all = (0..40).map(|at| {
        let (pool, sender) = (&pool, if at % 2 == 0 { FIRST } else { SECOND });
        async move { (at % 2 == 0, ask(pool, sender, settings, &[]).await) }
    });
    let mut processes = BTreeSet::new();
    for (is_first, said) in futures_util::future::join_all(all).await {
        let (settings, process) = said.rsplit_once(' ').expect("a process");
        let expected = if is_first { database.text("{} {}") } else { format!("public {own}") };
        assert_eq!(settings, expected);
        processes.insert(process.to_owned());
    }
    assert_eq!(processes.len(), 4, "{processes:?}");
    database.clear().await;
}

/// A text which fails takes nothing with it.
#[tokio::test]
async fn on_a_server_a_text_which_fails_leaves_what_was_there() {
    let Some(database) = Database::open("fails").await else { return };
    let pool = database.pool(1);
    let goes = database.text("SET search_path TO {}");
    let fails = |goes: &str| format!("{goes}; SELECT 1 / 0");
    assert_eq!(ask(&pool, FIRST, &fails(&goes), &[]).await, "refused : division by zero");
    assert_eq!(ask(&pool, FIRST, PATH, &[]).await, "public");
    ask(&pool, FIRST, &goes, &[]).await;
    assert_eq!(ask(&pool, FIRST, &fails("SET search_path TO public"), &[]).await, "refused : division by zero");
    assert_eq!(ask(&pool, FIRST, PATH, &[]).await, database.name);
    assert_eq!(ask(&pool, SECOND, PATH, &[]).await, "public");
    // It fails after a part of it stayed.
    ask(&pool, SECOND, &fails(&format!("{goes}; COMMIT")), &[]).await;
    assert_eq!(ask(&pool, SECOND, PATH, &[]).await, database.name);
    assert_eq!(ask(&pool, None, PATH, &[]).await, "public");
    database.clear().await;
}

/// A request can leave a transaction open, and end it with a later statement : what was set in it goes when it is undone, and
/// what was set before comes back. Nobody else gets either.
#[tokio::test]
async fn on_a_server_the_end_of_a_transaction_brings_nobody_the_settings_of_somebody_else() {
    let Some(database) = Database::open("open").await else { return };
    let goes = database.text("SET search_path TO {}");
    let takes = database.text("SET ROLE {}");
    for (sets, asks, own, end) in [
        (&goes, PATH, "public", "ROLLBACK"),
        (&goes, PATH, "public", "COMMIT"),
        (&takes, USER, "", "ROLLBACK"),
        (&takes, USER, "", "COMMIT"),
    ] {
        let what = format!("{sets}, {end}");
        let pool = database.pool(2);
        let own = if own.is_empty() { ask(&pool, None, asks, &[]).await } else { own.to_owned() };
        // Nobody else is in the transaction, nor can they end it.
        for ends in [None, SECOND, FIRST] {
            run(&pool, FIRST, sets).await;
            run(&pool, FIRST, "BEGIN").await;
            run(&pool, FIRST, "RESET ALL; RESET ROLE").await;
            assert_eq!(ask(&pool, SECOND, asks, &[]).await, own, "{what}, {ends:?}");
            assert_eq!(ask(&pool, None, asks, &[]).await, own, "{what}, {ends:?}");
            run(&pool, ends, end).await;
            let is = if ends == FIRST && end == "ROLLBACK" { database.name.as_str() } else { own.as_str() };
            assert_eq!(ask(&pool, FIRST, asks, &[]).await, is, "{what}, {ends:?} : whoever opened it");
            run(&pool, FIRST, end).await;
            for other in [SECOND, None, SECOND] {
                assert_eq!(ask(&pool, other, asks, &[]).await, own, "{what}, {ends:?} : afterwards");
            }
        }
        // Whoever left it finds everything as they left it.
        let third = Some(Sender { request: 3, caller: None });
        run(&pool, third, "BEGIN").await;
        run(&pool, third, sets).await;
        assert_eq!(ask(&pool, third, asks, &[]).await, database.name, "{what}");
        run(&pool, third, end).await;
        let is = if end == "COMMIT" { database.name.as_str() } else { own.as_str() };
        assert_eq!(ask(&pool, third, asks, &[]).await, is, "{what}");
        assert_eq!(ask(&pool, SECOND, asks, &[]).await, own, "{what}");
    }
    // One which failed refuses everything to whoever opened it until they end it, and nothing to others.
    let refused = "refused : current transaction is aborted, commands ignored until end of transaction block";
    let pool = database.pool(2);
    run(&pool, FIRST, &format!("{goes}; COMMIT; BEGIN")).await;
    assert_eq!(ask(&pool, FIRST, "SELECT 1 / 0", &[]).await, "refused : division by zero");
    assert_eq!(ask(&pool, SECOND, PATH, &[]).await, "public");
    assert_eq!(ask(&pool, FIRST, PATH, &[]).await, refused);
    run(&pool, FIRST, "ROLLBACK").await;
    assert_eq!(ask(&pool, FIRST, PATH, &[]).await, database.name);
    assert_eq!(ask(&pool, FIRST, &format!("{takes}; BEGIN; SELECT 1 / 0"), &[]).await, "refused : division by zero");
    assert_eq!(ask(&pool, SECOND, PATH, &[]).await, "public");
    assert_eq!(ask(&pool, FIRST, USER, &[]).await, refused);
    run(&pool, FIRST, "ROLLBACK").await;
    assert_eq!(ask(&pool, FIRST, PATH, &[]).await, database.name);
    // Also once the server is known to give settings back, which goes with the next statement then : one which writes is sent
    // once only.
    run(&pool, FIRST, &goes).await;
    assert_eq!(ask(&pool, SECOND, PATH, &[]).await, "public");
    run(&pool, FIRST, &format!("{goes}; COMMIT; BEGIN")).await;
    assert_eq!(ask(&pool, FIRST, "SELECT 1 / 0", &[]).await, "refused : division by zero");
    run(&pool, SECOND, &database.text("CREATE TABLE {}.made (name text)")).await;
    database.clear().await;
}

/// The server can refuse to say a setting (one which only a superuser may see, to the role a superuser took). The request which
/// left it goes on where it is, and is told when it can not have the same settings elsewhere : it would run with other rights.
#[tokio::test]
async fn on_a_server_settings_which_are_not_said_are_nobody_elses() {
    let Some(database) = Database::open("unsaid").await else { return };
    if database.is_superuser {
        let pool = database.pool(2);
        let own = ask(&pool, SECOND, USER, &[]).await;
        run(&pool, FIRST, &database.text("SET dynamic_library_path = '$libdir'; SET ROLE {}")).await;
        assert_eq!(ask(&pool, FIRST, USER, &[]).await, database.name);
        let user = "SELECT current_user::text FROM pg_sleep(0.05)";
        let (one, two) = tokio::join!(ask(&pool, FIRST, user, &[]), ask(&pool, FIRST, user, &[]));
        let mut both = [one, two];
        both.sort();
        assert_eq!(both[0], database.name);
        assert!(both[1].starts_with("refused : The settings an earlier statement"), "{both:?}");
        for sender in [SECOND, None] {
            assert_eq!(ask(&pool, sender, user, &[]).await, own);
        }
    }
    database.clear().await;
}

/// A connection can be lost while it waits, and a role can be dropped which a request took.
#[tokio::test]
async fn on_a_server_the_settings_of_a_request_outlive_its_connection() {
    let Some(database) = Database::open("outlive").await else { return };
    let pool = database.pool(1);
    run(&pool, FIRST, &database.text("SET search_path TO {}; SET ROLE {}")).await;
    let lose = async |sender| {
        let process = ask(&pool, sender, PROCESS, &[]).await;
        database.run(&format!("SELECT pg_terminate_backend({process})")).await;
        let is_there = format!("SELECT count(*) FROM pg_stat_activity WHERE pid = {process}");
        while said(rows(&database.admin, &is_there, &[], true).await) != "0" {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    lose(FIRST).await;
    assert_eq!(ask(&pool, FIRST, PATH, &[]).await, database.name);
    lose(FIRST).await;
    assert_eq!(made_for(&pool, FIRST, PATH).await, database.name);
    lose(FIRST).await;
    assert_eq!(streamed(&pool, FIRST, PATH).await, database.name);
    lose(FIRST).await;
    assert_eq!(ask(&pool, SECOND, PATH, &[]).await, "public");

    let process = ask(&pool, SECOND, PROCESS, &[]).await;
    for statement in ["DROP SCHEMA {} CASCADE", "DROP OWNED BY {}", "DROP ROLE {}"] {
        database.run(statement).await;
    }
    for _ in 0..3 {
        let refused = ask(&pool, FIRST, PATH, &[]).await;
        assert_eq!(refused, format!("refused : role \"{}\" does not exist", database.name));
        assert_eq!(ask(&pool, SECOND, PROCESS, &[]).await, process, "nobody lost a connection for it");
    }
    database.clear().await;
}

/// The same for the statements which run as the role of their caller (row level security) : what one of them sets is kept for
/// its sender, and is nobody else's.
#[tokio::test]
async fn on_a_server_what_a_caller_with_a_role_sets_is_nobody_elses() {
    let Some(database) = Database::open("caller").await else { return };
    let pool = database.pool(1);
    let own = ask(&pool, SECOND, USER, &[]).await;
    let role = database.name.as_str();
    // (Not the schema this leads to : the one with the name of the role is the first a plain server looks in.)
    let path = "SELECT current_setting('search_path')";
    let at_first = ask_as(&pool, SECOND, role, path).await;
    assert_ne!(at_first, database.name);
    assert_eq!(ask_as(&pool, FIRST, role, &database.text("SET search_path TO {}")).await, "");
    for round in 0..2 {
        assert_eq!(ask_as(&pool, FIRST, role, path).await, database.name, "{round}");
        assert_eq!(ask_as(&pool, FIRST, role, USER).await, database.name, "{round}");
        for sender in [SECOND, None] {
            assert_eq!(ask_as(&pool, sender, role, path).await, at_first, "{round}, {sender:?}");
            assert_eq!(ask(&pool, sender, USER, &[]).await, own, "{round}, {sender:?}");
        }
    }
    // One who takes another role for longer than their transaction.
    assert_eq!(ask_as(&pool, SECOND, role, &database.text("SET SESSION ROLE {}")).await, "");
    assert_eq!(said(rows(&pool, USER, &[], true).await), own);
    assert_eq!(ask(&pool, FIRST, USER, &[]).await, own);
    assert_eq!(ask_as(&pool, SECOND, role, "SELECT 1 / 0").await, "refused : division by zero");
    assert_eq!(ask_as(&pool, FIRST, role, path).await, database.name);
    database.clear().await;
}

/// Whatever way API Maker sends a statement of its own, it runs with the settings a connection begins with. The statements a
/// connection keeps prepared are still there.
#[tokio::test]
async fn on_a_server_the_statements_of_api_maker_run_with_none_of_the_settings() {
    let Some(database) = Database::open("own").await else { return };
    let pool = database.pool(1);
    let process = ask(&pool, None, PROCESS, &[]).await;
    let leaves = async || {
        run(&pool, FIRST, &database.text("SET search_path TO {}; SET statement_timeout = '1min'")).await;
    };
    let prepared = async || {
        let mut transaction = Transaction::open(Arc::clone(&pool), "BEGIN").await.expect("a connection");
        transaction.prepare_statements(true);
        let found = transaction.run(&[(PATH, &[])], true).await.expect("a schema");
        said(Ok(found.into_iter().next().unwrap_or_default()))
    };
    assert_eq!(prepared().await, "public");
    leaves().await;
    assert_eq!(prepared().await, "public");
    let kept =
        "SELECT count(*) FROM pg_prepared_statements WHERE NOT from_sql AND statement = 'SELECT current_schema()'";
    leaves().await;
    assert_eq!(said(rows(&pool, kept, &[], true).await), "1");
    leaves().await;
    // Its types are asked for first.
    let typed = "SELECT current_schema() || ($1::jsonb ->> 'a')";
    let value = [Bson::Document(doc! { "a": 1 })];
    for (sender, expected) in [(None, "public1".to_owned()), (FIRST, database.text("{}1"))] {
        let found = rows_of_values(&pool, typed, &value, true, of(sender)).await;
        assert_eq!(said(found), expected);
    }
    leaves().await;
    let steps = vec![("SELECT 1".to_owned(), Vec::new()), (PATH.to_owned(), Vec::new())];
    assert_eq!(said(on_one_connection(&pool, steps).await.map(|mut found| found.swap_remove(1))), "public");
    leaves().await;
    assert_eq!(streamed(&pool, None, PATH).await, "public");
    assert_eq!(streamed(&pool, FIRST, PATH).await, database.name);
    assert_eq!(ask(&pool, FIRST, PATH, &[]).await, database.name);
    assert_eq!(ask(&pool, None, PROCESS, &[]).await, process, "on the same connection");
    database.clear().await;
}

/// The first value of the rows of a statement made for `sender` which come as they arrive.
pub(super) async fn streamed(pool: &Arc<Pool>, sender: Option<Sender>, sql: &str) -> String {
    let made = stream(Arc::clone(pool), sql.to_owned(), Vec::new(), None, of(sender), (local_to_utc, None)).await;
    let Arriving::Values(mut bunches) = made.expect("a connection") else { panic!("nobody asked for them written") };
    let rows = bunches.next().await.expect("rows");
    // (Its connection is back once the last bunch was read.)
    while !bunches.next().await.expect("the end").is_empty() {}
    match rows.first() {
        Some(Bson::Document(row)) => row.values().next().and_then(Bson::as_str).unwrap_or_default().to_owned(),
        other => panic!("{other:?}"),
    }
}

/// A server between the clients and the one of the tests. It counts the round trips of a connection : the times a client sends
/// after the server answered. `others` : once that is so, it puts texts in the place of other ones, each as long, so the server
/// does not know them.
pub(super) async fn counted(
    server: &str,
    others: Option<(&'static [[&'static str; 2]], Arc<AtomicBool>)>,
) -> (String, Arc<std::sync::atomic::AtomicUsize>) {
    let target = Target::parse(server).expect("a connection string");
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port");
    let port = listener.local_addr().expect("an address").port();
    let trips = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let there = Arc::clone(&trips);
    let address = (target.host.clone(), target.port);
    tokio::spawn(async move {
        while let Ok((mut client, _)) = listener.accept().await {
            let (address, trips, others) = (address.clone(), Arc::clone(&there), others.clone());
            tokio::spawn(async move {
                let Ok(mut server) = TcpStream::connect(address).await else { return };
                let (mut asks, mut answers) = ([0_u8; 8192], [0_u8; 8192]);
                let mut was_answered = true;
                loop {
                    tokio::select! {
                        read = client.read(&mut asks) => {
                            let Ok(read @ 1..) = read else { return };
                            if std::mem::take(&mut was_answered) {
                                trips.fetch_add(1, Ordering::SeqCst);
                            }
                            if let Some((others, is_so)) = &others
                                && is_so.load(Ordering::SeqCst)
                            {
                                for [known, unknown] in *others {
                                    let known = known.as_bytes();
                                    if let Some(at) = asks[..read].windows(known.len()).position(|it| it == known) {
                                        asks[at..at + known.len()].copy_from_slice(unknown.as_bytes());
                                    }
                                }
                            }
                            if server.write_all(&asks[..read]).await.is_err() { return }
                        }
                        read = server.read(&mut answers) => {
                            let Ok(read @ 1..) = read else { return };
                            was_answered = true;
                            if client.write_all(&answers[..read]).await.is_err() { return }
                        }
                    }
                }
            });
        }
    });
    let through = server.replacen(&format!("{}:{}", target.host, target.port), &format!("127.0.0.1:{port}"), 1);
    (through, trips)
}

/// Nobody waits longer for it : a statement which sets something, and the next one of somebody else, take one round trip each.
#[tokio::test]
async fn on_a_server_the_settings_of_the_others_cost_no_round_trip() {
    let Some(database) = Database::open("trips").await else { return };
    let (through, trips) = counted(&database.server, None).await;
    let pool = Database::pool_of(&through, 1);
    let sets = database.text("SET search_path TO {}; SELECT name FROM here");
    let request = |request| Some(Sender { request, caller: None });
    // (The first time a server gives settings back, it is made sure that it can.)
    run(&pool, FIRST, &sets).await;
    run(&pool, SECOND, "SELECT 1").await;
    for round in 10..15 {
        for (sender, sql, expected) in [
            (request(round), sets.as_str(), "two"),
            (request(round), PATH, database.name.as_str()),
            (SECOND, PATH, "public"),
            (request(round + 100), sets.as_str(), "two"),
            (None, PATH, "public"),
        ] {
            // (The answer to what was asked last is read whole before the next one is sent.)
            let before = trips.load(Ordering::SeqCst);
            assert_eq!(ask(&pool, sender, sql, &[]).await, expected, "{round}, {sql}");
            assert_eq!(trips.load(Ordering::SeqCst) - before, 1, "round trips of {sql}, {round}");
        }
    }
    database.clear().await;
}

/// Not every server which speaks like PostgreSQL knows all of it. One which can not say the settings leaves them as they are.
/// One which can not give them back is asked for no statement on that connection again : each runs once, on another one.
#[tokio::test]
async fn on_a_server_which_knows_less_the_statements_run_all_the_same() {
    let Some(database) = Database::open("less").await else { return };
    let goes = database.text("SET search_path TO {}");
    let now = || Arc::new(AtomicBool::new(true));
    let knows_no_list = Some((&[["json_array_elements_text", "json_array_elements_none"]][..], now()));
    let (through, _) = counted(&database.server, knows_no_list).await;
    let pool = Database::pool_of(&through, 1);
    run(&pool, FIRST, &goes).await;
    assert_eq!(ask(&pool, FIRST, PATH, &[]).await, database.name);

    let resets_none = |now: Arc<AtomicBool>| Some((&[["RESET ROLE", "RESET NONE"]][..], now));
    let (through, _) = counted(&database.server, resets_none(now())).await;
    let pool = Database::pool_of(&through, 1);
    let writes = database.text("INSERT INTO {}.here VALUES ('new') RETURNING name");
    for round in 1..=3 {
        run(&pool, FIRST, &goes).await;
        assert_eq!(ask(&pool, SECOND, &writes, &[]).await, "new", "{round}");
        let count = database.text("SELECT count(*) FROM {}.here WHERE name = 'new'");
        assert_eq!(said(rows(&database.admin, &count, &[], true).await), round.to_string());
        assert_eq!(ask(&pool, SECOND, PATH, &[]).await, "public", "{round}");
        assert_eq!(ask(&pool, FIRST, PATH, &[]).await, database.name, "{round}");
    }

    // One which gave settings back before, and can not do it now : nothing of anybody else runs with the role somebody took.
    let not_now = Arc::new(AtomicBool::new(false));
    let (through, _) = counted(&database.server, resets_none(Arc::clone(&not_now))).await;
    let pool = Database::pool_of(&through, 1);
    run(&pool, FIRST, &goes).await;
    assert_eq!(ask(&pool, SECOND, PATH, &[]).await, "public");
    let own = ask(&pool, SECOND, USER, &[]).await;
    not_now.store(true, Ordering::SeqCst);
    run(&pool, FIRST, &database.text("SET ROLE {}")).await;
    let writes = database.text("INSERT INTO {}.here VALUES (current_user) RETURNING name");
    assert_eq!(ask(&pool, SECOND, &writes, &[]).await, own);
    database.clear().await;
}
