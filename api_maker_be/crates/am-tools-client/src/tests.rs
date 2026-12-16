//! The client against programs of these tests, served on a thread ([`Reach::Here`]) : the frames, the asks at once,
//! the end of an idle program, the patience. The real program (`am_tools`) is tested in its own
//! crate, in a process of its own.

#![allow(clippy::expect_used, reason = "a test says what it expects")]

use std::io::{Read, Write};

use super::*;

/// A program which compiles by saying what it was given (`compiled:<code>`, after `sleep:<ms>;` that long), makes an
/// image smaller by turning its bytes round, and answers a library with the arguments it was given.
fn fake(input: Box<dyn Read + Send>, output: Box<dyn Write + Send>) {
    serve_like(input, output, PROTOCOL);
}

/// A program of another protocol.
fn of_another_protocol(input: Box<dyn Read + Send>, output: Box<dyn Write + Send>) {
    serve_like(input, output, PROTOCOL + 1);
}

/// A program which ends at once, without a word.
fn mute(_: Box<dyn Read + Send>, _: Box<dyn Write + Send>) {}

fn serve_like(mut input: Box<dyn Read + Send>, output: Box<dyn Write + Send>, protocol: u32) {
    let output = Arc::new(Mutex::new(output));
    let hello = FromProgram::Hello { protocol, version: "test".to_owned(), pid: std::process::id() };
    wire::write_frame(&mut *output.lock(), &hello, b"").expect("hello");
    while let Ok(Some((head, body))) = wire::read_frame(&mut input) {
        match serde_json::from_slice::<ToProgram>(&head).expect("a message") {
            ToProgram::Ask { id, ask } => {
                let output = Arc::clone(&output);
                std::thread::spawn(move || {
                    let (answer, body) = match ask {
                        Ask::Compile { code } => {
                            if let Some(rest) = code.strip_prefix("sleep:")
                                && let Some((ms, _)) = rest.split_once(';')
                            {
                                std::thread::sleep(Duration::from_millis(ms.parse().expect("milliseconds")));
                            }
                            (
                                Answer::Compiled {
                                    made: Ok(Compiled { code: format!("compiled:{code}"), map: String::new() }),
                                },
                                Vec::new(),
                            )
                        }
                        Ask::Compress { .. } => {
                            let mut turned = body;
                            turned.reverse();
                            let made = am_images::Compressed {
                                bytes: Vec::new(),
                                format: am_images::Format::Webp,
                                width: 1,
                                height: 1,
                                before: am_images::Info {
                                    format: am_images::Format::Png,
                                    width: 1,
                                    height: 1,
                                    has_alpha: false,
                                    animated: false,
                                    lossless: true,
                                },
                                lossless: true,
                                turned: false,
                                resized: false,
                                metadata_removed: false,
                            };
                            (Answer::Compressed { made: Ok(made) }, turned)
                        }
                        Ask::Library { arguments, .. } => (Answer::Value { made: Ok(arguments) }, Vec::new()),
                        other => (Answer::Refused { why: format!("{} is not done here", other.what()) }, Vec::new()),
                    };
                    let _ = wire::write_frame(&mut *output.lock(), &FromProgram::Answer { id, answer }, &body);
                });
            }
        }
    }
}

fn tools(serve: Serve, options: Options) -> Tools {
    Tools::new(Reach::Here(serve), options)
}

#[tokio::test(flavor = "multi_thread")]
async fn an_ask_is_answered_through_the_frames() {
    let tools = tools(fake, Options::default());
    let made = tools.compile("let a = 1;").await.expect("answered").expect("compiled");
    assert_eq!(made, Compiled { code: "compiled:let a = 1;".to_owned(), map: String::new() });
    assert_eq!(tools.started(), 1);
    // What the program does not do is refused, in its words.
    let refused = tools.declarations("x").await.expect_err("refused");
    assert!(refused.0.contains("declarations is not done here"), "{refused}");
}

