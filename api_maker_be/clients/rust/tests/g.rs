//! `g` : what a call sends and gives (plain JSON, the typed answers of the module `am`, `am::Errors`), streams, how the
//! engine is found, and that the module `am` is the runner's. A fake engine answers here (a small server of HTTP/1.1) ;
//! the last test runs calls on a real one, inside this process (`AM_TEST_G_PROJECT`, `AM_ENGINE_LIBRARY`).
//!
//! The variables of the process are shared by the tests : the ones which read or set them hold `ENV`.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::sync::{Arc, Mutex};

use api_maker_client::am::{Count, ExecuteQuery, GetAll, Query, Save};
use api_maker_client::{EngineInfo, G, GOptions};
use serde_json::{Value, json};

static ENV: Mutex<()> = Mutex::new(());

/// What the fake engine answers a call.
enum Reply {
    Json(Value),
    Lines(Vec<String>),
    Status(u16, String),
}

/// A call the fake engine was made.
#[derive(Debug, Clone)]
struct Asked {
    call: String,
    args: Value,
    headers: Vec<(String, String)>,
}

impl Asked {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(found, _)| found == name).map(|(_, value)| value.as_str())
    }
}

/// A fake engine on a port of this machine : one connection at a time, closed after each answer.
struct Fake {
    url: String,
    asked: Arc<Mutex<Vec<Asked>>>,
}

impl Fake {
    fn new(answer: impl Fn(&str, &Value) -> Reply + Send + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let asked = Arc::new(Mutex::new(Vec::new()));
        let kept = Arc::clone(&asked);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) == 0 {
                    continue;
                }
                let path = line.split_whitespace().nth(1).unwrap_or_default().to_owned();
                let mut headers = Vec::new();
                let mut length = 0;
                loop {
                    let mut header = String::new();
                    reader.read_line(&mut header).unwrap();
                    let header = header.trim_end();
                    if header.is_empty() {
                        break;
                    }
                    let (name, value) = header.split_once(':').unwrap();
                    let (name, value) = (name.to_ascii_lowercase(), value.trim().to_owned());
                    if name == "content-length" {
                        length = value.parse().unwrap();
                    }
                    headers.push((name, value));
                }
                let mut body = vec![0; length];
                reader.read_exact(&mut body).unwrap();
                let call = path.trim_start_matches("/am/v1/sys/").to_owned();
                let args: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
                kept.lock().unwrap().push(Asked { call: call.clone(), args: args.clone(), headers });
                let (status, kind, text) = match answer(&call, &args) {
                    Reply::Json(value) => (200, "application/json", value.to_string()),
                    Reply::Lines(lines) => (
                        200,
                        "application/x-ndjson; charset=utf-8",
                        lines.iter().map(|line| format!("{line}\n")).collect(),
                    ),
                    Reply::Status(status, text) => (status, "text/html", text),
                };
                let head = format!(
                    "HTTP/1.1 {status} X\r\ncontent-type: {kind}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                    text.len()
                );
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(text.as_bytes());
            }
        });
        Self { url, asked }
    }

    fn asked(&self) -> Vec<Asked> {
        self.asked.lock().unwrap().clone()
    }
}

fn remote(fake: &Fake) -> G {
    G::new(GOptions { url: Some(fake.url.clone()), key: Some("sb_secret_test".to_owned()), ..GOptions::default() })
}

fn ok(value: Value) -> Reply {
    Reply::Json(json!({ "ok": true, "value": value }))
}

#[test]
fn nothing_is_reached_before_the_first_call_which_posts_its_arguments() {
    let fake = Fake::new(|_, _| ok(json!([{ "id": 1, "name": "pen" }])));
    let g = remote(&fake);
    assert!(fake.asked().is_empty());
    let rows =
        g.sys.db.get_all_gen(GetAll::new("supabase", "postgres", "public.products").limit(2).sort("-id")).unwrap();
    assert_eq!(rows, vec![json!({ "id": 1, "name": "pen" })]);
    let call = &fake.asked()[0];
    assert_eq!(call.call, "db.gen.getAllGen");
    assert_eq!(
        call.args,
        json!([{ "instance": "supabase", "database": "postgres", "collection": "public.products", "queryParams": { "limit": 2, "sort": "-id" } }])
    );
    assert_eq!(call.header("apikey"), Some("sb_secret_test"));
    assert_eq!(call.header("x-am-values"), None, "plain JSON, the values of Rust");
    assert_eq!(call.header("authorization"), None);
    g.sys.db.full.count_gen(Count::new("i", "d", "c")).unwrap();
    assert_eq!(
        fake.asked()[1].args.as_array().unwrap().last(),
        Some(&json!({ "$full": true })),
        "a whole answer is asked for by a last argument of its own"
    );
    assert_eq!(g.engine().unwrap(), EngineInfo { api: fake.url.clone(), attached: false, in_process: false });
}

