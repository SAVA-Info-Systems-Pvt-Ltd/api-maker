//! The tests of the library which need no project : the functions of C, called as a client calls them. The engine of a
//! real project in the process is `tests/live.rs`.

use std::ffi::c_void;
use std::sync::{Arc, mpsc};
use std::time::Duration;

use am_core::supabase::{Context, realtime};

use crate::c::{self, AmBytes};
use crate::{pieces, wire};

/// The bytes the library gave, copied out and given back.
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

#[test]
fn the_version_and_the_build_are_said() {
    assert_eq!(c::am_engine_abi(), c::ABI);
    // SAFETY: a text of the library ended by a zero byte.
    let build = unsafe { std::ffi::CStr::from_ptr(c::am_engine_build()) }.to_string_lossy().into_owned();
    assert_eq!(build, am_build::BUILD);
}

#[test]
fn an_engine_is_opened_for_a_folder_of_a_project_only() {
    let why = open("not json").expect_err("refused");
    assert!(why.contains("no JSON"), "{why}");
    let why = open("{}").expect_err("refused");
    assert!(why.contains("no project folder"), "{why}");
    let why = open(r#"{"project":"/no/such/folder/api_maker"}"#).expect_err("refused");
    assert!(why.contains("/no/such/folder"), "{why}");
    let empty = tempfile::tempdir().expect("a folder");
    let why = open(&serde_json::json!({ "project": empty.path() }).to_string()).expect_err("refused");
    assert!(why.contains("no config.toml"), "{why}");
    let why = open(&serde_json::json!({ "project": empty.path(), "listen": "yes" }).to_string()).expect_err("refused");
    assert!(why.contains("listen"), "{why}");
    let why = open(&serde_json::json!({ "project": empty.path(), "log": "loud" }).to_string()).expect_err("refused");
    assert!(why.contains("log"), "{why}");
}

#[test]
fn a_project_which_can_not_start_says_why_to_every_request() {
    let folder = tempfile::tempdir().expect("a folder");
    let project = folder.path().join("api_maker");
    std::fs::create_dir_all(&project).expect("made");
    // No Redis is named, and the environment of the test names none.
    std::fs::write(
        project.join("config.toml"),
        "[project]\nname = \"nothing\"\n\n[db]\nurl = \"postgresql://127.0.0.1:1/x\"\n",
    )
    .expect("written");
    let options = serde_json::json!({ "project": project, "log": "off" });
    let engine = open(&options.to_string()).expect("opened : it starts beside the test");
    let mut error = AmBytes::none();
    // SAFETY: a place for bytes.
    let waited = unsafe { c::am_engine_wait(engine, 30_000, &raw mut error) };
    let why = String::from_utf8_lossy(&taken(error)).into_owned();
    assert_eq!(waited, -1, "{why}");
    assert!(why.contains("could not start"), "{why}");
    let head = wire::write_request("GET", "/rest/v1/notes", &[]);
    let mut answer = AmBytes::none();
    // SAFETY: bytes of this test, and a place for bytes.
    unsafe { c::am_engine_fetch_wait(engine, head.as_ptr(), head.len(), std::ptr::null(), 0, &raw mut answer) };
    let answer = wire::read_answer(&taken(answer)).expect("an answer");
    assert_eq!(answer.status, 503);
    assert!(String::from_utf8_lossy(&answer.body).contains("could not start"));
    let call = "db.getAll";
    let mut answer = AmBytes::none();
    // SAFETY: bytes of this test, and a place for bytes.
    unsafe { c::am_engine_sys_wait(engine, call.as_ptr(), call.len(), std::ptr::null(), 0, 0, &raw mut answer) };
    let answer = wire::read_answer(&taken(answer)).expect("an answer");
    assert_eq!(answer.status, 503);
    let said: serde_json::Value = serde_json::from_slice(&answer.body).expect("json");
    assert_eq!(said["ok"], false);
    c::am_engine_close(engine, 1_000);
    // Closed : the number names nothing any more.
    let mut error = AmBytes::none();
    // SAFETY: a place for bytes.
    assert_eq!(unsafe { c::am_engine_wait(engine, 0, &raw mut error) }, -1);
    assert!(String::from_utf8_lossy(&taken(error)).contains("no engine"));
}

#[test]
fn what_names_no_engine_is_answered_and_not_lost() {
    let head = wire::write_request("GET", "/rest/v1/notes", &[]);
    let mut answer = AmBytes::none();
    // SAFETY: bytes of this test, and a place for bytes.
    unsafe { c::am_engine_fetch_wait(u64::MAX - 1, head.as_ptr(), head.len(), std::ptr::null(), 0, &raw mut answer) };
    let answer = wire::read_answer(&taken(answer)).expect("an answer");
    assert_eq!(answer.status, 503);
    // A queue gets the answer of a request to no engine too.
    let queue = c::am_engine_queue();
    // SAFETY: bytes of this test ; no function.
    let sent = unsafe {
        c::am_engine_fetch(
            u64::MAX - 1,
            head.as_ptr(),
            head.len(),
            std::ptr::null(),
            0,
            queue,
            None,
            std::ptr::null_mut(),
            9,
        )
    };
    assert_eq!(sent, 1);
    let (mut id, mut answer) = (0_u64, AmBytes::none());
    // SAFETY: places for a number and for bytes.
    assert_eq!(unsafe { c::am_engine_take(queue, 10_000, &raw mut id, &raw mut answer) }, 1);
    assert_eq!(id, 9);
    assert_eq!(wire::read_answer(&taken(answer)).expect("an answer").status, 503);
    // Neither a function nor a queue : nothing is sent.
    // SAFETY: bytes of this test.
    let sent = unsafe {
        c::am_engine_fetch(
            u64::MAX - 1,
            head.as_ptr(),
            head.len(),
            std::ptr::null(),
            0,
            0,
            None,
            std::ptr::null_mut(),
            1,
        )
    };
    assert_eq!(sent, 0);
    // A stream nobody kept ends at once ; a socket nobody opened takes nothing.
    let mut piece = AmBytes::none();
    // SAFETY: a place for bytes.
    unsafe { c::am_engine_next_wait(u64::MAX - 2, &raw mut piece) };
    assert_eq!(taken(piece), [wire::END]);
    // SAFETY: bytes of this test.
    assert_eq!(unsafe { c::am_engine_send(u64::MAX - 2, 0, b"x".as_ptr(), 1) }, 0);
    c::am_engine_drop(u64::MAX - 2);
    c::am_engine_queue_close(queue);
    let mut answer = AmBytes::none();
    // SAFETY: places for a number and for bytes.
    assert_eq!(unsafe { c::am_engine_take(queue, 0, &raw mut id, &raw mut answer) }, -1, "the queue is closed");
    // SAFETY: as above.
    assert_eq!(unsafe { c::am_engine_poll(queue, &raw mut id, &raw mut answer) }, -1);
    assert_eq!(c::am_engine_signal(queue), -1);
}

#[test]
fn a_function_of_the_app_is_handed_the_answer_on_a_thread_of_the_engine() {
    unsafe extern "C" fn done(context: *mut c_void, id: u64, answer: *const u8, len: usize) {
        // SAFETY: the sender this test gave as the context, and the bytes of the answer while this runs.
        let (sender, answer) =
            unsafe { (&*context.cast::<mpsc::Sender<(u64, Vec<u8>)>>(), std::slice::from_raw_parts(answer, len)) };
        let _ = sender.send((id, answer.to_vec()));
    }
    let (sender, answers) = mpsc::channel::<(u64, Vec<u8>)>();
    // Kept for good : the function can still be inside `send` when its answer is here and this test ends.
    let sender: &'static mpsc::Sender<(u64, Vec<u8>)> = Box::leak(Box::new(sender));
    let context = std::ptr::from_ref(sender).cast_mut().cast::<c_void>();
    let call = "db.getAll";
    // SAFETY: bytes of this test, the function above and its context, which nothing frees.
    let sent = unsafe {
        c::am_engine_sys(u64::MAX - 1, call.as_ptr(), call.len(), b"[]".as_ptr(), 2, 0, 0, Some(done), context, 77)
    };
    assert_eq!(sent, 1);
    let (id, answer) = answers.recv_timeout(Duration::from_secs(10)).expect("answered");
    assert_eq!(id, 77);
    let answer = wire::read_answer(&answer).expect("an answer");
    assert_eq!(answer.status, 503);
    let said: serde_json::Value = serde_json::from_slice(&answer.body).expect("json");
    assert_eq!(said["errors"][0]["code"], 503);
}

#[test]
fn a_queue_of_the_app_is_taken_from_by_a_thread_or_polled_by_a_loop() {
    let queue = c::am_engine_queue();
    let head = wire::write_request("GET", "/x", &[]);
    for id in 1..=50 {
        // SAFETY: bytes of this test ; no function.
        let sent = unsafe {
            c::am_engine_fetch(
                u64::MAX - 1,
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
    let mut seen = Vec::new();
    while seen.len() < 50 {
        let (mut id, mut answer) = (0_u64, AmBytes::none());
        // SAFETY: places for a number and for bytes.
        let taken_one = unsafe { c::am_engine_take(queue, 10_000, &raw mut id, &raw mut answer) };
        assert_eq!(taken_one, 1, "{} answers came", seen.len());
        drop(taken(answer));
        seen.push(id);
    }
    seen.sort_unstable();
    assert_eq!(seen, (1..=50).collect::<Vec<_>>(), "every answer, once");
    let (mut id, mut answer) = (0_u64, AmBytes::none());
    // SAFETY: places for a number and for bytes.
    assert_eq!(unsafe { c::am_engine_poll(queue, &raw mut id, &raw mut answer) }, 0, "none waits");
    #[cfg(unix)]
    assert!(c::am_engine_signal(queue) >= 0);
    c::am_engine_queue_close(queue);
}

/// A channel of an app ends as its token does, though the app says nothing meanwhile.
#[tokio::test]
async fn a_channel_ends_with_its_token() {
    let folder = tempfile::tempdir().expect("a folder");
    let own = folder.path().join("api_maker");
    std::fs::create_dir_all(&own).expect("the folder of the project");
    let settings =
        "[project]\nname = \"ends\"\n\n[db]\nurl = \"postgresql://postgres:postgres@127.0.0.1:1/postgres\"\n";
    std::fs::write(own.join("config.toml"), settings).expect("its settings");
    let context = Arc::new(Context::of_folder(&own, &|_| None).expect("a project"));
    let now = std::time::UNIX_EPOCH.elapsed().expect("a time").as_secs().cast_signed();
    let query = format!("apikey={}&vsn=2.0.0", context.keys.anon_key);
    let headers = [("host".to_owned(), "127.0.0.1".to_owned())];
    let Ok((socket, outbox)) = realtime::Socket::open(&context, &query, &headers, now) else { panic!("a socket") };
    let (commands, stream) = pieces::socket(socket, outbox);
    let id = pieces::keep(stream, None);
    let claims = serde_json::json!({ "role": "authenticated", "exp": now + 1 });
    let token = am_crypto::jws::sign_hs256(claims.as_object().expect("claims"), context.keys.jwt_secret.as_bytes());
    let join = format!(r#"["1","1","realtime:a","phx_join",{{"config":{{}},"access_token":"{token}"}}]"#);
    commands.send(pieces::Command::Text(join)).expect("the socket listens");
    let mut said = String::new();
    while !said.contains("phx_close") {
        let piece = tokio::time::timeout(Duration::from_secs(10), pieces::next(id)).await;
        said.push_str(&String::from_utf8_lossy(&piece.expect("the channel ends by itself")));
    }
    assert!(said.contains("Token has expired"), "{said}");
}
