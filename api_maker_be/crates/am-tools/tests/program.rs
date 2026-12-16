//! The program `am_tools` in a process of its own, asked by the client of the server (`am-tools-client`) : what each
//! ask answers is what the compilers and the libraries answer in a process, an idle program ends, and a program which
//! crashes takes no other ask with it.

#![allow(clippy::expect_used, reason = "a test says what it expects")]

use std::path::PathBuf;
use std::time::{Duration, Instant};

use am_tools_client::{Library, Options, Reach, Tools};
use serde_json::json;

fn program() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_am_tools"))
}

fn tools(options: Options) -> Tools {
    Tools::new(Reach::Program(vec![program()]), options)
}

/// Whether a process runs.
fn runs(pid: u32) -> bool {
    std::process::Command::new("kill")
        .args(["-0", &pid.to_string()])
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

#[tokio::test(flavor = "multi_thread")]
async fn every_ask_is_answered_as_the_compilers_answer_in_a_process() {
    let tools = tools(Options::default());
    let code = "import * as T from 'types';\nexport class A { b = 1; }\nconst x: number = 1;\n";
    let made = tools.compile(code).await.expect("answered").expect("compiled");
    let here = am_tsc::to_javascript(code).expect("compiled here");
    assert_eq!((made.code, made.map), (here.code.clone(), here.map.clone()), "the same bytes");
    // The JavaScript of a save carries whether it is lean, after its last line : the code itself is the same bytes.
    let to_run = tools.compile_to_run(code).await.expect("answered").expect("compiled");
    let verdict = am_code::lean::Verdict::of(am_parse::lean::lean(&here.code));
    assert_eq!(
        (to_run.code.as_str(), to_run.map.as_str()),
        (am_code::lean::seal(&here.code, &verdict).as_str(), here.map.as_str())
    );
    assert!(to_run.code.starts_with(&here.code), "the same bytes, and the seal");
    assert_eq!(am_code::lean::unseal(&to_run.code), Some(verdict));
    // What the server is told of code is what the parser finds in a process.
    let javascript = "\"use strict\";\nasync function main(g) {\n    g.req.body.a = 1;\n}\nmodule.exports = main;\n";
    let lean = tools.lean(javascript).await.expect("answered");
    assert_eq!(lean, am_code::lean::Verdict::of(am_parse::lean::lean(javascript)));
    assert!(lean.lean().is_some_and(|lean| lean.makes_no_promise), "{lean:?}");
    assert!(tools.lean("module.exports = new Date();").await.expect("answered").lean().is_none());
    assert!(tools.is_variable_name("users").await.expect("answered"));
    assert!(!tools.is_variable_name("a b").await.expect("answered"));
    let hook = "if (g.req.isApiRequestFromUser) { g.req.query.find = { ...g.req.query.find, user: g.req.auth.authAMDB._id }; }";
    assert_eq!(tools.analyze_hook(hook).await.expect("answered"), am_parse::hooks::analyze(hook));
    let schema = "let schema = { a: EType.string };\nmodule.exports = { schema };";
    let columns =
        vec![am_code::schema::Column { name: "a".to_owned(), etype: "number".to_owned(), ..Default::default() }];
    let differences = vec![am_code::schema::Settle { field: "a".to_owned(), what: "type".to_owned() }];
    let patched = tools.patch_schema(schema, columns.clone(), differences.clone(), Vec::new()).await.expect("answered");
    assert_eq!(patched, am_parse::schema::patched(schema, &columns, &differences, &[]));
    assert!(patched.expect("a patch").code.contains("a: EType.number"));
    let marked = tools.compile_marked(code).await.expect("answered").expect("compiled");
    assert_eq!(marked.code, am_tsc::to_marked_javascript(code).expect("compiled here").code);
    // What does not compile says so in the words of the compiler.
    let refused = tools.compile("let a = ;").await.expect("answered").expect_err("no JavaScript");
    assert_eq!(Some(refused), am_tsc::to_javascript("let a = ;").err());
    let page = "export const config = { methods: ['GET'] };\nexport default function Page() { return <p>Hi</p>; }\n";
    let compiled = tools.compile_page("pages/index.tsx", page).await.expect("answered").expect("compiled");
    let here = am_tsc::ssr::compile("pages/index.tsx", page).expect("compiled here");
    assert_eq!((compiled.code, compiled.map, compiled.facts), (here.code, here.map, here.facts));
    let declared = tools.declarations("export function twice(x: number) { return x * 2; }\n").await.expect("answered");
    assert_eq!(declared.expect("declarations"), "export declare function twice(x: number): number;\n");
    assert_eq!(tools.non_text("5").await.expect("answered"), am_tsc::error_of_non_text("5"));
    let model = tools
        .library(Library::Quicktype, "model", json!(["TypeScript", "Person", { "name": "Ann", "age": 7 }]))
        .await
        .expect("answered")
        .expect("a model");
    assert_eq!(model, json!(["export interface Person {", "    name: string;", "    age:  number;", "}", ""]));
    let languages = tools.library(Library::Postman, "languageList", json!([])).await.expect("answered");
    assert_eq!(languages.expect("the languages").as_array().map(Vec::len), Some(35));
    // What a library throws is its message.
    let thrown = tools.library(Library::Quicktype, "model", json!(["Klingon", "A", {}])).await.expect("answered");
    assert!(thrown.is_err(), "{thrown:?}");
    assert_eq!(tools.started(), 1, "one program for all of them");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_image_is_made_smaller_in_the_program() {
    let mut png = Vec::new();
    let image = image::RgbImage::from_fn(64, 48, |x, y| image::Rgb([(x * 4) as u8, (y * 5) as u8, 128]));
    image.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).expect("a PNG");
    let options = am_images::Options { target: am_images::Target::Webp, max_width: Some(32), ..Default::default() };
    let tools = tools(Options::default());
    let made = tools.compress(png.clone(), &options).await.expect("answered").expect("made smaller");
    let here = am_images::compress(&png, &options).expect("made here");
    assert_eq!(made, here, "the same image, its bytes included");
    assert_eq!((made.width, made.height, made.format), (32, 24, am_images::Format::Webp));
    // Why an image is not made smaller crosses with its kind.
    let gif = b"GIF89a\x01\x00\x01\x00\x00\x00\x00;".to_vec();
    let refused = tools.compress(gif, &am_images::Options::default()).await.expect("answered");
    assert!(
        matches!(refused, Err(am_images::Error::NotWritten(am_images::Format::Gif) | am_images::Error::Decode(_))),
        "{refused:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_idle_program_ends_with_its_process() {
    let tools = tools(Options { idle: Duration::from_millis(300), ..Options::default() });
    tools.compile("let a = 1;").await.expect("answered").expect("compiled");
    let pid = tools.pid().await.expect("a program runs");
    assert!(runs(pid));
    let until = Instant::now() + Duration::from_secs(30);
    while runs(pid) {
        assert!(Instant::now() < until, "the idle program {pid} did not end");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(tools.pid().await.is_none());
    tools.compile("let b = 2;").await.expect("answered").expect("compiled");
    assert_eq!(tools.started(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_program_ends_when_the_server_lets_it_go() {
    let tools = tools(Options::default());
    tools.compile("let a = 1;").await.expect("answered").expect("compiled");
    let pid = tools.pid().await.expect("a program runs");
    drop(tools);
    let until = Instant::now() + Duration::from_secs(30);
    while runs(pid) {
        assert!(Instant::now() < until, "the program {pid} outlived its server");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_crash_fails_only_the_ask_which_crashes_the_program() {
    const CRASH: &str = "__the_tools_crash_here__";
    // An optimised program never crashes on purpose (`AM_TOOLS_TEST_ABORT` is read by a build for testing only).
    if !cfg!(debug_assertions) {
        return;
    }
    let tools = tools(Options {
        environment: vec![("AM_TOOLS_TEST_ABORT".to_owned(), CRASH.to_owned())],
        ..Options::default()
    });
    // The program loads the compiler of TypeScript (seconds, in a build which is not optimised) when the ask which
    // crashes it comes.
    let declarations = {
        let tools = tools.clone();
        tokio::spawn(async move { tools.declarations("export function twice(x: number) { return x * 2; }\n").await })
    };
    tokio::time::sleep(Duration::from_millis(200)).await;
    let crashed = tools.compile(&format!("let a = '{CRASH}';")).await.expect_err("it crashes the program");
    assert!(crashed.0.contains("stopped") && crashed.0.contains("again"), "{crashed}");
    let declared = declarations.await.expect("ran").expect("answered by a new program").expect("declarations");
    assert_eq!(declared, "export declare function twice(x: number): number;\n");
    // The asks after it find a program which works.
    tools.compile("let b = 2;").await.expect("answered").expect("compiled");
    // The program which crashed, then one for each of the two asks it had, each alone : the declarations, then the
    // crash (which ends the second, and the compilation after it starts a third), or the crash first (the second
    // ends with it, the declarations and the compilation after it share the third).
    assert_eq!(tools.started(), 3);
}

#[test]
fn the_program_says_its_version() {
    let output = std::process::Command::new(program()).arg("--version").output().expect("it runs");
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), format!("am_tools {}", env!("CARGO_PKG_VERSION")));
}

/// A program an archive left without the right to run is given it back, and runs.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn a_program_which_lost_its_right_to_run_gets_it_back() {
    use std::os::unix::fs::PermissionsExt as _;
    let folder = std::env::temp_dir().join(format!("am-tools-test-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("a folder");
    let copy = folder.join("am_tools");
    std::fs::copy(program(), &copy).expect("copied");
    std::fs::set_permissions(&copy, std::fs::Permissions::from_mode(0o644)).expect("no right to run");
    let tools = Tools::new(Reach::Program(vec![copy.clone()]), Options::default());
    let made = tools.compile("let a: number = 1;").await.expect("answered").expect("compiled");
    assert!(made.code.contains("let a = 1;"), "{}", made.code);
    assert_eq!(std::fs::metadata(&copy).expect("there").permissions().mode() & 0o777, 0o755);
    drop(tools);
    let _ = std::fs::remove_dir_all(&folder);
}
