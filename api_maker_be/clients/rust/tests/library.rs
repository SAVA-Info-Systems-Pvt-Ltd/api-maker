//! The engine of a real project inside the process of the test, as an app runs it : the requests of its Supabase
//! client (REST, Storage, Auth), `g`, a socket of Realtime, many threads at once.
//!
//! ```sh
//! AM_TEST_LIBRARY_PROJECT=/path/of/api_maker AM_ENGINE_LIBRARY=/path/of/libam_engine.dylib cargo test --test library
//! ```
//!
//! The project's migrations made `public.notes` (`id`, `text`, `created_at` ; readable by anyone ; in the publication
//! of Realtime), as `crates/am-library/tests/live.rs` says. Without the variables the test says so and passes.

use std::sync::Arc;
use std::time::{Duration, Instant};

use api_maker_client::am::GetAll;
use api_maker_client::{Engine, EngineOptions, G, GOptions, Options, Piece, close_all};
use serde_json::{Value, json};

#[test]
fn the_engine_of_a_project_in_this_process() {
    let (Ok(project), Ok(_)) = (std::env::var("AM_TEST_LIBRARY_PROJECT"), std::env::var("AM_ENGINE_LIBRARY")) else {
        eprintln!("AM_TEST_LIBRARY_PROJECT and AM_ENGINE_LIBRARY name no project and library");
        return;
    };
    let folder = std::fs::canonicalize(&project).unwrap();
    let engine = Engine::open(&folder, EngineOptions::default()).unwrap();
    assert!(Arc::ptr_eq(&engine, &Engine::open(&folder, EngineOptions::default()).unwrap()), "one engine for a folder");
    let refused = Engine::open(&folder, EngineOptions { listen: true, log: None }).unwrap_err().to_string();
    assert!(refused.contains("the same way"), "{refused}");
    assert_eq!(engine.wait(Duration::from_secs(300)), Ok(true));
    assert_eq!(engine.build().len(), 16);
    let described = engine.describe().unwrap();
    let service = described["keys"]["service_role"].as_str().unwrap().to_owned();
    let anon = described["keys"]["anon"].as_str().unwrap().to_owned();
    let bearer = format!("Bearer {service}");
    let as_service =
        [("apikey", service.as_str()), ("authorization", bearer.as_str()), ("content-type", "application/json")];

    // The engine of the client of the app, for a local URL.
    // SAFETY of the test : one test of this binary sets the variable.
    unsafe { std::env::set_var("API_MAKER_PROJECT", &folder) };
    let found = api_maker_client::engine("http://127.0.0.1:54321", &Options::default()).unwrap().unwrap();
    assert!(Arc::ptr_eq(&found, &engine));
    assert!(api_maker_client::engine("https://api.example.com", &Options::default()).unwrap().is_none());

    // REST.
    let text = format!("from rust {} {:?}", std::process::id(), Instant::now());
    let mut writes = as_service.to_vec();
    writes.push(("prefer", "return=representation"));
    let inserted = engine.fetch("POST", "/rest/v1/notes", &writes, json!({ "text": text }).to_string().as_bytes());
    assert_eq!(inserted.status, 201, "{}", String::from_utf8_lossy(&inserted.body));
    let id = inserted.json().unwrap()[0]["id"].clone();
    let read = engine.fetch("GET", &format!("/rest/v1/notes?select=text&id=eq.{id}"), &[("apikey", &anon)], b"");
    assert_eq!(read.json().unwrap()[0]["text"], text.as_str());
    assert!(read.header("Content-Type").is_some_and(|kind| kind.starts_with("application/json")));
    // Without a key a local project answers as anybody (`anon`), as a local Supabase does ; a wrong key is refused.
    assert_eq!(engine.fetch("GET", "/rest/v1/notes?select=text&limit=1", &[], b"").status, 200);
    assert_eq!(engine.fetch("GET", "/rest/v1/notes", &[("apikey", "not-a-key")], b"").status, 401);

    // Storage.
    let bucket = format!("rust-library-{}", std::process::id());
    let made =
        engine.fetch("POST", "/storage/v1/bucket", &as_service, json!({ "name": bucket }).to_string().as_bytes());
    assert_eq!(made.status, 200, "{}", String::from_utf8_lossy(&made.body));
    let mut upload = as_service.to_vec();
    upload[2] = ("content-type", "text/plain");
    let up = engine.fetch("POST", &format!("/storage/v1/object/{bucket}/a.txt"), &upload, b"hello, engine");
    assert_eq!(up.status, 200, "{}", String::from_utf8_lossy(&up.body));
    let down = engine.fetch("GET", &format!("/storage/v1/object/{bucket}/a.txt"), &as_service, b"");
    assert_eq!((down.status, down.body.as_slice()), (200, &b"hello, engine"[..]));
    let _ = engine.fetch("DELETE", &format!("/storage/v1/object/{bucket}"), &as_service, br#"{"prefixes":["a.txt"]}"#);
    let _ = engine.fetch("DELETE", &format!("/storage/v1/bucket/{bucket}"), &as_service, b"");

    // Auth.
    let email = format!("rust-library-{}@example.com", std::process::id());
    let user = engine.fetch(
        "POST",
        "/auth/v1/admin/users",
        &as_service,
        json!({ "email": email, "password": "a strong password 1", "email_confirm": true }).to_string().as_bytes(),
    );
    assert_eq!(user.status, 200, "{}", String::from_utf8_lossy(&user.body));
    let user_id = user.json().unwrap()["id"].as_str().unwrap().to_owned();
    let signed = engine.fetch(
        "POST",
        "/auth/v1/token?grant_type=password",
        &[("apikey", &anon), ("content-type", "application/json")],
        json!({ "email": email, "password": "a strong password 1" }).to_string().as_bytes(),
    );
    assert!(signed.json().unwrap().get("access_token").is_some(), "{}", String::from_utf8_lossy(&signed.body));
    let _ = engine.fetch("DELETE", &format!("/auth/v1/admin/users/{user_id}"), &as_service, b"");

    // Many threads at once.
    let began = Instant::now();
    let threads: Vec<_> = (0..16)
        .map(|_| {
            let engine = Arc::clone(&engine);
            let service = service.clone();
            std::thread::spawn(move || {
                (0..25).all(|_| {
                    engine.fetch("GET", "/rest/v1/notes?select=id&limit=1", &[("apikey", &service)], b"").status == 200
                })
            })
        })
        .collect();
    assert!(threads.into_iter().all(|thread| thread.join().unwrap()));
    eprintln!("400 requests on 16 threads : {:?}", began.elapsed());

    // g : the same engine, its calls made by the library.
    let g = G::new(GOptions {
        project: Some(folder.display().to_string()),
        engine: Some("local".to_owned()),
        ..GOptions::default()
    });
    let rows = g.sys.db.get_all_gen(GetAll::new("supabase", "postgres", "public.notes")).unwrap();
    assert!(!rows.is_empty());
    let mut streamed = 0;
    g.sys
        .db
        .get_all_by_stream_gen(GetAll::new("supabase", "postgres", "public.notes"), |_| {
            streamed += 1;
            Ok(())
        })
        .unwrap();
    assert_eq!(streamed, rows.len());
    assert!(g.sys.db.get_all_gen(GetAll::new("supabase", "postgres", "public.no_such_table")).is_err());
    assert!(g.engine().unwrap().in_process);

    // A socket of Realtime : a change of the table reaches it.
    let opened = engine.socket(&format!("/realtime/v1/websocket?apikey={service}&vsn=1.0.0"), &[]);
    assert_eq!(opened.status, 101);
    let socket = opened.stream.unwrap();
    let join = json!({
        "topic": "realtime:notes", "event": "phx_join", "ref": "1", "join_ref": "1",
        "payload": { "config": { "postgres_changes": [{ "event": "INSERT", "schema": "public", "table": "notes" }] }, "access_token": service },
    });
    assert!(engine.send(socket, join.to_string().as_bytes(), false));
    // The pieces are read on a thread of their own : a test which waits for one gives up after a while.
    let (said, heard) = std::sync::mpsc::channel::<Value>();
    let reader = {
        let engine = Arc::clone(&engine);
        std::thread::spawn(move || {
            while let Piece::Data(message) = engine.next(socket) {
                if said.send(serde_json::from_slice(&message).unwrap()).is_err() {
                    return;
                }
            }
        })
    };
    let replied = heard.recv_timeout(Duration::from_secs(30)).unwrap();
    assert_eq!(replied["event"], "phx_reply", "{replied}");
    let changed = format!("rust realtime {}", std::process::id());
    let mut change = None;
    // The feed of the database may still be held by a process of an earlier run which ended without closing its engine.
    'tries: for _ in 0..140 {
        let _ = engine.fetch("POST", "/rest/v1/notes", &as_service, json!({ "text": changed }).to_string().as_bytes());
        while let Ok(message) = heard.recv_timeout(Duration::from_millis(500)) {
            if message["event"] == "postgres_changes" {
                change = Some(message);
                break 'tries;
            }
        }
    }
    assert_eq!(change.expect("the change reached the socket")["payload"]["data"]["record"]["text"], changed.as_str());
    engine.drop_stream(socket);
    reader.join().unwrap();
    assert!(!engine.send(socket, b"{}", false), "a closed socket hears nothing");
    let _ = engine.fetch("DELETE", &format!("/rest/v1/notes?id=eq.{id}"), &as_service, b"");

    // The end of the app : the engine stops, and the number names nothing any more.
    close_all(Duration::from_secs(30));
    assert_eq!(engine.fetch("GET", "/rest/v1/notes", &as_service, b"").status, 503);
}
