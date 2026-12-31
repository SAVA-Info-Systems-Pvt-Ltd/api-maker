//! The engine of a real project in the process of the test, reached by the functions of C as the clients reach it.
//!
//! Run with a project folder whose `config.toml` names its Redis and its database (`[db] docker = …` makes one) :
//!
//! ```sh
//! AM_TEST_LIBRARY_PROJECT=/path/of/api_maker cargo test -p am-library --test live -- --nocapture
//! ```
//!
//! The folder's migrations make `public.notes` (`id`, `text`, `created_at`, readable by anyone, in the publication of
//! Realtime). Without the variable the tests say so and pass. Everything runs in one test, in order : one engine for
//! all of it, and its stop at the end. Another test runs a process of its own which exits with its engine left open.
#![allow(unsafe_code, reason = "the functions of C of the library, called as a client calls them")]

use std::ffi::c_void;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use am_library::c::{self, AM_TAGGED, AmBytes};
use am_library::wire::{self, Answer};
use serde_json::{Value, json};

fn taken(bytes: AmBytes) -> Vec<u8> {
    let copy = if bytes.ptr.is_null() {
        Vec::new()
    } else {
        // SAFETY: bytes the library gave, alive until they are given back below.
        unsafe { std::slice::from_raw_parts(bytes.ptr, bytes.len) }.to_vec()
    };
    // SAFETY: given back once.
    unsafe { c::am_engine_free(bytes) };
    copy
}

fn open(options: &str) -> Result<u64, String> {
    let mut error = AmBytes::none();
    // SAFETY: bytes of this test, and a place for bytes.
    let engine = unsafe { c::am_engine_open(options.as_ptr(), options.len(), &raw mut error) };
    if engine == 0 { Err(String::from_utf8_lossy(&taken(error)).into_owned()) } else { Ok(engine) }
}

fn fetch(engine: u64, method: &str, target: &str, headers: &[(&str, &str)], body: &[u8]) -> Answer {
    let head = wire::write_request(method, target, headers);
    let mut answer = AmBytes::none();
    // SAFETY: bytes of this test, and a place for bytes.
    unsafe { c::am_engine_fetch_wait(engine, head.as_ptr(), head.len(), body.as_ptr(), body.len(), &raw mut answer) };
    wire::read_answer(&taken(answer)).unwrap_or_else(|why| panic!("an answer : {why}"))
}

fn sys(engine: u64, call: &str, args: &Value, flags: u32) -> Answer {
    let args = args.to_string();
    let mut answer = AmBytes::none();
    // SAFETY: bytes of this test, and a place for bytes.
    unsafe {
        c::am_engine_sys_wait(engine, call.as_ptr(), call.len(), args.as_ptr(), args.len(), flags, &raw mut answer);
    };
    wire::read_answer(&taken(answer)).unwrap_or_else(|why| panic!("an answer : {why}"))
}

fn json_of(answer: &Answer) -> Value {
    serde_json::from_slice(&answer.body).unwrap_or_else(|_| panic!("JSON : {}", String::from_utf8_lossy(&answer.body)))
}

/// The next piece of a stream, waited for at most `patience` : `None` when none came.
fn next_within(stream: u64, queue: u64, patience: Duration) -> Option<Vec<u8>> {
    // SAFETY: no function, the queue.
    assert_eq!(unsafe { c::am_engine_next(stream, queue, None, std::ptr::null_mut(), stream) }, 1);
    let (mut id, mut piece) = (0_u64, AmBytes::none());
    let millis = u32::try_from(patience.as_millis()).unwrap_or(u32::MAX);
    // SAFETY: places for a number and for bytes.
    match unsafe { c::am_engine_take(queue, millis, &raw mut id, &raw mut piece) } {
        1 => {
            assert_eq!(id, stream);
            Some(taken(piece))
        }
        _ => None,
    }
}

/// The tests of this file run one after the other : the one of the exit of a process reads the store of the project,
/// where the engine of the other one puts the items of its folder again when it starts.
static ONE_AT_A_TIME: parking_lot::Mutex<()> = parking_lot::Mutex::new(());