#[test]
fn a_call_which_fails_gives_its_errors() {
    let fake = Fake::new(|call, _| {
        if call == "db.getAll" {
            Reply::Json(
                json!({ "ok": false, "errors": [{ "code": 400, "message": "Schema is not defined for this collection 'x'." }] }),
            )
        } else {
            Reply::Status(404, "<html>Not Found</html>".to_owned())
        }
    });
    let g = remote(&fake);
    let refused = g.sys.db.get_all(GetAll::new("supabase", "postgres", "x")).unwrap_err();
    assert_eq!(refused.code(), 400);
    assert!(refused.message().contains("Schema is not defined"));
    let refused = g.sys.cache.get_key("k").unwrap_err();
    assert_eq!(refused.code(), 404);
    assert!(refused.message().contains("it needs API Maker 4.7 or newer"), "{}", refused.message());
    let gone = G::new(GOptions {
        url: Some("http://127.0.0.1:9".to_owned()),
        key: Some("k".to_owned()),
        ..GOptions::default()
    });
    let refused = gone.sys.cache.get_key("k").unwrap_err();
    assert_eq!(refused.code(), 503);
    assert!(refused.message().contains("did not answer"));
}

fn stream_fake() -> Fake {
    Fake::new(|_, args| {
        let lines = |lines: &[&str]| Reply::Lines(lines.iter().map(|line| (*line).to_owned()).collect());
        match args[0]["case"].as_str().unwrap_or_default() {
            "rows" => lines(&[
                r#"{"rows":[{"id":1},{"id":2}]}"#,
                r#"{"to":3,"rows":[{"id":3}]}"#,
                r#"{"done":{"ok":true,"value":null}}"#,
            ]),
            "refused" => Reply::Json(json!({ "ok": false, "errors": [{ "code": 404, "message": "No table" }] })),
            "broke" => lines(&[
                r#"{"rows":[{"id":1}]}"#,
                r#"{"done":{"ok":false,"errors":[{"code":500,"message":"The connection broke"}]}}"#,
            ]),
            _ => lines(&[r#"{"rows":[{"id":1}]}"#]),
        }
    })
}

#[test]
fn the_rows_of_a_stream_reach_the_function_one_by_one() {
    let fake = stream_fake();
    let g = remote(&fake);
    let mut seen = Vec::new();
    g.sys
        .db
        .query_by_stream_gen(Query::new("i", "d", "c").with("case", "rows"), |row| {
            seen.push(row["id"].as_i64().unwrap());
            Ok(())
        })
        .unwrap();
    assert_eq!(seen, [1, 2, 3]);
    assert_eq!(fake.asked()[0].call, "db.gen.queryByStreamGen");
    assert_eq!(fake.asked()[0].args.as_array().map(Vec::len), Some(1), "the function stays here");
}

#[test]
fn a_stream_which_fails_gives_its_errors() {
    let fake = stream_fake();
    let g = remote(&fake);
    let refused =
        g.sys.db.get_all_by_stream(GetAll::new("i", "d", "c").with("case", "refused"), |_| Ok(())).unwrap_err();
    assert_eq!(refused.message(), "No table");
    let mut seen = 0;
    let refused = g
        .sys
        .db
        .query_by_stream(Query::new("i", "d", "c").with("case", "broke"), |_| {
            seen += 1;
            Ok(())
        })
        .unwrap_err();
    assert_eq!((refused.message().as_str(), seen), ("The connection broke", 1));
    let refused = g.sys.db.get_all_by_stream(GetAll::new("i", "d", "c").with("case", "cut"), |_| Ok(())).unwrap_err();
    assert!(refused.message().contains("stopped before the end of the rows"));
    let refused = g
        .sys
        .db
        .get_all_by_stream_gen(GetAll::new("i", "d", "c").with("case", "rows"), |row| {
            if row["id"] == 2 { Err(api_maker_client::am::fail(409, "enough")) } else { Ok(()) }
        })
        .unwrap_err();
    assert_eq!(refused.message(), "enough", "what the function gives as an error ends the call");
}

/// An app with an api_maker folder.
fn app(root: &Path) {
    std::fs::create_dir_all(root.join("api_maker")).unwrap();
    std::fs::write(root.join("api_maker").join("config.toml"), "[project]\nname = \"demo\"\n").unwrap();
}

/// Sets the variables of a test, the others of `g` taken away ; given back as they were at the end.
struct Vars(Vec<(&'static str, Option<String>)>);

const VARIABLES: [&str; 7] = [
    "SUPABASE_URL",
    "SUPABASE_SECRET_KEY",
    "SUPABASE_SERVICE_ROLE_KEY",
    "API_MAKER",
    "API_MAKER_PROJECT",
    "AM_ENGINE_PATH",
    "AM_ENGINE_LIBRARY",
];

impl Vars {
    fn set(given: &[(&'static str, &str)]) -> Self {
        let before = VARIABLES.iter().map(|name| (*name, std::env::var(name).ok())).collect();
        for name in VARIABLES {
            // SAFETY: the tests which set variables hold ENV.
            unsafe { std::env::remove_var(name) };
        }
        for (name, value) in given {
            // SAFETY: as above.
            unsafe { std::env::set_var(name, value) };
        }
        Self(before)
    }
}

impl Drop for Vars {
    fn drop(&mut self) {
        for (name, value) in &self.0 {
            // SAFETY: as above.
            unsafe {
                match value {
                    Some(value) => std::env::set_var(name, value),
                    None => std::env::remove_var(name),
                }
            }
        }
    }
}

#[test]
fn the_engine_of_the_folder_runs_in_this_process_without_its_library_the_call_says_where_it_looks() {
    let _env = ENV.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if api_maker_client::library_loaded() {
        // The library is loaded once in a process : a live test loaded it already.
        return;
    }
    let root = tempfile::tempdir().unwrap();
    app(root.path());
    let nowhere = root.path().join("nowhere").join(api_maker_client::library_file());
    let _vars = Vars::set(&[("AM_ENGINE_LIBRARY", nowhere.to_str().unwrap())]);
    let g = G::new(GOptions { cwd: Some(root.path().to_owned()), ..GOptions::default() });
    let refused = g.sys.cache.get_key("k").unwrap_err();
    assert_eq!(refused.code(), 503);
    assert!(refused.message().contains("nowhere"), "{}", refused.message());
    drop(_vars);
    let _vars = Vars::set(&[
        ("AM_ENGINE_LIBRARY", nowhere.to_str().unwrap()),
        ("SUPABASE_URL", "http://localhost:54321"),
        ("SUPABASE_SECRET_KEY", "sb_secret_env"),
    ]);
    let local = G::new(GOptions { cwd: Some(root.path().to_owned()), ..GOptions::default() });
    assert!(
        local.sys.cache.get_key("k").unwrap_err().message().contains("AM_ENGINE_LIBRARY"),
        "a local URL is the folder's too"
    );
}

#[test]
fn a_url_of_another_machine_and_remote_mode_go_over_http_with_the_secret_key() {
    let _env = ENV.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let fake = Fake::new(|_, _| ok(json!("2")));
    let root = tempfile::tempdir().unwrap();
    app(root.path());
    let nowhere = root.path().join("nowhere").join(api_maker_client::library_file());
    let _vars = Vars::set(&[
        ("AM_ENGINE_LIBRARY", nowhere.to_str().unwrap()),
        ("SUPABASE_URL", "http://localhost:54321"),
        ("SUPABASE_SECRET_KEY", "sb_secret_env"),
    ]);
    let cwd = Some(root.path().to_owned());
    let remote =
        G::new(GOptions { cwd, engine: Some("remote".to_owned()), url: Some(fake.url.clone()), ..GOptions::default() });
    assert_eq!(remote.sys.cache.get_key("k").unwrap(), Some("2".to_owned()));
    assert_eq!(fake.asked().last().unwrap().header("apikey"), Some("sb_secret_env"));
    assert_eq!(remote.engine().unwrap(), EngineInfo { api: fake.url.clone(), attached: false, in_process: false });
    drop(_vars);
    let _vars = Vars::set(&[("SUPABASE_URL", &fake.url), ("SUPABASE_SERVICE_ROLE_KEY", "eyJ.role")]);
    let empty = tempfile::tempdir().unwrap();
    G::new(GOptions { cwd: Some(empty.path().to_owned()), ..GOptions::default() }).sys.cache.get_key("k").unwrap();
    assert_eq!(
        fake.asked().last().unwrap().header("apikey"),
        Some("eyJ.role"),
        "no folder : the URL, with the legacy key"
    );
}

#[test]
fn no_engine_no_key_or_api_maker_off_say_what_to_do() {
    let _env = ENV.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let _vars = Vars::set(&[]);
    let empty = tempfile::tempdir().unwrap();
    let cwd = Some(empty.path().to_owned());
    let cases = [
        (GOptions { cwd: cwd.clone(), ..GOptions::default() }, "No engine for g"),
        (GOptions { cwd, engine: Some("local".to_owned()), ..GOptions::default() }, "No api_maker folder"),
        (GOptions { url: Some("https://api.example.com".to_owned()), ..GOptions::default() }, "No secret key"),
        (GOptions { engine: Some("cloud".to_owned()), ..GOptions::default() }, "not \"cloud\""),
    ];
    for (options, said) in cases {
        let refused = G::new(options).sys.cache.get_key("k").unwrap_err();
        assert!(refused.message().contains(said), "{said} : {}", refused.message());
    }
    drop(_vars);
    let _vars = Vars::set(&[("API_MAKER", "off")]);
    let off = G::new(GOptions {
        url: Some("http://127.0.0.1:9".to_owned()),
        key: Some("k".to_owned()),
        ..GOptions::default()
    });
    assert!(off.sys.cache.get_key("k").unwrap_err().message().contains("API_MAKER=off"));
}

/// The module `am` makes the calls of g.sys of the runner of JavaScript, every one and no other (clients/g_library.py),
/// as a module of this crate.
#[test]
fn the_module_am_makes_the_calls_of_the_runner() {
    let clients = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    match std::process::Command::new("python3").arg(clients.join("g_library.py")).arg("check").output() {
        Ok(done) => assert!(
            done.status.success(),
            "python3 clients/g_library.py check : {}{}",
            String::from_utf8_lossy(&done.stdout),
            String::from_utf8_lossy(&done.stderr)
        ),
        Err(_) => eprintln!("no python3 : python3 clients/g_library.py check"),
    }
    for name in ["mod.rs", "typed.rs"] {
        let text = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/am").join(name)).unwrap();
        assert!(!text.contains("#[macro_export]"), "src/am/{name} : the macros stay inside the module");
        assert!(!text.contains("crate::G") || name == "mod.rs", "src/am/{name} : a path of the crate is the module's");
    }
}

#[test]
fn g_is_one_for_the_app_and_calls_from_any_thread() {
    fn shared<T: Send + Sync>(_: &T) {}
    let fake = Fake::new(|_, _| ok(json!(4)));
    let g = Arc::new(remote(&fake));
    shared(&*g);
    let counts: Vec<i64> = (0..4)
        .map(|_| {
            let g = Arc::clone(&g);
            std::thread::spawn(move || g.sys.db.count_gen(Count::new("i", "d", "c")).unwrap())
        })
        .collect::<Vec<_>>()
        .into_iter()
        .map(|thread| thread.join().unwrap())
        .collect();
    assert_eq!(counts, [4, 4, 4, 4]);
}

#[test]
fn live_calls_of_a_real_engine() {
    let Ok(project) = std::env::var("AM_TEST_G_PROJECT") else { return };
    // The engine runs in this process, its library named by AM_ENGINE_LIBRARY : no other test changes it meanwhile.
    let _env = ENV.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let g = G::new(GOptions { project: Some(project), engine: Some("local".to_owned()), ..GOptions::default() });
    let table = "public.am_g_live_rust";
    let sql = |text: &str| {
        g.sys
            .system
            .execute_query(ExecuteQuery::new("supabase", json!({ "text": text, "values": [] })).database("postgres"))
            .unwrap()
    };
    sql(&format!("drop table if exists {table}"));
    sql(&format!(
        "create table {table} (id bigint generated always as identity primary key, name text not null, qty integer not null default 0)"
    ));
    let saved = g
        .sys
        .db
        .save_single_or_multiple_gen(Save::new(
            "supabase",
            "postgres",
            table,
            json!([{ "name": "pen", "qty": 2 }, { "name": "ink", "qty": 5 }]),
        ))
        .unwrap();
    assert_eq!(saved.rows().len(), 2);
    let rows = g
        .sys
        .db
        .get_all_gen(GetAll::new("supabase", "postgres", table).find(json!({ "qty": { "$gte": 2 } })).sort("name"))
        .unwrap();
    assert_eq!(rows.iter().map(|row| row["name"].as_str().unwrap()).collect::<Vec<_>>(), ["ink", "pen"]);
    assert_eq!(
        g.sys.db.get_all(GetAll::new("supabase", "postgres", table)).unwrap_err().code(),
        400,
        "no schema of API Maker"
    );
    sql(&format!("insert into {table} (name, qty) select 'row ' || n, n from generate_series(1, 2500) n"));
    let mut seen = 0;
    g.sys
        .db
        .get_all_by_stream_gen(GetAll::new("supabase", "postgres", table), |_| {
            seen += 1;
            Ok(())
        })
        .unwrap();
    assert_eq!(seen, 2502);
    assert_eq!(g.sys.db.count_gen(Count::new("supabase", "postgres", table)).unwrap(), 2502);
    g.sys.cache.set_key("am-g-live-rust", "kept", Some(60)).unwrap();
    assert_eq!(g.sys.cache.get_key("am-g-live-rust").unwrap(), Some("kept".to_owned()));
    sql(&format!("drop table if exists {table}"));
}