#[tokio::test(flavor = "multi_thread")]
async fn many_asks_at_once_share_one_program_and_each_gets_its_own_answer() {
    let tools = tools(fake, Options { at_once: 8, ..Options::default() });
    let asks: Vec<_> = (0..64)
        .map(|index| {
            let tools = tools.clone();
            tokio::spawn(async move {
                let code = format!("sleep:{};{index}", (64 - index) % 7);
                (index, tools.compile(&code).await.expect("answered").expect("compiled").code)
            })
        })
        .collect();
    for ask in asks {
        let (index, code) = ask.await.expect("ran");
        assert_eq!(code, format!("compiled:sleep:{};{index}", (64 - index) % 7));
    }
    assert_eq!(tools.started(), 1, "one program for all of them");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_idle_program_ends_and_the_next_ask_starts_another() {
    let tools = tools(fake, Options { idle: Duration::from_millis(200), ..Options::default() });
    tools.compile("1").await.expect("answered").expect("compiled");
    assert!(tools.pid().await.is_some(), "it runs");
    let until = Instant::now() + Duration::from_secs(10);
    while tools.pid().await.is_some() {
        assert!(Instant::now() < until, "the idle program did not end");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(tools.compile("2").await.expect("answered").expect("compiled").code, "compiled:2");
    assert_eq!(tools.started(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_program_which_works_is_not_ended_for_being_idle() {
    let tools = tools(fake, Options { idle: Duration::from_millis(100), ..Options::default() });
    // An ask longer than the idle time : the program is busy, not idle.
    let made = tools.compile("sleep:600;long").await.expect("answered").expect("compiled");
    assert_eq!(made.code, "compiled:sleep:600;long");
    assert_eq!(tools.started(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_library_answers_its_value() {
    let tools = tools(fake, Options::default());
    let arguments = serde_json::json!(["TypeScript", "Person", { "name": "Ann" }]);
    let value = tools.library(Library::Quicktype, "model", arguments.clone()).await.expect("answered");
    assert_eq!(value, Ok(arguments));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_image_and_what_is_made_of_it_travel_as_bodies() {
    let tools = tools(fake, Options::default());
    let image: Vec<u8> = (0..=255).collect();
    let made = tools.compress(image.clone(), &am_images::Options::default()).await.expect("answered").expect("made");
    let mut turned = image;
    turned.reverse();
    assert_eq!(made.bytes, turned);
    assert_eq!(made.format, am_images::Format::Webp);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_ask_which_takes_too_long_stops_the_program_and_the_next_one_starts_another() {
    // 120 s for a compilation, times a thousandth : 120 ms.
    let tools = tools(fake, Options { patience: 0.001, ..Options::default() });
    let late = tools.compile("sleep:2000;late").await.expect_err("not answered in time");
    assert!(late.0.contains("did not answer"), "{late}");
    assert_eq!(tools.compile("next").await.expect("answered").expect("compiled").code, "compiled:next");
    assert_eq!(tools.started(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_program_which_is_not_there_or_does_not_say_hello_is_said_to_be_so() {
    let missing = Tools::new(Reach::Program(vec![PathBuf::from("/nowhere/am_tools")]), Options::default());
    let said = missing.compile("1").await.expect_err("no program");
    assert!(said.0.contains("is not there") && said.0.contains("/nowhere/am_tools"), "{said}");
    let other = tools(of_another_protocol, Options::default()).compile("1").await.expect_err("another protocol");
    assert!(other.0.contains("speaks the protocol"), "{other}");
    let mute = tools(mute, Options::default()).compile("1").await.expect_err("no hello");
    assert!(mute.0.contains("before it said hello"), "{mute}");
}

#[test]
fn the_program_is_looked_for_where_cargo_and_the_releases_put_it() {
    let at = |path: &str| PathBuf::from(path).join(PROGRAM);
    // A release : next to the server, and nowhere else.
    assert_eq!(
        places(None, Some(std::path::Path::new("/opt/api-maker/releases/4.0.0/api_maker_be"))),
        vec![at("/opt/api-maker/releases/4.0.0")]
    );
    // A server cargo built : next to it, then the other profiles.
    assert_eq!(
        places(Some(PathBuf::from("/named/am_tools")), Some(std::path::Path::new("/r/target/fast/api_maker_be"))),
        vec![PathBuf::from("/named/am_tools"), at("/r/target/fast"), at("/r/target/release"), at("/r/target/debug")]
    );
    // A test : the folder of its profile, not `deps`.
    assert_eq!(
        places(None, Some(std::path::Path::new("/r/target/debug/deps/am_core-0123"))),
        vec![at("/r/target/debug"), at("/r/target/fast"), at("/r/target/release")]
    );
    assert!(places(None, None).is_empty());
}

/// The program is started on the runtime of the tools, not on the one of its first asker : an asker whose runtime ends
/// (a test, a request's own runtime) leaves it to the next ones.
#[test]
fn the_program_outlives_the_runtime_of_its_first_asker() {
    let tools = tools(fake, Options::default());
    let ask = |tools: &Tools, code: &str| {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("a runtime");
        let made = runtime.block_on(tools.compile(code)).expect("answered").expect("compiled");
        drop(runtime);
        made.code
    };
    assert_eq!(ask(&tools, "first"), "compiled:first");
    assert_eq!(ask(&tools, "second"), "compiled:second");
    assert_eq!(tools.started(), 1, "the program of the first asker answered the second");
}

/// An asker whose runtime has neither timers nor a reactor (a thread which blocks on one ask) is answered all the
/// same : the program, its frames and the time of the ask are kept on the runtime of the tools.
#[test]
fn an_asker_without_timers_is_answered() {
    let tools = tools(fake, Options::default());
    let runtime = tokio::runtime::Builder::new_current_thread().build().expect("a bare runtime");
    let made = runtime.block_on(tools.compile("bare")).expect("answered").expect("compiled");
    assert_eq!(made.code, "compiled:bare");
}

/// A program which loaded what takes seconds to load (a library) is kept for its longer idle time ; one which only
/// compiled ends after the short one.
#[tokio::test(flavor = "multi_thread")]
async fn a_program_which_loaded_a_library_is_kept_longer() {
    let options =
        Options { idle: Duration::from_millis(150), idle_loaded: Duration::from_millis(1500), ..Options::default() };
    let tools = tools(fake, options);
    let made = tools.library(Library::Postman, "languageList", serde_json::json!([])).await.expect("answered");
    assert_eq!(made, Ok(serde_json::json!([])));
    tokio::time::sleep(Duration::from_millis(700)).await;
    assert!(tools.pid().await.is_some(), "kept past the short idle time");
    let until = Instant::now() + Duration::from_secs(10);
    while tools.pid().await.is_some() {
        assert!(Instant::now() < until, "the loaded program did not end");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(tools.started(), 1);
}