/// How many rows a collection of the store of a project holds (`data/api_maker.db`, read beside its engines).
fn rows_in_store(project: &str, collection: &str) -> u64 {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap_or_else(|error| panic!("a runtime : {error}"));
    runtime.block_on(async {
        let file = std::path::Path::new(project).join("data").join("api_maker.db");
        let url = format!("sqlite:{}", file.display());
        let store = am_internal_db::Store::open(&url, &am_internal_db::StoreOptions::default())
            .await
            .unwrap_or_else(|error| panic!("the store of the project ({url}) : {error}"));
        let rows = store.collection::<bson::Document>(collection).count_documents(bson::Document::new()).await;
        store.close().await;
        rows.unwrap_or_else(|error| panic!("a count of {collection} : {error}"))
    })
}

#[test]
fn the_engine_of_a_project_in_the_process_of_the_app() {
    let Some(project) = std::env::var_os("AM_TEST_LIBRARY_PROJECT") else {
        eprintln!("AM_TEST_LIBRARY_PROJECT names no project folder : the engine in the process is not tried");
        return;
    };
    let _alone = ONE_AT_A_TIME.lock();
    let project = std::path::PathBuf::from(project);
    let described_before = std::fs::read_to_string(project.join(".run").join("engine.json")).ok();
    let options = json!({ "project": project, "log": "stderr" }).to_string();

    // ── One engine for a folder, opened as often as the app opens it.
    let began = Instant::now();
    let engine = open(&options).expect("opened");
    let again = open(&options).expect("opened again");
    assert_eq!(engine, again, "one engine for a folder");
    c::am_engine_close(again, 0);
    let why = open(&json!({ "project": project, "listen": true, "log": "off" }).to_string()).expect_err("refused");
    assert!(why.contains("open it the same way"), "{why}");
    let mut error = AmBytes::none();
    // SAFETY: a place for bytes.
    let ready = unsafe { c::am_engine_wait(engine, 300_000, &raw mut error) };
    assert_eq!(ready, 1, "{}", String::from_utf8_lossy(&taken(error)));
    eprintln!("the engine answers after {:?}", began.elapsed());

    // ── What it says of itself : its keys, its private port.
    let mut described = AmBytes::none();
    // SAFETY: a place for bytes.
    assert_eq!(unsafe { c::am_engine_describe(engine, &raw mut described) }, 1);
    let described: Value = serde_json::from_slice(&taken(described)).expect("JSON");
    let service = described["keys"]["service_role"].as_str().expect("the service key").to_owned();
    let anon = described["keys"]["anon"].as_str().expect("the anon key").to_owned();
    assert!(described["keys"]["secret"].as_str().is_some_and(|key| key.starts_with("sb_secret_")), "{described}");
    assert_eq!(described["listen"], false);
    assert!(described.get("panel").is_none(), "no panel without its port : {described}");
    let api = described["api"].as_str().expect("api");
    assert!(api.starts_with("http://127.0.0.1:") && !api.ends_with(":48270"), "a port of its own : {api}");
    let described_after = std::fs::read_to_string(project.join(".run").join("engine.json")).ok();
    assert_eq!(described_before, described_after, "the description of the project is not the engine of an app's");

    // ── The Supabase-compatible endpoints, as supabase-js asks them.
    let bearer = format!("Bearer {service}");
    let as_service = [("apikey", service.as_str()), ("authorization", bearer.as_str())];
    let mut writes = as_service.to_vec();
    writes.extend([("content-type", "application/json"), ("prefer", "return=representation")]);
    let text = format!("in the process {}", std::process::id());
    let inserted = fetch(engine, "POST", "/rest/v1/notes", &writes, json!({ "text": text }).to_string().as_bytes());
    assert_eq!(inserted.status, 201, "{}", String::from_utf8_lossy(&inserted.body));
    assert_eq!(json_of(&inserted)[0]["text"], text.as_str());
    let read = fetch(engine, "GET", "/rest/v1/notes?select=id,text&order=id.desc&limit=1", &as_service, b"");
    assert_eq!(read.status, 200);
    assert!(read.header("content-type").is_some_and(|kind| kind.starts_with("application/json")));
    assert_eq!(json_of(&read)[0]["text"], text.as_str());
    let as_anon = [("apikey", anon.as_str())];
    let by_anyone = fetch(engine, "GET", "/rest/v1/notes?select=text&limit=1", &as_anon, b"");
    assert_eq!(by_anyone.status, 200, "{}", String::from_utf8_lossy(&by_anyone.body));
    // Without a key a local project answers as anybody (`anon`), as a local Supabase does ; a wrong key is refused.
    let no_key = fetch(engine, "GET", "/rest/v1/notes?select=text&limit=1", &[], b"");
    assert_eq!(no_key.status, 200, "{}", String::from_utf8_lossy(&no_key.body));
    let wrong_key = fetch(engine, "GET", "/rest/v1/notes", &[("apikey", "not-a-key")], b"");
    assert_eq!(wrong_key.status, 401);
    let no_table = fetch(engine, "GET", "/rest/v1/no_such_table", &as_service, b"");
    assert_eq!(no_table.status, 404, "{}", String::from_utf8_lossy(&no_table.body));
    // Any other path : the router of the server.
    let ping = fetch(engine, "GET", "/ping", &[], b"");
    assert_eq!((ping.status, json_of(&ping)), (200, json!({ "ping": "pong" })));
    let bad = fetch(engine, "GET", "/rest/v1/notes", &[("apikey", &service)], b"");
    assert_eq!(bad.status, 200, "a key without a token : the role of the key");

    // ── g.sys, as the code of the project calls it.
    let notes = json!([{ "instance": "supabase", "database": "postgres", "collection": "public.notes" }]);
    let all = sys(engine, "db.gen.getAllGen", &notes, 0);
    assert_eq!(all.status, 200, "{}", String::from_utf8_lossy(&all.body));
    let all = json_of(&all);
    assert_eq!(all["ok"], true);
    assert!(all["value"].as_array().is_some_and(|rows| rows.iter().any(|row| row["text"] == text.as_str())), "{all}");
    let tagged = json_of(&sys(engine, "db.gen.getAllGen", &notes, AM_TAGGED));
    let at = &tagged["value"][0]["created_at"];
    assert_eq!(at["$am"], "d", "a date keeps its kind : {at}");
    let plain = &all["value"][0]["created_at"];
    assert!(plain.is_string(), "plain JSON : a text {plain}");
    let none = sys(engine, "db.noSuchCall", &json!([]), 0);
    assert_eq!(none.status, 500, "{}", String::from_utf8_lossy(&none.body));
    assert!(String::from_utf8_lossy(&none.body).contains("is not available"), "as a runner is answered");
    let refused = sys(engine, "req.headers", &json!([]), 0);
    assert_eq!(refused.status, 404);
    let args = "{not json";
    let mut answer = AmBytes::none();
    // SAFETY: bytes of this test, and a place for bytes.
    unsafe {
        c::am_engine_sys_wait(engine, "db.getAll".as_ptr(), 9, args.as_ptr(), args.len(), 0, &raw mut answer);
    };
    assert_eq!(wire::read_answer(&taken(answer)).expect("an answer").status, 400);
    // The same calls over the endpoint the app could call : the secret key opens it.
    let over_http = fetch(
        engine,
        "POST",
        "/am/v1/sys/db.gen.getAllGen",
        &[("apikey", &service), ("authorization", &bearer), ("content-type", "application/json")],
        notes.to_string().as_bytes(),
    );
    assert_eq!(over_http.status, 200);
    assert_eq!(json_of(&over_http)["ok"], true);

    // ── A call which hands its rows over : a line at a time, as the app takes them.
    let queue = c::am_engine_queue();
    let streams_before = am_library::pieces::count();
    let streamed = sys(engine, "db.gen.getAllByStreamGen", &notes, 0);
    assert_eq!(streamed.status, 200, "{}", String::from_utf8_lossy(&streamed.body));
    let stream = streamed.stream.expect("a stream");
    let mut lines = Vec::new();
    loop {
        let piece = next_within(stream, queue, Duration::from_secs(30)).expect("a piece in time");
        match piece[0] {
            wire::DATA => lines.push(serde_json::from_slice::<Value>(&piece[1..]).expect("a line of JSON")),
            wire::END => break,
            other => panic!("piece {other} : {}", String::from_utf8_lossy(&piece[1..])),
        }
    }
    assert!(lines.len() >= 2, "rows, then how the call ended : {lines:?}");
    assert!(lines[0]["rows"].as_array().is_some_and(|rows| !rows.is_empty()), "{:?}", lines[0]);
    assert_eq!(lines.last().expect("a last line")["done"]["ok"], true);
    assert_eq!(am_library::pieces::count(), streams_before, "the stream is let go with its last piece");
    // One let go before its end.
    let streamed = sys(engine, "db.gen.getAllByStreamGen", &notes, 0);
    c::am_engine_drop(streamed.stream.expect("a stream"));
    assert_eq!(am_library::pieces::count(), streams_before);

    // ── Many requests at once, answered into a queue of the app.
    let head = wire::write_request("GET", "/rest/v1/notes?select=id&limit=5", &as_service);
    let began = Instant::now();
    for id in 1..=200_u64 {
        // SAFETY: bytes of this test ; no function, the queue.
        let sent = unsafe {
            c::am_engine_fetch(
                engine,
                head.as_ptr(),
                head.len(),
                std::ptr::null(),
                0,
                queue,
                None,
                std::ptr::null_mut(),
                id,
            )
        };
        assert_eq!(sent, 1);
    }
    let mut answered = Vec::new();
    while answered.len() < 200 {
        let (mut id, mut answer) = (0_u64, AmBytes::none());
        // SAFETY: places for a number and for bytes.
        assert_eq!(unsafe { c::am_engine_take(queue, 60_000, &raw mut id, &raw mut answer) }, 1, "answers in time");
        assert_eq!(wire::read_answer(&taken(answer)).expect("an answer").status, 200);
        answered.push(id);
    }
    answered.sort_unstable();
    assert_eq!(answered, (1..=200).collect::<Vec<_>>());
    eprintln!("200 requests at once, into a queue : {:?}", began.elapsed());

    // ── A function of the app handed the answer.
    unsafe extern "C" fn done(context: *mut c_void, id: u64, answer: *const u8, len: usize) {
        // SAFETY: the sender the test gave as the context, and the bytes of the answer while this runs.
        let (sender, answer) =
            unsafe { (&*context.cast::<mpsc::Sender<(u64, Vec<u8>)>>(), std::slice::from_raw_parts(answer, len)) };
        let _ = sender.send((id, answer.to_vec()));
    }
    let (sender, answers) = mpsc::channel::<(u64, Vec<u8>)>();
    let context = std::ptr::from_ref(&sender).cast_mut().cast::<c_void>();
    let call = "db.gen.getAllGen";
    let args = notes.to_string();
    // SAFETY: bytes of this test, the function above and its context, alive until the answer came.
    let sent = unsafe {
        c::am_engine_sys(engine, call.as_ptr(), call.len(), args.as_ptr(), args.len(), 0, 0, Some(done), context, 5)
    };
    assert_eq!(sent, 1);
    let (id, answer) = answers.recv_timeout(Duration::from_secs(30)).expect("answered");
    assert_eq!(id, 5);
    assert_eq!(json_of(&wire::read_answer(&answer).expect("an answer"))["ok"], true);

    // ── A socket of Realtime : a change of the table reaches it.
    let refused = {
        let head = wire::write_request("GET", "/realtime/v1/websocket?vsn=1.0.0", &[]);
        let mut answer = AmBytes::none();
        // SAFETY: bytes of this test, and a place for bytes.
        unsafe { c::am_engine_socket_wait(engine, head.as_ptr(), head.len(), &raw mut answer) };
        wire::read_answer(&taken(answer)).expect("an answer")
    };
    assert_eq!(refused.status, 401, "no key, no socket");
    let target = format!("/realtime/v1/websocket?apikey={service}&vsn=1.0.0");
    let head = wire::write_request("GET", &target, &[]);
    let mut answer = AmBytes::none();
    // SAFETY: bytes of this test, and a place for bytes.
    unsafe { c::am_engine_socket_wait(engine, head.as_ptr(), head.len(), &raw mut answer) };
    let opened = wire::read_answer(&taken(answer)).expect("an answer");
    assert_eq!(opened.status, 101);
    let socket = opened.stream.expect("its messages");
    let join = json!({
        "topic": "realtime:notes",
        "event": "phx_join",
        "payload": { "config": { "postgres_changes": [{ "event": "INSERT", "schema": "public", "table": "notes" }] }, "access_token": service },
        "ref": "1",
        "join_ref": "1",
    })
    .to_string();
    // SAFETY: bytes of this test.
    assert_eq!(unsafe { c::am_engine_send(socket, 0, join.as_ptr(), join.len()) }, 1);
    let message = |patience: Duration| {
        next_within(socket, queue, patience).map(|piece| {
            assert_eq!(piece[0], wire::DATA, "{}", String::from_utf8_lossy(&piece[1..]));
            serde_json::from_slice::<Value>(&piece[1..]).expect("JSON")
        })
    };
    let replied = message(Duration::from_secs(30)).expect("the join is answered");
    assert_eq!(
        (replied["event"].as_str(), replied["payload"]["status"].as_str()),
        (Some("phx_reply"), Some("ok")),
        "{replied}"
    );
    // The feed of the database follows the table once the subscription is made : a change after that reaches the socket.
    let changed = format!("seen by Realtime {}", std::process::id());
    let mut heard = None;
    let until = Instant::now() + Duration::from_secs(60);
    'tries: while Instant::now() < until {
        let inserted =
            fetch(engine, "POST", "/rest/v1/notes", &writes, json!({ "text": changed }).to_string().as_bytes());
        assert_eq!(inserted.status, 201);
        while let Some(said) = message(Duration::from_secs(3)) {
            if said["event"] == "postgres_changes" {
                heard = Some(said);
                break 'tries;
            }
        }
    }
    let heard = heard.expect("the change reached the socket");
    assert_eq!(heard["payload"]["data"]["record"]["text"], changed.as_str(), "{heard}");
    let before = am_library::pieces::count();
    c::am_engine_drop(socket);
    assert_eq!(am_library::pieces::count(), before - 1, "the socket is let go");
    // SAFETY: bytes of this test.
    assert_eq!(unsafe { c::am_engine_send(socket, 0, b"{}".as_ptr(), 2) }, 0, "a closed socket hears nothing");
    c::am_engine_queue_close(queue);

    // ── The last close stops it : the requests after it are answered that there is no engine.
    let began = Instant::now();
    c::am_engine_close(engine, 30_000);
    eprintln!("the engine stopped in {:?}", began.elapsed());
    let after = fetch(engine, "GET", "/rest/v1/notes", &as_service, b"");
    assert_eq!(after.status, 503);
    assert!(String::from_utf8_lossy(&after.body).contains("no engine"));
}

/// What the child process of the test below does : opens the engine, asks it once, exits without closing it.
const EXIT_CHILD: &str = "AM_TEST_LIBRARY_EXIT_CHILD";

#[test]
fn an_engine_left_open_stops_as_the_process_exits() {
    let Some(project) = std::env::var_os("AM_TEST_LIBRARY_PROJECT") else {
        eprintln!("AM_TEST_LIBRARY_PROJECT names no project folder : the exit of a process is not tried");
        return;
    };
    let project = project.to_string_lossy().into_owned();
    if std::env::var_os(EXIT_CHILD).is_some() {
        let engine = open(&json!({ "project": project, "log": "stderr" }).to_string()).expect("the engine opens");
        let answer = fetch(engine, "GET", "/rest/v1/", &[], b"");
        eprintln!("child : the engine answered {}", answer.status);
        // The app forgets its engine : `exit` stops it, as a worker of a server of PHP which ends.
        std::process::exit(0);
    }
    let _alone = ONE_AT_A_TIME.lock();
    let started = Instant::now();
    let child = std::process::Command::new(std::env::current_exe().expect("the test program"))
        .args(["an_engine_left_open_stops_as_the_process_exits", "--exact", "--nocapture", "--test-threads=1"])
        .env(EXIT_CHILD, "1")
        .output()
        .expect("the child runs");
    let said = String::from_utf8_lossy(&child.stderr);
    assert!(child.status.success(), "{said}");
    assert!(said.contains("child : the engine answered"), "{said}");
    assert!(said.contains("Server stopped"), "the engine stopped before the process ended : {said}");
    eprintln!("the child opened, used and left its engine in {:?}", started.elapsed());
    // The child asked its engine once, right as it started, while it read the folder into the project's account : that
    // reading puts each item again in the store every process of the project shares. The engine stopped once it
    // ended, so the items are there for the other processes (`supabase::stop`).
    assert_eq!(rows_in_store(&project, "am_instances"), 1, "the instance of src/ is still in the store : {said}");
}
