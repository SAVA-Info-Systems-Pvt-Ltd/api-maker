//! The runner of JavaScript with a real Node.js, Bun and Deno : code is run, `g` is what the code of an account
//! expects, and what `g.sys` is asked for comes back to this process.
//!
//! Every test runs once for each runtime (`code_gets_the_request…::node`, `…::bun`, `…::deno`), and does nothing on
//! a machine without that runtime.

#![expect(clippy::expect_used, reason = "a test states what it expects")]

use std::borrow::Cow;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use am_sandbox::native::{Options, Runner};
use am_sandbox::{
    Called, Calls, Code, Error, Family, Job, Launch, NoCalls, Package, Ran, Registry, Runtime, Runtimes, There, Wrong,
};
use bson::{Bson, Document, bson, doc};
use futures_util::future::BoxFuture;

mod common;

const ADMIN: &str = "608ea15e890e0c4d20101a4d";

/// Whether this machine has the program of a runtime.
fn installed(runtime: &dyn Runtime) -> bool {
    std::process::Command::new(runtime.native_program())
        .arg("--version")
        .output()
        .is_ok_and(|output| output.status.success())
}

/// A runner of a runtime in a folder of its own. `None` on a machine without the runtime.
async fn runner(runtime: &dyn Runtime) -> Option<Runner> {
    runner_below(runtime, "").await
}

/// [`runner`], in a folder of this name in its own.
async fn runner_below(runtime: &dyn Runtime, name: &str) -> Option<Runner> {
    if !installed(runtime) {
        return None;
    }
    let folder = common::folder("test").join(name);
    let home = folder.join("runners");
    Runtimes::built_in().install(&home).expect("the files of the runner");
    let options =
        Options { temp: Some(folder.join("work")), working_folder: Some(folder.join("work")), ..Options::default() };
    Some(Runner::start(runtime, &home, &options).await.expect("a runner"))
}

/// Each test of the list once for each runtime of JavaScript : a module of the name of the test with a test of each
/// runtime.
macro_rules! on_every_runtime {
    ($($test:ident),* $(,)?) => {
        $(
            mod $test {
                #[tokio::test]
                async fn node() {
                    if let Some(runner) = super::runner(&am_sandbox::Node).await {
                        super::$test(runner).await;
                    }
                }

                #[tokio::test]
                async fn bun() {
                    if let Some(runner) = super::runner(&am_sandbox::Bun).await {
                        super::$test(runner).await;
                    }
                }

                #[tokio::test]
                async fn deno() {
                    if let Some(runner) = super::runner(&am_sandbox::Deno).await {
                        super::$test(runner).await;
                    }
                }
            }
        )*
    };
}

/// What its account allows holds for code on Deno, and the runner itself works with nothing allowed : it reads its own
/// files, writes the utility classes, runs code and says what it is.
#[tokio::test]
async fn deno_does_what_its_account_allows_and_nothing_else() {
    use am_sandbox::How;
    use am_sandbox::permissions::{Allowed, Kind, Permissions};

    if !installed(&am_sandbox::Deno) {
        return;
    }
    const CODE: &str = "const Tax = require('utils/Tax');\nconst said = async (run) => { try { return await run(); } catch (e) { return e.name; } };\nmodule.exports = async g => ({\n  tax: Tax.of(200),\n  net: await said(() => fetch(`http://127.0.0.1:${g.req.body.port}/`).then(() => 'answered')),\n  other: await said(() => fetch(`http://127.0.0.2:${g.req.body.port}/`).then(() => 'answered')),\n  read: await said(() => require('fs').readFileSync('/etc/hosts', 'utf8').length > 0),\n  write: await said(() => require('fs').writeFileSync('/am-not-allowed', 'x')),\n  run: await said(() => new Deno.Command('ls', { clearEnv: true, env: { PATH: '/bin:/usr/bin' } }).outputSync().code),\n  env: process.env.HOME === undefined,\n});";
    // A port nothing listens on : a request which is allowed fails there, one which is not is never made.
    let port = std::net::TcpListener::bind("127.0.0.1:0").and_then(|free| free.local_addr()).expect("a port").port();
    let folder = common::folder("test");
    let home = folder.join("runners");
    let work = folder.join("work");
    let options = Options { temp: Some(work.clone()), working_folder: Some(work), ..Options::default() };
    let answered = async |said: &Permissions| {
        let how = How { permissions: Some(said), ..How::default() };
        let runner = Runner::start_in(&am_sandbox::Deno, &home, &options, None, None, None, &[], None, how)
            .await
            .expect("the runner works with what it is left");
        assert!(runner.runtime().starts_with("deno "), "{}", runner.runtime());
        let mut asked = job(vec![code(CODE)], doc! { "body": { "port": i32::from(port) } });
        let tax = "module.exports = { of: total => total * 0.2 };";
        asked.classes = Some(vec![doc! { "name": "Tax", "folderPath": "utils/", "utilityClassCodeJS": tax }]);
        let ran = runner.run(&asked, Arc::new(NoCalls), Some(Duration::from_secs(20))).await.expect("a run");
        assert_eq!(errors(&ran), []);
        ran.res.get_document("output").expect("an answer").clone()
    };
    let mut nothing = Permissions::default();
    for kind in Kind::ALL {
        nothing.set(kind, Allowed::Nothing);
    }
    let refused = "NotCapable";
    let said = answered(&nothing).await;
    assert_eq!(
        said,
        doc! { "tax": 40, "net": refused, "other": refused, "read": refused, "write": refused, "run": refused, "env": true }
    );
    // One host, one file and one program : each allows itself alone. (The program gets an environment of its own : cargo
    // gives its tests a path of libraries, with which Deno starts no program unless every one is allowed.)
    let mut some = nothing.clone();
    some.set(Kind::Net, Allowed::Only(vec![format!("127.0.0.1:{port}")]));
    some.set(Kind::Read, Allowed::Only(vec!["/etc/hosts".to_owned()]));
    some.set(Kind::Run, Allowed::Only(vec!["ls".to_owned()]));
    some.set(Kind::Env, Allowed::Everything);
    let said = answered(&some).await;
    assert_eq!(
        said,
        doc! { "tax": 40, "net": "TypeError", "other": refused, "read": true, "write": refused, "run": 0, "env": false }
    );
}

/// The runner knows a utility class of an account by its folder (`temp` of the ones it works in). Its own files are none
/// when the server is in a folder which is called so.
#[tokio::test]
async fn a_runner_works_below_a_folder_called_temp() {
    for runtime in [&am_sandbox::Node as &dyn Runtime, &am_sandbox::Bun, &am_sandbox::Deno] {
        let Some(runner) = runner_below(runtime, "temp").await else { continue };
        let ran =
            run(&runner, vec![code("module.exports = async g => require('path').basename('/a/b');")], doc! {}).await;
        assert_eq!(errors(&ran), [], "{}", runtime.name());
        assert_eq!(ran.res.get("output"), Some(&bson!("b")), "{}", runtime.name());
    }
}

fn code(text: &str) -> Code {
    Code { api_category: "INSTANCES".to_owned(), code: text.into(), ..Code::default() }
}

fn job(codes: Vec<Code>, req: Document) -> Job {
    Job {
        admin: ADMIN.to_owned(),
        admin_path: "test".to_owned(),
        codes,
        req,
        res: doc! { "errors": [] },
        classes: None,
        classes_version: None,
        plain: false,
        kept: Vec::new(),
        keeps_output: false,
    }
}

async fn run(runner: &Runner, codes: Vec<Code>, req: Document) -> Ran {
    runner.run(&job(codes, req), Arc::new(NoCalls), Some(Duration::from_secs(20))).await.expect("a run")
}

fn errors(ran: &Ran) -> Vec<Document> {
    ran.res
        .get_array("errors")
        .map(|errors| errors.iter().filter_map(|error| error.as_document().cloned()).collect())
        .unwrap_or_default()
}

async fn code_gets_the_request_and_what_it_returns_is_the_output(runner: Runner) {
    // The runner says which runtime runs it, and its version.
    assert!(
        ["node v", "bun ", "deno "].iter().any(|start| runner.runtime().starts_with(start)),
        "{}",
        runner.runtime()
    );

    let ran = run(
        &runner,
        vec![code("async function main(g) { return { sum: g.req.body.a + 1, path: g.req.params.apiPath }; }\nmodule.exports = main;")],
        doc! { "body": { "a": 1 }, "params": { "apiPath": "test" } },
    )
    .await;
    assert_eq!(ran.res.get("output"), Some(&bson!({ "sum": 2, "path": "test" })));
    assert_eq!(ran.res.get("isReturnByUser"), Some(&Bson::Boolean(true)));
    assert_eq!(errors(&ran), []);
    // Nothing of the request was changed : only the parts `g.req` always has, which were not there, are new.
    assert_eq!(ran.req, doc! { "query": {}, "headers": {} });
}

async fn only_what_the_code_changed_of_the_request_comes_back(runner: Runner) {
    let ran = run(
        &runner,
        vec![code(
            "module.exports = async g => {\n g.req.query.find.owner = 5;\n g.req.added = [1];\n g.res.headers = { 'X-One': 'a' };\n g.res.statusCode = 201;\n};",
        )],
        doc! { "body": { "kept": true }, "query": { "find": {} }, "params": {}, "headers": { "x": "y" } },
    )
    .await;
    assert_eq!(ran.req, doc! { "query": { "find": { "owner": 5 } }, "added": [1] });
    // Nothing was returned : the API runs. The names of headers are in small letters.
    assert_eq!(ran.res.get("output"), None);
    assert_eq!(ran.res.get("isReturnByUser"), None);
    assert_eq!(ran.res.get("headers"), Some(&bson!({ "x-one": "a" })));
    assert_eq!(ran.res.get("statusCode"), Some(&bson!(201)));
    // The parts `g` always has.
    assert_eq!(ran.res.get("shared"), Some(&bson!({})));
    assert_eq!(ran.res.get("logs"), Some(&bson!([])));
    assert_eq!(ran.res.get("warnings"), Some(&bson!([])));
}

async fn values_arrive_as_what_they_are(runner: Runner) {
    let id = bson::oid::ObjectId::parse_str("60ae24c8c37cd955cc144162").expect("an id");
    let at = bson::DateTime::from_millis(1_577_934_245_678);
    let ran = run(
        &runner,
        vec![code(concat!(
            "module.exports = async g => {\n",
            " const b = g.req.body;\n",
            " return {\n",
            "  isDate: b.at instanceof Date, year: b.at.getUTCFullYear(), next: new Date(b.at.getTime() + 1),\n",
            "  id: b.id, idText: String(b.id), idKind: b.id._bsontype,\n",
            "  hasNothing: 'nothing' in b, nothing: typeof b.nothing, missing: undefined,\n",
            "  matches: b.pattern.test('Abc'), flags: b.pattern.flags,\n",
            "  bytes: Buffer.isBuffer(b.bytes) ? b.bytes.length : -1,\n",
            "  notFinite: [NaN, Infinity, -Infinity], big: 12345678901234567890n, invalid: new Date('x'),\n",
            "  fn: () => 1, list: [undefined, () => 2],\n",
            " };\n",
            "};",
        ))],
        doc! { "body": {
            "at": at, "id": id, "nothing": Bson::Undefined, "pattern": am_value::js::value::regex("^a", "i"),
            "bytes": bson::Binary { subtype: bson::spec::BinarySubtype::Generic, bytes: vec![1, 2, 3] },
        } },
    )
    .await;
    assert_eq!(errors(&ran), []);
    let output = ran.res.get_document("output").expect("an output");
    assert_eq!(output.get("isDate"), Some(&Bson::Boolean(true)));
    assert_eq!(output.get("year"), Some(&bson!(2020)));
    assert_eq!(output.get("next"), Some(&Bson::DateTime(bson::DateTime::from_millis(1_577_934_245_679))));
    assert_eq!(output.get("id"), Some(&Bson::ObjectId(id)));
    assert_eq!(output.get("idText"), Some(&bson!("60ae24c8c37cd955cc144162")));
    assert_eq!(output.get("idKind"), Some(&bson!("ObjectId")));
    assert_eq!(output.get("hasNothing"), Some(&Bson::Boolean(true)));
    assert_eq!(output.get("nothing"), Some(&bson!("undefined")));
    assert_eq!(output.get("missing"), Some(&Bson::Undefined));
    assert_eq!(output.get("matches"), Some(&Bson::Boolean(true)));
    assert_eq!(output.get("flags"), Some(&bson!("i")));
    assert_eq!(output.get("bytes"), Some(&bson!(3)));
    assert_eq!(output.get("big"), Some(&bson!("12345678901234567890")));
    assert_eq!(output.get("invalid"), Some(&Bson::Null));
    // Functions are nothing.
    assert_eq!(output.get("fn"), Some(&Bson::Undefined));
    assert_eq!(output.get("list"), Some(&Bson::Array(vec![Bson::Undefined, Bson::Undefined])));
    let not_finite = output.get_array("notFinite").expect("a list");
    assert!(matches!(not_finite[0], Bson::Double(number) if number.is_nan()));
    assert_eq!(not_finite[1..], [Bson::Double(f64::INFINITY), Bson::Double(f64::NEG_INFINITY)]);
}

/// Bytes which are the whole answer (a proxy of files : `g.res.output = Buffer.from(await answer.arrayBuffer())`) come
/// back as the bytes they are, with the kind of content and the headers the code gave the answer, in a run which is
/// plain (a sandbox) as in one which is not. So do bytes the code returns as a view of other bytes : only the bytes of
/// the view. Bytes deeper in what the code returns are what a plain run writes of a `Buffer`.
async fn bytes_which_are_the_answer_come_back_as_bytes(runner: Runner) {
    let bytes = |bytes: &[u8]| {
        Bson::Binary(bson::Binary { subtype: bson::spec::BinarySubtype::Generic, bytes: bytes.to_vec() })
    };
    let left = code(concat!(
        "module.exports = async g => {\n",
        " const picture = new Uint8Array([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0xff]);\n",
        " g.res.contentType = 'application/octet-stream';\n",
        " g.res.headers = { 'Content-Type': 'image/png', 'Cache-Control': 'no-store' };\n",
        " g.res.output = Buffer.from(picture.buffer);\n",
        "};",
    ));
    let returned = code(
        "module.exports = async g => {\n g.res.contentType = 'image/png';\n return new Uint8Array([1, 2, 3, 4]).subarray(1, 3);\n};",
    );
    for plain in [false, true] {
        let ran_as = async |code: &Code| {
            let asked = Job { plain, ..job(vec![code.clone()], doc! { "params": {} }) };
            runner.run(&asked, Arc::new(NoCalls), Some(Duration::from_secs(20))).await.expect("a run")
        };
        let ran = ran_as(&left).await;
        assert_eq!(errors(&ran), [], "plain {plain}");
        assert_eq!(ran.res.get("output"), Some(&bytes(b"\x89PNG\r\n\x1a\n\x00\xff")), "plain {plain}");
        assert_eq!(ran.res.get("isReturnByUser"), None, "plain {plain}");
        assert_eq!(ran.res.get("contentType"), Some(&bson!("application/octet-stream")), "plain {plain}");
        assert_eq!(
            ran.res.get("headers"),
            Some(&bson!({ "content-type": "image/png", "cache-control": "no-store" })),
            "plain {plain}"
        );

        let ran = ran_as(&returned).await;
        assert_eq!(errors(&ran), [], "plain {plain}");
        assert_eq!(ran.res.get("output"), Some(&bytes(&[2, 3])), "plain {plain}");
        assert_eq!(ran.res.get("isReturnByUser"), Some(&Bson::Boolean(true)), "plain {plain}");
    }
    let nested = code("module.exports = async g => ({ file: Buffer.from([1, 2]) });");
    let ran = runner
        .run(&Job { plain: true, ..job(vec![nested], doc! {}) }, Arc::new(NoCalls), Some(Duration::from_secs(20)))
        .await
        .expect("a run");
    assert_eq!(ran.res.get("output"), Some(&bson!({ "file": { "type": "Buffer", "data": [1, 2] } })));
}

/// A list a run which is not plain answers with, kept as JSON ([`Job::keeps_output`]) : the JSON this server writes of
/// the values it holds, made from the text the runner wrote without reading it into them. Whatever the values are, it
/// is what the answer read whole holds, written ; and the list as the runner wrote it reads into those values.
async fn a_list_a_run_which_is_not_plain_answers_with_is_kept_as_the_json_of_its_values(runner: Runner) {
    let id = bson::oid::ObjectId::parse_str("60ae24c8c37cd955cc144162").expect("an id");
    let text = concat!(
        "module.exports = async g => {\n",
        " const id = g.req.body.id;\n",
        " const rows = [];\n",
        " for (let i = 0; i < 40; i++) {\n",
        "  rows.push({ _id: id, n: i, name: 'row ' + i, dob: new Date(1577934245678 + i * 86400123),\n",
        "   last_update: new Date(-1 - i * 3600000), score: i / 7, tags: ['a', i], none: undefined });\n",
        " }\n",
        " rows.push({ far: new Date(253402300800000), before: new Date(-62198755200000), invalid: new Date('x'),\n",
        "  max: new Date(8.64e15), min: new Date(-8.64e15) });\n",
        " const odd = String.fromCharCode(1, 31, 127, 0x2028) + String.fromCodePoint(0x1F600);\n",
        " rows.push({ text: 'é \"q\" \\\\ \\n\\t' + odd,\n",
        "  nested: { at: new Date(0), list: [new Date(1), undefined, null, NaN, -Infinity] },\n",
        "  missing: undefined, fn: () => 1 });\n",
        " rows.push({ big: 12345678901234567890n, small: 5n, bytes: Buffer.from([1, 2, 255]),\n",
        "  numbers: [0, -0, 1.5, 1e21, 1e-7, 2 ** 53, 2 ** 60, -1, 0.1 + 0.2] });\n",
        " rows.push({ $am: 'mine', at: new Date(5) }, null, 'text', 7, [new Date(2)], undefined);\n",
        " return rows;\n",
        "};",
    );
    let kept = Job { keeps_output: true, ..job(vec![code(text)], doc! { "body": { "id": id } }) };
    let patience = Some(Duration::from_secs(20));
    let ran = runner.run(&kept, Arc::new(NoCalls), patience).await.expect("a run");
    let whole = Job { keeps_output: false, ..kept.clone() };
    let whole = runner.run(&whole, Arc::new(NoCalls), patience).await.expect("a run");
    assert_eq!(errors(&whole), []);
    let values = whole.res.get("output").expect("the list, read whole");
    let list = ran.output.expect("the list, kept as JSON");
    assert_eq!(String::from_utf8(list.json).ok(), Some(am_value::json::to_string(values)));
    assert_eq!(Some(list.items), values.as_array().map(Vec::len));
    assert_eq!(list.items, 49);
    let tagged = list.tagged.expect("the list as the runner wrote it");
    let read = am_value::json::parse(&String::from_utf8_lossy(&tagged)).map(am_sandbox::value::read);
    // (Compared in the form of the runner, which says what each value is : `NaN` is no value equal to itself.)
    let said = |value: &Bson| {
        let mut out = Vec::new();
        am_sandbox::value::write(&mut out, value);
        String::from_utf8(out).unwrap_or_default()
    };
    assert_eq!(read.map(|read| said(&read)), Ok(said(values)));
    // The rest of the answer is what it is when it is read whole, with `null` in the place of the list.
    let mut expected = whole.res.clone();
    expected.insert("output", Bson::Null);
    assert_eq!((ran.res, ran.req), (expected, whole.req));
}

async fn an_error_names_the_lines_of_the_code_as_it_was_written(runner: Runner) {
    let text = "async function main(g) {\n  throw new Error('boom');\n}\nmodule.exports = main;";
    // The second line of the JavaScript is line 10, column 4 of the TypeScript.
    let source_map = r#"{"version":3,"sources":["MainSandbox.ts"],"names":[],"mappings":";AASI"}"#;

    let plain = run(&runner, vec![code(text)], doc! {}).await;
    let error = &errors(&plain)[0];
    assert_eq!(error.get("code"), Some(&bson!(500)));
    assert_eq!(error.get("message"), Some(&bson!("boom")));
    let stack: Vec<&str> = error.get_array("stack").expect("a stack").iter().filter_map(Bson::as_str).collect();
    assert_eq!(stack[0], "Error: boom");
    assert!(stack[1].contains("MainSandbox.ts:4:"), "{stack:?}");

    let mapped = Code {
        source_map: Some(source_map.into()),
        kind: Some("pre_hook".to_owned()),
        name: Some("check".to_owned()),
        ..code(text)
    };
    let ran = run(&runner, vec![mapped], doc! {}).await;
    let error = &errors(&ran)[0];
    let stack: Vec<&str> = error.get_array("stack").expect("a stack").iter().filter_map(Bson::as_str).collect();
    // Only the lines of the code itself are left, and the first one says which code it is.
    assert_eq!(stack, ["Error: boom", "    at main ([pre_hook → check] MainSandbox.ts:10:4)"]);
    assert_eq!(ran.res.get("output"), None);
}

async fn what_is_thrown_becomes_the_errors_of_the_answer(runner: Runner) {
    let thrown = |what: &str| code(&format!("module.exports = async g => {{ throw {what}; }};"));

    // A list of errors is the answer as it is.
    let ran = run(&runner, vec![thrown("[{ code: 400, message: 'no', field: 'a' }]")], doc! {}).await;
    assert_eq!(errors(&ran), [doc! { "code": 400, "message": "no", "field": "a" }]);

    let ran = run(&runner, vec![thrown("'a text'")], doc! {}).await;
    assert_eq!(errors(&ran)[0].get("message"), Some(&bson!("a text")));
    assert_eq!(errors(&ran)[0].get("code"), Some(&bson!(500)));

    let ran = run(&runner, vec![thrown("{ reason: 'x' }")], doc! {}).await;
    assert_eq!(errors(&ran)[0].get("message"), Some(&bson!(r#"{"reason":"x"}"#)));

    // `g.res.errors = [...]` throws too.
    let ran = run(
        &runner,
        vec![code("module.exports = async g => { g.res.errors = [{ code: 403, message: 'closed' }]; };")],
        doc! {},
    )
    .await;
    assert_eq!(errors(&ran)[0].get("code"), Some(&bson!(403)));
    assert_eq!(errors(&ran)[0].get("message"), Some(&bson!("closed")));

    // Code which does not compile.
    let ran = run(&runner, vec![code("module.exports = async g => { return ; ; ) };")], doc! {}).await;
    assert_eq!(errors(&ran)[0].get("code"), Some(&bson!(500)));
    assert!(errors(&ran)[0].get_str("message").is_ok_and(|message| message.contains("Unexpected token")));
}

async fn the_logger_writes_to_the_logs_of_the_answer(runner: Runner) {
    let ran = run(
        &runner,
        vec![code("module.exports = async g => { g.logger.log('a', 1, true); g.logger.error({ b: [1] }); console.log('to the log of the process'); };")],
        doc! {},
    )
    .await;
    assert_eq!(ran.res.get("logs"), Some(&bson!(["a1true", "{\n    \"b\": [\n        1\n    ]\n}"])));
    assert_eq!(errors(&ran), []);
}

/// Answers `db.getAll` with rows, and throws for `db.count`.
struct Tables {
    calls: AtomicUsize,
}

impl Calls for Tables {
    fn call<'a>(&'a self, api: &'a str, args: Vec<Bson>, _there: Arc<dyn There>) -> BoxFuture<'a, Called> {
        Box::pin(async move {
            self.calls.fetch_add(1, Ordering::SeqCst);
            // Calls which were made together are answered together.
            tokio::time::sleep(Duration::from_millis(20)).await;
            match api {
                "db.getAll" => Called {
                    outcome: Ok(bson!([{ "asked": args, "at": bson::DateTime::from_millis(0) }])),
                    logs: vec!["read".to_owned()],
                    written: None,
                },
                "db.count" => Called {
                    outcome: Err(vec![bson!({ "code": 400, "message": "no such table" })]),
                    logs: vec!["refused".to_owned()],
                    written: None,
                },
                other => Called { outcome: Ok(Bson::String(other.to_owned())), logs: Vec::new(), written: None },
            }
        })
    }
}

async fn what_g_sys_is_asked_for_is_done_by_this_process(runner: Runner) {
    let tables = Arc::new(Tables { calls: AtomicUsize::new(0) });
    let text = concat!(
        "module.exports = async g => {\n",
        " const rows = await g.sys.db.getAll({ instance: 'mongodb', collection: 'c', since: new Date(5) }, undefined);\n",
        " let refused;\n",
        " try { await g.sys.db.count({ collection: 'x' }); } catch (e) { refused = e; }\n",
        " const names = await Promise.all([g.sys.db.gen.getAllGen({}), g.sys.system.getSecret('a'), g.sys.cache.getKey('k')]);\n",
        " return { rows, isDate: rows[0].at instanceof Date, refused, isList: Array.isArray(refused), names };\n",
        "};",
    );
    let started = std::time::Instant::now();
    let ran = runner
        .run(&job(vec![code(text)], doc! {}), tables.clone(), Some(Duration::from_secs(20)))
        .await
        .expect("a run");
    assert_eq!(errors(&ran), []);
    let output = ran.res.get_document("output").expect("an output");
    assert_eq!(
        output.get("rows"),
        Some(&bson!([{
            "asked": [{ "instance": "mongodb", "collection": "c", "since": bson::DateTime::from_millis(5) }, Bson::Undefined],
            "at": bson::DateTime::from_millis(0),
        }]))
    );
    assert_eq!(output.get("isDate"), Some(&Bson::Boolean(true)));
    assert_eq!(output.get("refused"), Some(&bson!([{ "code": 400, "message": "no such table" }])));
    assert_eq!(output.get("isList"), Some(&Bson::Boolean(true)));
    assert_eq!(output.get("names"), Some(&bson!(["db.gen.getAllGen", "system.getSecret", "cache.getKey"])));
    // What the calls logged is in the logs of the run.
    assert_eq!(ran.res.get("logs"), Some(&bson!(["read", "refused"])));
    assert_eq!(tables.calls.load(Ordering::SeqCst), 5);
    // The three calls made together waited together : 3 waits in a row, not 5.
    assert!(started.elapsed() < Duration::from_millis(20 * 5 + 400), "{:?}", started.elapsed());
}

/// The methods of `g.sys` are made when the code asks for them. Code which looks at them as a whole (a copy with a method of its
/// own, for a test) finds every one, and what it puts in the place of one stays there.
async fn code_finds_every_method_of_g_sys_however_it_looks_at_it(runner: Runner) {
    let text = concat!(
        "module.exports = async g => {\n",
        " const read = g.sys.db.getAll, copy = { ...g.sys, db: { ...g.sys.db, count: async () => 7 } };\n",
        " const parts = Object.keys(g.sys), few = ['db', 'system', 'cache', 'test'].filter(part => Object.keys(g.sys[part]).length < 2);\n",
        " const all = Object.values(copy.db).filter(one => typeof one === 'function').length;\n",
        " const same = [copy.db.getAll === read, g.sys.db.getAll === read, 'query' in g.sys.db, 'none' in g.sys.db, g.sys.db.none === undefined];\n",
        " const own = [await copy.db.count(), (await copy.db.getAll({})).length, await copy.db.gen.getAllGen({}), await copy.system.getSecret('a')];\n",
        " g.sys.cache.getKey = async key => 'mine ' + key; delete g.sys.cache.setKey;\n",
        " const changed = [await g.sys.cache.getKey('k'), typeof g.sys.cache.setKey, Object.keys(g.sys.cache).includes('getKey')];\n",
        " return { parts, few, isAll: all === Object.keys(g.sys.db).length - 1 && all > 10, first: Object.keys(g.sys.db)[0], same, own, changed };\n",
        "};",
    );
    let tables = Arc::new(Tables { calls: AtomicUsize::new(0) });
    let job = job(vec![code(text)], doc! {});
    let ran = runner.run(&job, tables, Some(Duration::from_secs(20))).await.expect("a run");
    assert_eq!(errors(&ran), []);
    assert_eq!(
        ran.res.get("output"),
        Some(&bson!({
            "parts": ["db", "system", "cache", "test"],
            "few": [],
            "isAll": true,
            "first": "gen",
            "same": [true, true, true, false, true],
            "own": [7, 1, "db.gen.getAllGen", "system.getSecret"],
            "changed": ["mine k", "undefined", true],
        }))
    );
}

/// Whoever prints a part of `g.sys`, closes it or asks what it is finds a plain object with every method, whichever the code
/// asked for before.
async fn a_part_of_g_sys_is_a_plain_object_to_whoever_prints_or_closes_it(runner: Runner) {
    let text = concat!(
        "module.exports = async g => {\n",
        " const { cache, db, system } = g.sys, isPlain = o => Object.getPrototypeOf(o) === Object.prototype && o.constructor === Object;\n",
        " const one = cache.getKey, printed = require('util').inspect(cache), names = Object.keys(cache);\n",
        " const isPrinted = printed.startsWith('{') && names.length > 5 && names.every(name => printed.includes(`${name}:`));\n",
        " const whole = require('util').inspect(g.sys);\n",
        " Object.freeze(db); db.getAll = 'mine'; db.added = 1;\n",
        " const closed = [Object.isFrozen(db), typeof db.getAll, 'added' in db, Object.keys(db).length > 10, isPlain(db)];\n",
        " return { isPrinted, inAll: ['getSecret:', 'callExternalApi:'].every(name => whole.includes(name)), isSame: cache.getKey === one,\n",
        "  closed, called: (await db.getAll({})).length, plain: [isPlain(cache), isPlain(system), Object.isFrozen(system)] };\n",
        "};",
    );
    let tables = Arc::new(Tables { calls: AtomicUsize::new(0) });
    let ran = runner.run(&job(vec![code(text)], doc! {}), tables, Some(Duration::from_secs(20))).await.expect("a run");
    assert_eq!(errors(&ran), []);
    assert_eq!(
        ran.res.get("output"),
        Some(&bson!({
            "isPrinted": true,
            "inAll": true,
            "isSame": true,
            "closed": [true, "function", false, true, true],
            "called": 1,
            "plain": [true, true, false],
        }))
    );
}

/// A call which fails rejects with the list of its errors, which says its reason as any error does : `e.message`, and the
/// text of it. The list stays the list : the same items, the same JSON, no key more.
async fn a_call_which_fails_says_its_reason_as_an_error_does(runner: Runner) {
    let text = concat!(
        "module.exports = async g => {\n",
        " try { await g.sys.db.count({ collection: 'x' }); } catch (e) {\n",
        "  return { message: e.message, text: String(e), inText: `failed : ${e}`, first: e[0].message, keys: Object.keys(e), json: JSON.stringify(e), copy: [...e], length: e.length };\n",
        " }\n",
        "};",
    );
    let tables = Arc::new(Tables { calls: AtomicUsize::new(0) });
    let ran = runner
        .run(&job(vec![code(text)], doc! {}), tables.clone(), Some(Duration::from_secs(20)))
        .await
        .expect("a run");
    assert_eq!(errors(&ran), []);
    let said = r#"[{"code":400,"message":"no such table"}]"#;
    let expected = doc! {
        "message": "no such table", "text": "no such table", "inText": "failed : no such table", "first": "no such table",
        "keys": ["0"], "json": said, "copy": [{ "code": 400, "message": "no such table" }], "length": 1,
    };
    assert_eq!(ran.res.get_document("output").ok(), Some(&expected));
    // Thrown on, it is the errors of the answer as it always was.
    let thrown = "module.exports = async g => { await g.sys.db.count({}); };";
    let ran =
        runner.run(&job(vec![code(thrown)], doc! {}), tables, Some(Duration::from_secs(20))).await.expect("a run");
    assert_eq!(errors(&ran), [doc! { "code": 400, "message": "no such table" }]);
}

/// Code need not wait for what it asks of `g.sys` (an event it sends, `emitEvent` without `await`) : its run ends at once, and
/// what it asked for is done all the same.
async fn what_code_does_not_wait_for_is_done_all_the_same(runner: Runner) {
    let text =
        "module.exports = async g => { g.sys.system.emitEvent('sold'); g.sys.cache.setKey('a', 1); return 'over'; };";
    for round in 1..=20 {
        let tables = Arc::new(Tables { calls: AtomicUsize::new(0) });
        let ran = runner
            .run(&job(vec![code(text)], doc! {}), tables.clone(), Some(Duration::from_secs(20)))
            .await
            .expect("a run");
        assert_eq!((errors(&ran), ran.res.get_str("output").ok()), (Vec::new(), Some("over")));
        // (The answer of the run comes first : the calls may be under way.)
        let until = std::time::Instant::now() + Duration::from_secs(2);
        while tables.calls.load(Ordering::SeqCst) < 2 && std::time::Instant::now() < until {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        assert_eq!(tables.calls.load(Ordering::SeqCst), 2, "round {round}");
    }
}

/// What a runner is asked to call a function of a schema with.
fn function_call(code: &str, name: &str, value: Option<Bson>, row: Bson) -> Bson {
    let mut of = doc! { "code": code, "hash": "1", "file": "ConversionMain.ts", "name": name };
    match value {
        Some(value) => of.insert("value", value),
        None => of.insert("lone", true),
    };
    of.insert("data", row);
    Bson::Document(of)
}

async fn a_function_of_a_schema_is_called_with_a_value_and_its_row(runner: Runner) {
    let there = runner.link().there();
    assert!(["node", "bun", "deno"].contains(&there.runtime()), "{}", there.runtime());
    let called = async |code: &str, value: Option<Bson>, row: Bson| {
        there.ask("function", function_call(code, "conversionFunc", value, row)).await
    };

    // What it returns is the answer : it sees the value and the row.
    let told =
        called("(value, data) => value.toUpperCase() + data.suffix", Some(bson!("ab")), bson!({ "suffix": "!" }));
    assert_eq!(told.await, Ok(bson!({ "output": "AB!" })));
    // A function may take its time, and a date is a date for it.
    let at = bson::DateTime::from_millis(1_577_934_245_678);
    let later = "async (value, data) => { await new Promise(resolve => setTimeout(resolve, 5)); \
                 return new Date(data.at.getTime() + value); }";
    assert_eq!(
        called(later, Some(bson!(1000)), bson!({ "at": at })).await,
        Ok(bson!({ "output": bson::DateTime::from_millis(1_577_934_246_678) }))
    );
    // A function which makes a default is called with the row only; one which returns nothing gave nothing.
    assert_eq!(
        called("(data) => Object.keys(data).length", None, bson!({ "a": 1, "b": 2 })).await,
        Ok(bson!({ "output": 2 }))
    );
    assert_eq!(called("() => {}", Some(bson!(1)), bson!({})).await, Ok(bson!({ "output": Bson::Undefined })));

    // What it did to the row is said : the columns it changed or added, and the ones it removed.
    let changes = "(value, data) => { data.seen = value; delete data.draft; data.count += 1; }";
    assert_eq!(
        called(changes, Some(bson!("x")), bson!({ "draft": true, "count": 1, "same": [1, { "a": at }] })).await,
        Ok(bson!({ "output": Bson::Undefined, "changed": { "count": 2, "seen": "x" }, "removed": ["draft"] }))
    );

    // What it throws is no error of the runner : the message of what was thrown is the answer.
    let throws = "(value) => { throw new Error(`no ${value}`); }";
    assert_eq!(called(throws, Some(bson!("x")), bson!({})).await, Ok(bson!({ "threw": true, "message": "no x" })));
    // A text which is thrown has no message.
    assert_eq!(
        called("() => { throw 'a text'; }", Some(bson!(1)), bson!({})).await,
        Ok(bson!({ "threw": true, "message": Bson::Undefined }))
    );
    // What is no function is called all the same, as the Node.js backend calls it.
    for nothing in ["5", "undefined"] {
        assert_eq!(
            called(nothing, Some(bson!(1)), bson!({})).await,
            Ok(bson!({ "threw": true, "message": "conversionFunc is not a function" }))
        );
    }
    let Ok(Bson::Document(broken)) = called("(", Some(bson!(1)), bson!({})).await else { panic!("an answer") };
    assert_eq!(broken.get("threw"), Some(&bson!(true)));
    // Nothing which is thrown has a message to read : that fails as it does in the Node.js backend.
    let Err(Wrong::Exception { message, .. }) = called("() => { throw null; }", Some(bson!(1)), bson!({})).await else {
        panic!("an exception")
    };
    // In the words of the engine of the runtime : V8 (Node.js, Deno) or JavaScriptCore (Bun).
    assert!(
        ["Cannot read properties of null (reading 'message')", "null is not an object (evaluating 'e.message')"]
            .contains(&message.as_str()),
        "{message}"
    );

    // It reaches what code reaches : the types of API Maker, and what the runtime has.
    let reaches = "() => [require('types').EType.string, typeof require('node:path').join, __filename]";
    assert_eq!(
        called(reaches, Some(bson!(1)), bson!({})).await,
        Ok(bson!({ "output": ["string", "function", "ConversionMain.ts"] }))
    );
    // What was compiled is kept by its hash, for the same text only.
    let first = there.ask("function", function_call("() => 1", "validatorFunc", Some(bson!(0)), bson!({}))).await;
    let second = there.ask("function", function_call("() => 2", "validatorFunc", Some(bson!(0)), bson!({}))).await;
    assert_eq!((first, second), (Ok(bson!({ "output": 1 })), Ok(bson!({ "output": 2 }))));
}

/// How long a call of a function of a schema takes on a runner of this machine, one call after the other :
/// `cargo test -p am-sandbox --release --test runner -- --ignored --nocapture a_call_of_a_function_takes`.
#[tokio::test]
#[ignore = "a measurement, not a check"]
async fn a_call_of_a_function_takes() {
    let Some(runner) = runner(&am_sandbox::Node).await else { return };
    let there = runner.link().there();
    let row = bson!({ "id": 1, "first": "ADA", "last": "Byron", "email": "a@b.co", "age": 36, "tags": ["a", "b"] });
    let call = || function_call("(value) => value !== 'no'", "validatorFunc", Some(bson!("ada")), row.clone());
    for _ in 0..200 {
        there.ask("function", call()).await.expect("answered");
    }
    let started = std::time::Instant::now();
    let count = 5000_u32;
    for _ in 0..count {
        there.ask("function", call()).await.expect("answered");
    }
    println!("a call of a function of a schema : {:?}", started.elapsed() / count);
}

/// Answers a call by asking the runner of the code to do what the call names, with what it was given.
struct AsksThere;

impl Calls for AsksThere {
    fn call<'a>(&'a self, api: &'a str, mut args: Vec<Bson>, there: Arc<dyn There>) -> BoxFuture<'a, Called> {
        Box::pin(async move {
            let of = if args.is_empty() { Bson::Undefined } else { args.swap_remove(0) };
            // A call of another server is a request of HTTP there, anything else something no runner does.
            let what = if api == "system.callExternalApi" { "http" } else { "dance" };
            let outcome = there.ask(what, of).await.map_err(|wrong| match wrong {
                Wrong::Errors(errors) => errors,
                Wrong::Exception { message, stack } => vec![bson!({ "message": message, "stack": stack })],
            });
            Called { outcome, logs: Vec::new(), written: None }
        })
    }
}

/// A server which answers every request with what it was sent : the first line, and the body.
async fn echo_server() -> std::net::SocketAddr {
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.expect("a free port");
    let address = listener.local_addr().expect("an address");
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            tokio::spawn(async move {
                let mut read = Vec::new();
                let mut piece = [0_u8; 4096];
                // The head, then as much of the body as its length says.
                let (head, body) = loop {
                    let Ok(count) = socket.read(&mut piece).await else { return };
                    read.extend_from_slice(&piece[..count]);
                    let text = String::from_utf8_lossy(&read).into_owned();
                    if let Some((head, body)) = text.split_once("\r\n\r\n") {
                        let length = head
                            .lines()
                            .find_map(|line| {
                                line.to_ascii_lowercase()
                                    .strip_prefix("content-length:")
                                    .map(str::trim)
                                    .map(str::to_owned)
                            })
                            .and_then(|length| length.parse::<usize>().ok())
                            .unwrap_or(0);
                        if body.len() >= length || count == 0 {
                            break (head.to_owned(), body.to_owned());
                        }
                    }
                    if count == 0 {
                        return;
                    }
                };
                let first = head.lines().next().unwrap_or_default();
                let custom =
                    head.lines().find(|line| line.to_ascii_lowercase().starts_with("x-one:")).unwrap_or_default();
                let answer = format!(r#"{{"first":"{first}","header":"{custom}","body":{body:?}}}"#);
                let response = format!(
                    "HTTP/1.1 201 Created\r\ncontent-type: application/json\r\nx-answer: yes\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{answer}",
                    answer.len()
                );
                let _ = socket.write_all(response.as_bytes()).await;
            });
        }
    });
    address
}

/// A server which answers every request with the body it was sent, byte for byte.
async fn mirror_server() -> std::net::SocketAddr {
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.expect("a free port");
    let address = listener.local_addr().expect("an address");
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            tokio::spawn(async move {
                let mut read = Vec::new();
                let mut piece = [0_u8; 4096];
                // The head, then as much of the body as its length says.
                let body = loop {
                    let Ok(count) = socket.read(&mut piece).await else { return };
                    read.extend_from_slice(&piece[..count]);
                    if let Some(head_ends) = read.windows(4).position(|window| window == b"\r\n\r\n") {
                        let head = String::from_utf8_lossy(&read[..head_ends]).to_ascii_lowercase();
                        let length = head
                            .lines()
                            .find_map(|line| {
                                line.strip_prefix("content-length:").map(|length| length.trim().to_owned())
                            })
                            .and_then(|length| length.parse::<usize>().ok())
                            .unwrap_or(0);
                        if read.len() >= head_ends + 4 + length || count == 0 {
                            break read[head_ends + 4..].to_vec();
                        }
                    }
                    if count == 0 {
                        return;
                    }
                };
                let head = format!(
                    "HTTP/1.1 200 OK\r\ncontent-type: application/octet-stream\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                    body.len()
                );
                let _ = socket.write_all(head.as_bytes()).await;
                let _ = socket.write_all(&body).await;
            });
        }
    });
    address
}

async fn a_body_which_is_no_text_goes_and_comes_back_as_the_bytes_it_is(runner: Runner) {
    let address = mirror_server().await;
    let there = runner.link().there();
    let asked = |more: Document| {
        let mut asked = doc! { "method": "POST", "url": format!("http://{address}/mirror"), "headers": { "content-type": "application/octet-stream" }, "timeout": 5000 };
        asked.extend(more);
        Bson::Document(asked)
    };
    // Bytes which are no text : sent as the bytes their Base64 says, whatever `body` holds beside it, and handed back
    // as the Base64 of what came. Nothing of them is replaced on the way.
    let told = there.ask("http", asked(doc! { "body": "", "bodyBase64": "AJ+Slv8=" })).await.expect("an answer");
    let told = told.as_document().expect("an object");
    assert_eq!(told.get("statusCode").and_then(am_value::js::value::as_number), Some(200.0));
    assert_eq!((told.get_str("body").ok(), told.get_str("bodyBase64").ok()), (Some(""), Some("AJ+Slv8=")));
    // A picture of some length, every byte there is in it.
    let picture: Vec<u8> = (0..=255_u8).cycle().take(70_000).collect();
    let told = there
        .ask("http", asked(doc! { "body": "", "bodyBase64": am_value::base64::encode(&picture) }))
        .await
        .expect("an answer");
    let came =
        told.as_document().and_then(|told| told.get_str("bodyBase64").ok()).map(am_value::base64::decode_like_node);
    assert!(came.as_deref() == Some(picture.as_slice()), "the bytes which came back are the ones which were sent");
    // A body which is a text goes and comes back as the text it is, as it always did.
    let told = there.ask("http", asked(doc! { "body": "héllo, 世界" })).await.expect("an answer");
    let told = told.as_document().expect("an object");
    assert_eq!(told.get_str("body").ok(), Some("héllo, 世界"));
    assert!(!told.contains_key("bodyBase64"), "{told:?}");
    let told = there.ask("http", asked(doc! { "body": "" })).await.expect("an answer");
    assert_eq!(told.as_document().and_then(|told| told.get_str("body").ok()), Some(""));
}

async fn a_request_of_http_the_backend_asks_for_leaves_from_the_runner(runner: Runner) {
    let address = echo_server().await;
    let text = concat!(
        "module.exports = async g => {\n",
        " const answer = await g.sys.system.callExternalApi(g.req.body.request);\n",
        " let unknown; try { await g.sys.system.hash({}); } catch (e) { unknown = e; }\n",
        " let down; try { await g.sys.system.callExternalApi({ method: 'GET', url: 'http://127.0.0.1:1/x', headers: {}, body: '{}', timeout: 2000 }); } catch (e) { down = e; }\n",
        " return { answer, unknown, down: [Array.isArray(down), typeof down[0].message] };\n",
        "};",
    );
    let request = doc! {
        "method": "POST", "url": format!("http://{address}/path?x=1"), "headers": { "x-one": "1", "content-type": "application/json" },
        "body": r#"{"a":1}"#, "timeout": 5000,
    };
    let ran = runner
        .run(
            &job(vec![code(text)], doc! { "body": { "request": request } }),
            Arc::new(AsksThere),
            Some(Duration::from_secs(20)),
        )
        .await
        .expect("a run");
    assert_eq!(errors(&ran), []);
    let output = ran.res.get_document("output").expect("an output");
    let answer = output.get_document("answer").expect("an answer");
    assert_eq!(answer.get("statusCode"), Some(&bson!(201)));
    assert_eq!(answer.get_document("headers").ok().and_then(|headers| headers.get_str("x-answer").ok()), Some("yes"));
    // The body comes back as the text it is : the backend reads it.
    assert_eq!(
        answer.get_str("body").ok(),
        Some(r#"{"first":"POST /path?x=1 HTTP/1.1","header":"x-one: 1","body":"{\"a\":1}"}"#)
    );
    // What a runner can not do, and a request nothing answers, come back as errors with their message.
    let unknown = output.get_array("unknown").expect("the errors")[0].as_document().expect("an error");
    assert_eq!(unknown.get_str("message").ok(), Some("This runner does not know how to do 'dance'."));
    assert!(unknown.get_str("stack").is_ok_and(|stack| stack.starts_with("Error: This runner")));
    assert_eq!(output.get("down"), Some(&bson!([true, "string"])));
}

async fn what_a_hook_returns_ends_the_run_unless_it_is_the_code_of_the_api(runner: Runner) {
    let first = code("module.exports = async g => { g.res.shared.first = true; return 'first'; };");
    let second = code("module.exports = async g => { g.res.shared.second = true; return g.res.output + ' second'; };");
    let req = doc! { "stopExecutionOnReturn": true };

    let ran = run(&runner, vec![first.clone(), second.clone()], req.clone()).await;
    assert_eq!(ran.res.get("output"), Some(&bson!("first")));
    assert_eq!(ran.res.get("returnEvenIfOutputIsGenerated"), Some(&Bson::Boolean(true)));
    assert_eq!(ran.res.get("shared"), Some(&bson!({ "first": true })));

    // The code of an API returns its output, and its post hooks still run.
    let api = Code { do_not_return_on_output: true, ..first };
    let ran = run(&runner, vec![api, second], req).await;
    assert_eq!(ran.res.get("output"), Some(&bson!("first second")));
    assert_eq!(ran.res.get("shared"), Some(&bson!({ "first": true, "second": true })));
}

async fn code_which_exports_an_object_answers_with_it(runner: Runner) {
    let ran = run(
        &runner,
        vec![code("const T = require('types');\nmodule.exports = { name: 'settings', access: T.EAPIAccessType.TOKEN_ACCESS, check: function(a) { return a; } };")],
        doc! {},
    )
    .await;
    assert_eq!(errors(&ran), []);
    let output = ran.res.get_document("output").expect("an output");
    assert_eq!(output.get("name"), Some(&bson!("settings")));
    assert_eq!(output.get("access"), Some(&bson!("TOKEN_ACCESS")));
    // A function is its text, with the hash of the text.
    let check = output.get_document("check").expect("a function");
    assert_eq!(check.get("code"), Some(&bson!("function(a) { return a; }")));
    assert!(check.get_str("hash").is_ok_and(|hash| hash.parse::<i64>().is_ok()));
}

/// The declarations of API Maker are one module, `types` : the enums of the requests it took in from `store-types` are
/// there, and code saved before finds them under the name it imports.
async fn the_enums_of_api_maker_are_the_module_types_under_the_name_of_before_too(runner: Runner) {
    let text = "const T = require('types');\nconst before = require('store-types');\nconst Headers = require('utils/Headers');\n\
        module.exports = async () => ({ meta: T.EHeader.META, xml: T.EContentType.APPLICATION_XML, kind: T.EType.string,\n\
        before: before.EHeader.META, same: before === T, inClass: Headers.names, resolved: require.resolve('store-types') === require.resolve('types'),\n\
        gone: [typeof T.EHeader.INTER_COMM, typeof T.EApiPaths.THIRD_PARTY] });";
    let mut asked = job(vec![code(text)], doc! {});
    asked.classes = Some(vec![doc! {
        "name": "Headers", "folderPath": "utils/",
        "utilityClassCodeJS": "const { EHeader } = require('store-types');\nconst T = require('types');\nmodule.exports = { names: [EHeader.META, T.EResponseCase.camelCase] };",
    }]);
    let ran = runner.run(&asked, Arc::new(NoCalls), Some(Duration::from_secs(20))).await.expect("a run");
    assert_eq!(errors(&ran), []);
    let output = ran.res.get_document("output").expect("an output");
    assert_eq!(output.get("meta"), Some(&bson!("x-am-meta")));
    assert_eq!(output.get("xml"), Some(&bson!("application/xml")));
    assert_eq!(output.get("kind"), Some(&bson!("string")));
    assert_eq!(output.get("before"), Some(&bson!("x-am-meta")));
    assert_eq!(output.get("same"), Some(&bson!(true)), "one module under both names");
    assert_eq!(output.get("resolved"), Some(&bson!(true)));
    assert_eq!(output.get("inClass"), Some(&bson!(["x-am-meta", "camelCase"])));
    // The third party APIs and the header of the old sandboxes are not in it.
    assert_eq!(output.get("gone"), Some(&bson!(["undefined", "undefined"])));
}

async fn utility_classes_of_the_account_are_modules_of_its_code(runner: Runner) {
    let classes = |rate: i32| {
        vec![
            doc! { "name": "Tax", "folderPath": "utils/", "utilityClassCodeJS": format!("const Round = require('utils/Round');\nmodule.exports = {{ of: price => Round.up(price * {rate} / 100) }};") },
            doc! { "name": "Round", "folderPath": "utils/", "utilityClassCodeJS": "const T = require('types');\nmodule.exports = { up: n => Math.ceil(n), access: T.EAPIAccessType.IS_PUBLIC };" },
        ]
    };
    let text = "const Tax = require('utils/Tax');\nmodule.exports = async g => Tax.of(g.req.body.price);";
    let hashed = Code { hash: Some("77".to_owned()), ..code(text) };

    let mut first = job(vec![hashed.clone()], doc! { "body": { "price": 110 } });
    first.classes = Some(classes(5));
    let ran = runner.run(&first, Arc::new(NoCalls), Some(Duration::from_secs(20))).await.expect("a run");
    assert_eq!(errors(&ran), []);
    assert_eq!(ran.res.get("output"), Some(&bson!(6)));

    // The runner has the classes : they are not sent again.
    let ran = run(&runner, vec![hashed.clone()], doc! { "body": { "price": 200 } }).await;
    assert_eq!(ran.res.get("output"), Some(&bson!(10)));

    // Classes which changed replace the ones before, also for code which was compiled with them.
    let mut changed = job(vec![hashed], doc! { "body": { "price": 200 } });
    changed.classes = Some(classes(50));
    let ran = runner.run(&changed, Arc::new(NoCalls), Some(Duration::from_secs(20))).await.expect("a run");
    assert_eq!(ran.res.get("output"), Some(&bson!(100)));

    // Another account does not have them.
    let mut other = job(vec![code(text)], doc! { "body": { "price": 1 } });
    other.admin = "608ea15e890e0c4d20101a3d".to_owned();
    let ran = runner.run(&other, Arc::new(NoCalls), Some(Duration::from_secs(20))).await.expect("a run");
    assert!(errors(&ran)[0].get_str("message").is_ok_and(|message| message.contains("Cannot find module 'utils/Tax'")));
}

async fn runs_wait_without_holding_each_other_up(runner: Runner) {
    let runner = Arc::new(runner);
    let text = "module.exports = async g => { await new Promise(done => setTimeout(done, 100)); g.shared.count = (g.shared.count || 0) + 1; return g.req.body.n * 2; };";
    let started = std::time::Instant::now();
    let runs: Vec<_> = (0..20)
        .map(|n| {
            let runner = Arc::clone(&runner);
            tokio::spawn(async move { run(&runner, vec![code(text)], doc! { "body": { "n": n } }).await })
        })
        .collect();
    for (n, ran) in runs.into_iter().enumerate() {
        let ran = ran.await.expect("no panic");
        assert_eq!(ran.res.get("output"), Some(&bson!(i32::try_from(n).expect("small") * 2)));
    }
    assert!(started.elapsed() < Duration::from_millis(1500), "{:?}", started.elapsed());
    assert_eq!(runner.running(), 0);

    // `g.shared` is one object for all the code of the process.
    let ran = run(&runner, vec![code("module.exports = async g => g.shared.count;")], doc! {}).await;
    assert_eq!(ran.res.get("output"), Some(&bson!(20)));
}

async fn code_which_does_not_end_is_given_up_on_and_a_process_which_ends_is_noticed(runner: Runner) {
    let never = code("module.exports = () => new Promise(() => {});");
    let given_up = runner.run(&job(vec![never], doc! {}), Arc::new(NoCalls), Some(Duration::from_millis(150))).await;
    assert!(matches!(given_up, Err(Error::TimedOut(150))), "{given_up:?}");
    assert_eq!(runner.running(), 0);
    // The process still runs other code.
    let ran = run(&runner, vec![code("module.exports = async () => 'still here';")], doc! {}).await;
    assert_eq!(ran.res.get("output"), Some(&bson!("still here")));

    let ended = runner
        .run(&job(vec![code("module.exports = () => { process.exit(3); };")], doc! {}), Arc::new(NoCalls), None)
        .await;
    assert!(matches!(ended, Err(Error::Gone)), "{ended:?}");
    for _ in 0..100 {
        if runner.is_gone() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(runner.is_gone());
    let after = runner.run(&job(vec![code("module.exports = () => 1;")], doc! {}), Arc::new(NoCalls), None).await;
    assert!(matches!(after, Err(Error::Gone)), "{after:?}");
}

/// A runtime whose runner is some program of the machine.
#[derive(Debug)]
struct Program(&'static str, &'static [&'static str]);

impl Runtime for Program {
    fn name(&self) -> &'static str {
        "program"
    }

    fn family(&self) -> Family {
        Family::JavaScript
    }

    fn label(&self) -> &'static str {
        "Program"
    }

    fn default_version(&self) -> &'static str {
        "1"
    }

    fn suggested_versions(&self) -> &'static [&'static str] {
        &["1"]
    }

    fn oldest_version(&self) -> &'static str {
        "1"
    }

    fn image_template(&self) -> &'static str {
        "scratch"
    }

    fn docker_hub(&self) -> (&'static str, &'static str) {
        ("library/scratch", "{version}")
    }

    fn registry(&self) -> Registry {
        Registry::Npm
    }

    fn files(&self) -> Vec<(&'static str, Cow<'static, [u8]>)> {
        Vec::new()
    }

    fn launch(&self, _folder: &std::path::Path) -> Launch {
        Launch {
            program: self.0.to_owned(),
            args: self.1.iter().map(|arg| (*arg).to_owned()).collect(),
            env: Vec::new(),
        }
    }

    fn install(&self, _packages: &[Package]) -> Vec<String> {
        Vec::new()
    }

    fn refuse_package(&self, _package: &Package) -> Option<String> {
        None
    }
}

#[tokio::test]
async fn a_program_which_is_no_runner_is_not_used() {
    let home = common::folder("test");
    let missing = Program("am-no-such-program", &[]);
    assert!(matches!(Runner::start(&missing, &home, &Options::default()).await, Err(Error::Start(_))));
    // A program which says nothing.
    let silent = Program("sleep", &["5"]);
    let impatient = Options { patience: Duration::from_millis(200), ..Options::default() };
    assert!(matches!(Runner::start(&silent, &home, &impatient).await, Err(Error::Start(_))));
}

/// Writes a file, and the folders it is in.
fn write(path: &std::path::Path, content: &str) {
    std::fs::create_dir_all(path.parent().expect("a folder")).expect("the folders");
    std::fs::write(path, content).expect("the file");
}

#[tokio::test]
async fn the_declarations_of_the_packages_of_the_account_are_read_for_the_code_editors() {
    if !installed(&am_sandbox::Node) {
        return;
    }
    let folder = common::folder("test");
    let home = folder.join("runners");
    Runtimes::built_in().install(&home).expect("the files of the runner");
    // The packages are installed in the folder the runner works in.
    let work = folder.join("work");
    let modules = work.join("node_modules");
    write(&modules.join("typed/package.json"), r#"{"name":"typed","types":"./dist/index.d.ts"}"#);
    write(&modules.join("typed/dist/index.d.ts"), "export declare const a: number;");
    write(&modules.join("typed/dist/index.js"), "exports.a = 1;");
    write(&modules.join("typed/dist/inner/more.d.ts"), "export {};");
    write(&modules.join("typed/dist/test/left.d.ts"), "export {};");
    write(&modules.join("typed/src/outside.d.ts"), "export {};");
    write(&modules.join("@scope/whole/package.json"), "not JSON");
    write(&modules.join("@scope/whole/index.d.ts"), "export {};");
    write(&modules.join("@scope/whole/lib/x.package.json"), "{}");
    write(&modules.join("@scope/whole/lib/package.json"), "{}");
    write(&modules.join("@scope/whole/node_modules/dep/index.d.ts"), "export {};");
    std::os::unix::fs::symlink(modules.join("typed/dist/index.d.ts"), modules.join("@scope/whole/linked.d.ts"))
        .expect("a link");
    let options = Options { temp: Some(folder.join("temp")), working_folder: Some(work.clone()), ..Options::default() };
    let runner = Runner::start(&am_sandbox::Node, &home, &options).await.expect("a runner");
    let there = runner.link().there();

    let directories = |names: &[&str]| {
        let listed: Vec<Bson> =
            names.iter().map(|name| bson!({ "path": *name, "extArr": [".d.ts", "package.json"] })).collect();
        bson!({ "directories": listed })
    };
    let told = there.ask("types", directories(&["typed", "@scope/whole", "missing"])).await.expect("the types");
    let Bson::Document(read) = told else { panic!("an object : {told:?}") };
    let mut names: Vec<&str> = read.keys().map(String::as_str).collect();
    names.sort_unstable();
    assert_eq!(
        names,
        [
            "file:///node_modules/@scope/whole/index.d.ts",
            "file:///node_modules/@scope/whole/lib/x.package.json",
            "file:///node_modules/@scope/whole/package.json",
            "file:///node_modules/typed/dist/index.d.ts",
            "file:///node_modules/typed/dist/inner/more.d.ts",
            "file:///node_modules/typed/package.json",
        ]
    );
    assert_eq!(
        read.get_str("file:///node_modules/typed/dist/index.d.ts").ok(),
        Some("export declare const a: number;")
    );
    assert_eq!(read.get_str("file:///node_modules/@scope/whole/package.json").ok(), Some("not JSON"));

    // What was read once is kept : the packages of a sandbox do not change while it runs.
    std::fs::remove_file(modules.join("typed/dist/inner/more.d.ts")).expect("removed");
    let again = there.ask("types", directories(&["typed", "@scope/whole", "missing"])).await.expect("the types");
    assert_eq!(again, Bson::Document(read));
    // A name which is no text : what Node.js says of it.
    let wrong = there.ask("types", bson!({ "directories": [{ "extArr": [".d.ts", "package.json"] }] })).await;
    assert!(
        matches!(&wrong, Err(Wrong::Exception { message, .. }) if message.starts_with("The \"path\" argument must be of type string")),
        "{wrong:?}"
    );
}

/// The small tests of a test case file whose mocks answer with values, errors and functions, as many times as they
/// say, and match the objects a call is given at any depth. A call which asks for the whole answer gets the mocked one
/// whole. Nothing reaches the backend but the calls no mock answers.
async fn the_mocks_of_a_test_case_answer_values_errors_and_functions_as_often_as_they_say(runner: Runner) {
    let tests = r#"const assert = require('node:assert');
module.exports = [{
    name: 'deep',
    mocks: [{ method: 'db.getAll', when: { collection: 'orders', find: { status: 'paid' } }, returns: [{ id: 1 }] }],
    code: async g => {
        assert.deepStrictEqual(await g.sys.db.getAll({ collection: 'orders', find: { status: 'paid', customer: 7 }, limit: 5 }), [{ id: 1 }]);
        await assert.rejects(g.sys.db.getAll({ collection: 'orders', find: { status: 'open' } }), errors => errors[0].message === 'g.sys.db.getAll is not available here.');
    },
}, {
    name: 'errors and times',
    mocks: [
        { method: 'db.count', error: { message: 'The database is down.', code: 503 }, times: 2 },
        { method: 'db.count', return: 4 },
    ],
    code: async g => {
        await assert.rejects(g.sys.db.count({}), errors => errors[0].code === 503 && errors[0].message === 'The database is down.');
        assert.deepStrictEqual(await g.sys.db.count({}, true), { success: false, statusCode: 503, errors: [{ message: 'The database is down.', code: 503 }] });
        assert.strictEqual(await g.sys.db.count({}), 4);
        assert.deepStrictEqual(await g.sys.db.count({}, true), { success: true, statusCode: 200, data: 4 });
        assert.strictEqual(g.sys.test.calls('db.count').length, 4);
    },
}, {
    name: 'functions',
    code: async g => {
        g.sys.test.mock({ method: 'db.getById', when: [query => query.id > 10], return: query => ({ id: query.id, big: true }) });
        g.sys.test.mock({ method: 'system.hash', returns: async text => 'h:' + text });
        g.sys.test.mock({ method: 'system.encrypt', error: 'no keys', times: 1 });
        assert.deepStrictEqual(await g.sys.db.getById({ id: 11 }), { id: 11, big: true });
        await assert.rejects(g.sys.db.getById({ id: 2 }));
        assert.strictEqual(await g.sys.system.hash('x'), 'h:x');
        await assert.rejects(g.sys.system.encrypt('x'), errors => errors[0].message === 'no keys' && errors[0].code === 500);
        await assert.rejects(g.sys.system.encrypt('x'), errors => /not available here/.test(errors[0].message));
    },
}, {
    name: 'the document',
    code: async g => {
        assert.strictEqual(await g.sys.cache.getKey('rate'), '0.2');
        await assert.rejects(g.sys.cache.getKey('rate'), errors => errors[0].code === 429 && errors[0].message === 'Slow down');
        await assert.rejects(g.sys.system.getSecret('stripe'), errors => errors[0].message === 'g.sys.system.getSecret failed : a mock of the test answered with an error.');
    },
}, {
    name: 'the document again',
    code: async g => {
        assert.strictEqual(await g.sys.cache.getKey('rate'), '0.2', 'every test starts with the mocks of the document unused');
    },
}];"#;
    let test_case = doc! { "mocks": [
        { "method": "GET_REDIS_KEY", "conditionArr": [{ "type": "string", "value": "rate" }], "mockReturnType": "string", "mockReturnValue": "0.2", "times": 1 },
        { "method": "GET_REDIS_KEY", "conditionArr": [], "mockReturnType": "error", "mockReturnValue": "{ \"message\": \"Slow down\", \"code\": 429 }" },
        { "method": "GET_SECRET", "conditionArr": [], "mockReturnType": "error", "mockReturnValue": "" },
    ] };
    let file = Code { api_category: "AM_TEST_CASE".to_owned(), ..code(tests) };
    let ran = runner
        .run(&job(vec![file], doc! { "testCase": test_case }), Arc::new(NoCalls), Some(Duration::from_secs(20)))
        .await
        .expect("a run");
    assert_eq!(errors(&ran), [], "{:?}", ran.res);
    let results = ran.res.get_array("output").expect("the results of the tests");
    let failed: Vec<String> = results
        .iter()
        .filter_map(Bson::as_document)
        .filter(|result| result.get("smallTestCasePass") != Some(&Bson::Boolean(true)))
        .map(|result| format!("{} : {:?}", result.get_str("name").unwrap_or_default(), result.get("error")))
        .collect();
    assert_eq!(failed, Vec::<String>::new());
    assert_eq!(results.len(), 5);
}

/// A request whose parts are long : a runner which takes a run in parts reads each of them when the code does.
fn long_request(long: &str) -> Document {
    doc! {
        "body": { "text": long, "kept": true },
        "params": { "apiPath": "test" },
        "query": { "find": { "name": long }, "limit": "5" },
        "headers": { "x-long": long, "accept": "*/*" },
        "auth": { "authAMDB": { "name": long, "country": "India" } },
        "apiUser": { "username": long, "groupsDB": [{ "name": "all" }] },
        "requestId": "r1",
        "list": [long, "b"],
        "stopExecutionOnReturn": true,
    }
}

/// A part of the request which is a date is another one once the code changed it where it is.
async fn a_date_of_the_request_which_the_code_changed_comes_back(runner: Runner) {
    let date = bson::DateTime::from_millis;
    let req = || doc! { "body": {}, "query": {}, "params": {}, "headers": {}, "at": date(1_700_000_000_000) };
    for (text, changed) in [
        ("module.exports = async g => { g.req.at.setTime(5); };", doc! { "at": date(5) }),
        ("module.exports = async g => { g.req.at.getTime(); };", doc! {}),
        ("module.exports = async g => { g.req.at = new Date(g.req.at); };", doc! {}),
    ] {
        let ran = run(&runner, vec![code(text)], req()).await;
        assert_eq!(errors(&ran), [], "{text}");
        assert_eq!(ran.req, changed, "{text}");
    }
}

/// A run with large parts is read part by part, where it arrived : neither a text nor a copy is made of all of it, which would
/// be most of what the run takes of the memory. (The code of the first run looks at what the runner makes from then on.)
async fn a_large_request_is_never_made_a_text_as_a_whole(runner: Runner) {
    let looks = concat!(
        "module.exports = async g => {\n",
        " const { toString } = Buffer.prototype, { from } = Buffer, most = (globalThis.most = { text: 0, copy: 0 });\n",
        " Buffer.prototype.toString = function (encoding, start, end) { most.text = Math.max(most.text, (end === undefined ? this.length : end) - (start || 0)); return toString.apply(this, arguments); };\n",
        " Buffer.from = function (what) { if (ArrayBuffer.isView(what)) most.copy = Math.max(most.copy, what.length); return from.apply(Buffer, arguments); };\n",
        "};",
    );
    assert_eq!(errors(&run(&runner, vec![code(looks)], doc! {}).await), []);
    let counts = "module.exports = async g => ({ text: globalThis.most.text, copy: globalThis.most.copy, body: g.req.body.text.length, query: g.req.query.text.length, last: g.req.query.text.slice(-3), of: g.req.last });";
    // Letters of one byte each, and of three.
    for letters in ["abc", "\u{928}\u{92e}\u{938}"] {
        let text = letters.repeat(700_000);
        let part = i64::try_from(text.len()).expect("a length");
        let req = doc! { "body": { "text": &text }, "query": { "text": &text }, "params": {}, "headers": {}, "last": letters };
        for plain in [true, false] {
            let job = Job { plain, ..job(vec![code(counts)], req.clone()) };
            let ran = runner.run(&job, Arc::new(NoCalls), Some(Duration::from_secs(20))).await.expect("a run");
            assert_eq!(errors(&ran), [], "{letters} (plain {plain})");
            let given = ran.res.get_document("output").expect("an output");
            let number = |name: &str| given.get(name).and_then(am_value::js::value::as_number).expect("a number");
            assert_eq!((number("body"), number("query")), (2_100_000.0, 2_100_000.0), "{letters} (plain {plain})");
            assert_eq!((given.get_str("last").ok(), given.get_str("of").ok()), (Some(letters), Some(letters)));
            #[expect(clippy::cast_precision_loss, reason = "some millions")]
            let most = part as f64 * 1.5;
            assert!(number("text") < most && number("copy") < most, "{letters} (plain {plain}) : {given}");
            assert_eq!(ran.req, doc! {}, "{letters} (plain {plain})");
        }
    }
}

async fn the_parts_of_a_request_are_read_when_the_code_reads_them(runner: Runner) {
    let long = "x".repeat(80);
    // Each piece of code, what it changed of the request, and what it gave. Whatever the code does with the parts of
    // its request, it finds what a request which is one object gives it, and only what it changed comes back.
    let cases: Vec<(&str, &str, Document, Bson)> = vec![
        ("nothing is read", "module.exports = async g => {};", doc! {}, Bson::Null),
        (
            "parts are read and left as they are",
            "module.exports = async g => [g.req.auth.authAMDB.country, g.req.headers['x-long'].length, g.req.list.length, Object.keys(g.req).join(','), g.req.requestId, 'apiUser' in g.req];",
            doc! {},
            bson!([
                "India",
                80,
                2,
                "body,params,query,headers,auth,apiUser,requestId,list,stopExecutionOnReturn",
                "r1",
                true
            ]),
        ),
        (
            "a part which was read is changed",
            "module.exports = async g => { g.req.query.find = { $and: [g.req.query.find, { country: g.req.auth.authAMDB.country }] }; };",
            doc! { "query": { "find": { "$and": [{ "name": &long }, { "country": "India" }] }, "limit": "5" } },
            Bson::Null,
        ),
        (
            "parts are set without being read",
            "module.exports = async g => { g.req.headers = { only: 'this' }; g.req.apiUser = null; g.req.requestId = 'r2'; g.req.added = { a: 'b' }; };",
            doc! { "headers": { "only": "this" }, "apiUser": Bson::Null, "requestId": "r2", "added": { "a": "b" } },
            Bson::Null,
        ),
        (
            "parts are emptied, and small ones are changed",
            "module.exports = async g => { const { auth, query } = g.req; delete auth.authAMDB; delete query.find; delete query.limit; g.req.list.length = 0; g.req.stopExecutionOnReturn = false; g.req.requestId = null; };",
            doc! { "auth": {}, "query": {}, "list": [], "stopExecutionOnReturn": false, "requestId": Bson::Null },
            Bson::Null,
        ),
        (
            "a part is set to what it was",
            "module.exports = async g => { g.req.auth = JSON.parse(JSON.stringify(g.req.auth)); g.req.list = [g.req.list[0], 'b']; return g.req.auth.authAMDB.country; };",
            doc! {},
            bson!("India"),
        ),
        (
            "parts are taken away",
            "module.exports = async g => { delete g.req.list; delete g.req.auth; return ['list' in g.req, g.req.auth === undefined, Object.keys(g.req).join(',')]; };",
            doc! {},
            bson!([false, true, "body,params,query,headers,apiUser,requestId,stopExecutionOnReturn"]),
        ),
        (
            "a part is put there as a property of another kind",
            "module.exports = async g => { Object.defineProperty(g.req, 'headers', { value: { a: 'b' }, enumerable: true, writable: true, configurable: true }); return g.req.headers.a; };",
            doc! { "headers": { "a": "b" } },
            bson!("b"),
        ),
        (
            "the request is written as JSON, and copied",
            "module.exports = async g => { const copy = { ...g.req }; copy.headers.added = 'yes'; copy.body = 'not of the request'; return [JSON.parse(JSON.stringify(g.req)).auth.authAMDB.country, g.req.headers.added, g.req.body.kept]; };",
            doc! { "headers": { "x-long": &long, "accept": "*/*", "added": "yes" } },
            bson!(["India", "yes", true]),
        ),
        (
            "an object is made of the request",
            "module.exports = async g => { const made = Object.create(g.req); made.headers = 'its own'; return [made.headers, typeof g.req.headers, made.auth.authAMDB.country, Object.keys(made).join(',')]; };",
            doc! {},
            bson!(["its own", "object", "India", "headers"]),
        ),
        (
            "the request is closed",
            "'use strict';\nmodule.exports = async g => { Object.freeze(g.req); let thrown = 'nothing'; try { g.req.headers = {}; } catch (e) { thrown = e instanceof TypeError; } return [thrown, g.req.headers.accept, Object.isFrozen(g.req)]; };",
            doc! {},
            bson!([true, "*/*", true]),
        ),
    ];
    for plain in [true, false] {
        for (name, text, changed, output) in &cases {
            let job = Job { plain, ..job(vec![code(text)], long_request(&long)) };
            let ran = runner.run(&job, Arc::new(NoCalls), Some(Duration::from_secs(20))).await.expect("a run");
            assert_eq!(errors(&ran), [], "{name} (plain {plain})");
            assert_eq!(ran.req, *changed, "{name} (plain {plain})");
            let given = ran.res.get("output").cloned().unwrap_or(Bson::Null);
            assert_eq!(given, *output, "{name} (plain {plain})");
        }
    }
    // Two runs at a time on requests of the same form : each has its own parts.
    let waits = "module.exports = async g => { const mine = g.req.body.text; await new Promise(done => setTimeout(done, g.req.body.wait)); g.req.headers.seen = mine; return [mine, g.req.body.text]; };";
    let of = |text: &str, wait: i32| {
        let mut req = long_request(&long);
        req.insert("body", doc! { "text": format!("{text} {long}"), "wait": wait });
        Job { plain: true, ..job(vec![code(waits)], req) }
    };
    let (first, second) = (of("first", 60), of("second", 5));
    let (first, second) = tokio::join!(
        runner.run(&first, Arc::new(NoCalls), Some(Duration::from_secs(20))),
        runner.run(&second, Arc::new(NoCalls), Some(Duration::from_secs(20))),
    );
    for (ran, name) in [(first.expect("a run"), "first"), (second.expect("a run"), "second")] {
        let mine = format!("{name} {long}");
        assert_eq!(ran.res.get("output"), Some(&bson!([&mine, &mine])), "{name}");
        assert_eq!(ran.req, doc! { "headers": { "x-long": &long, "accept": "*/*", "seen": &mine } }, "{name}");
    }
}

async fn what_an_api_made_is_read_when_a_hook_reads_it(runner: Runner) {
    let rows = bson!([{ "id": 1, "name": "one" }, { "id": 2, "name": "two" }]);
    let cases: Vec<(&str, &str, Option<Bson>)> = vec![
        // What a hook leaves alone does not come back : the backend has it.
        ("left alone", "module.exports = async g => { g.res.shared.seen = true; };", None),
        (
            "read and left as it is",
            "module.exports = async g => { g.res.shared.count = g.res.output.length; };",
            Some(rows.clone()),
        ),
        (
            "changed",
            "module.exports = async g => { g.res.output[0].name = 'changed'; g.res.output.push({ id: 3 }); };",
            Some(bson!([{ "id": 1, "name": "changed" }, { "id": 2, "name": "two" }, { "id": 3 }])),
        ),
        ("put anew", "module.exports = async g => { g.res.output = { rows: 0 }; };", Some(bson!({ "rows": 0 }))),
        ("taken away", "module.exports = async g => { delete g.res.output; };", None),
        (
            "written as JSON with the answer",
            "module.exports = async g => { g.res.shared.text = JSON.stringify(g.res).length > 40; };",
            Some(rows.clone()),
        ),
    ];
    for plain in [true, false] {
        for (name, text, output) in &cases {
            let job = Job {
                plain,
                res: doc! { "errors": [], "output": rows.clone(), "totalCount": 2 },
                ..job(vec![Code { kind: Some("post_hook".to_owned()), ..code(text) }], doc! { "body": {} })
            };
            let ran = runner.run(&job, Arc::new(NoCalls), Some(Duration::from_secs(20))).await.expect("a run");
            assert_eq!(errors(&ran), [], "{name} (plain {plain})");
            assert_eq!(ran.res.get("output"), output.as_ref(), "{name} (plain {plain})");
            assert_eq!(ran.res.get("totalCount"), Some(&bson!(2)), "{name} (plain {plain})");
            // A hook which gave nothing did not answer in the place of its API.
            assert_eq!(ran.res.get("isReturnByUser"), None, "{name} (plain {plain})");
        }
    }
}

/// The number of a range of V8's coverage (`[start, end, count]`), whatever type of number it came as.
fn count_of(range: &Bson) -> Option<f64> {
    match range.as_array()?.get(2)? {
        Bson::Int32(count) => Some(f64::from(*count)),
        #[expect(clippy::cast_precision_loss, reason = "a count of a test is small")]
        Bson::Int64(count) => Some(*count as f64),
        Bson::Double(count) => Some(*count),
        _ => None,
    }
}

/// The function `name` of the script of the coverage of a run whose url `url_is` says, its blocks counted : the counts of
/// its ranges, the function first.
fn counts_of_function(coverage: &Document, url_is: impl Fn(&str) -> bool, name: &str, session: &str) -> Vec<f64> {
    let script = coverage
        .get_array("scripts")
        .expect("the scripts")
        .iter()
        .filter_map(Bson::as_document)
        .find(|script| script.get_str("url").is_ok_and(&url_is))
        .unwrap_or_else(|| panic!("{session} : a script of the coverage is the code of {name} : {coverage}"));
    let function = script
        .get_array("functions")
        .expect("its functions")
        .iter()
        .filter_map(Bson::as_document)
        .find(|function| function.get_str("name").ok() == Some(name))
        .unwrap_or_else(|| panic!("{session} : {name} is one of the functions : {script}"));
    assert_eq!(
        function.get_bool("block").ok(),
        Some(true),
        "{session} : the blocks of {name} are counted : {function}"
    );
    function.get_array("ranges").expect("its ranges").iter().filter_map(count_of).collect()
}

/// Every session of coverage counts the blocks of the code and of the utility classes it uses : the block of an `if`
/// which does not run is counted 0, in the first session of a runner and in the sessions after it. V8 compiles the code
/// again for each session : the code it compiled in an earlier one would count the calls of its functions only, and
/// every line of a function which ran would seem to have run.
async fn every_session_of_coverage_counts_the_blocks_which_did_not_run(runner: Runner) {
    const TAXED: &str = "const Tax = require('utils/Tax');\nasync function main(g) {\n    let tax = 0;\n    if (g.req.body.total > 100) {\n        tax = g.req.body.total * 0.2;\n    }\n    return { tax, rounded: Tax.round(tax) };\n}\nmodule.exports = main;";
    const ROUND: &str = "module.exports = {\n    round: function round(value) {\n        if (value > 0) {\n            return Math.round(value * 100) / 100;\n        }\n        return 0;\n    },\n};";
    let covered = Code { api_category: "CUSTOM_APIS".to_owned(), ..code(TAXED) };
    for session in ["first", "second", "third"] {
        let req = doc! { "body": { "total": 50 }, "coverage": { "sessionId": session, "end": true } };
        let mut covering = job(vec![covered.clone()], req);
        covering.classes = Some(vec![doc! { "name": "Tax", "folderPath": "utils/", "utilityClassCodeJS": ROUND }]);
        let ran = runner.run(&covering, Arc::new(NoCalls), Some(Duration::from_secs(20))).await.expect("a run");
        assert_eq!(errors(&ran), [], "{session}");
        assert_eq!(ran.res.get("output"), Some(&bson!({ "tax": 0, "rounded": 0 })), "{session}");
        let coverage = ran.res.get_document("coverage").unwrap_or_else(|_| panic!("{session} : {:?}", ran.res));
        // Bun has no profiler : the run says so.
        if coverage.get("unavailable").is_some() {
            assert!(runner.runtime().starts_with("bun "), "{session} : {coverage}");
            return;
        }
        let main = counts_of_function(coverage, |url| url.starts_with("am-coverage/CUSTOM_APIS/"), "main", session);
        assert_eq!(main.first(), Some(&1.0), "{session} : main ran once : {main:?}");
        assert!(main.contains(&0.0), "{session} : the block of the if of main did not run : {main:?}");
        let round = counts_of_function(coverage, |url| url.ends_with("/utils/Tax.js"), "round", session);
        assert_eq!(round.first(), Some(&1.0), "{session} : round ran once : {round:?}");
        assert!(round.contains(&0.0), "{session} : the block of the if of round did not run : {round:?}");
    }
}

/// What the code says of the text of a body : its length, and a hash of its letters (FNV-1a of 32 bits).
const MEASURED: &str = "module.exports = async g => {\n    const text = g.req.body.text;\n    let hash = 2166136261;\n    for (let at = 0; at < text.length; at++) {\n        hash ^= text.charCodeAt(at);\n        hash = Math.imul(hash, 16777619) >>> 0;\n    }\n    return { length: text.length, hash, tag: g.req.body.tag };\n};";

/// [`MEASURED`] of a text of ASCII, here.
fn fnv(text: &str) -> f64 {
    let mut hash: u32 = 2_166_136_261;
    for byte in text.bytes() {
        hash ^= u32::from(byte);
        hash = hash.wrapping_mul(16_777_619);
    }
    f64::from(hash)
}

/// A number the code answered, whatever kind it came as.
fn number(value: Option<&Bson>) -> f64 {
    match value {
        Some(Bson::Int32(number)) => f64::from(*number),
        #[expect(clippy::cast_precision_loss, reason = "the numbers of the test are below 2^53")]
        Some(Bson::Int64(number)) => *number as f64,
        Some(Bson::Double(number)) => *number,
        other => panic!("no number : {other:?}"),
    }
}

/// A text of ASCII of `length` letters, which differ from one place to the next.
fn letters(length: usize, seed: usize) -> String {
    (0..length).map(|at| char::from(b'a' + u8::try_from((at * 7 + seed) % 26).expect("a letter"))).collect()
}

async fn a_large_request_arrives_whole_however_its_frame_is_cut(runner: Runner) {
    let measured = |ran: &Ran, text: &str, tag: i32| {
        assert_eq!(errors(ran), [], "{tag}");
        let output = ran.res.get_document("output").unwrap_or_else(|_| panic!("an answer for {tag} : {:?}", ran.res));
        #[expect(clippy::cast_precision_loss, reason = "the lengths of the test are below 2^53")]
        let length = text.len() as f64;
        assert_eq!(number(output.get("length")), length, "{tag}");
        assert_eq!(number(output.get("hash")), fnv(text), "{tag}");
        assert_eq!(number(output.get("tag")), f64::from(tag), "{tag}");
    };
    // Frames of tens of MiB arrive in thousands of pieces, one after the other, with a short one between them.
    for (length, tag) in [(40 << 20, 1), (10, 2), (24 << 20, 3), (0, 4)] {
        let text = letters(length, usize::try_from(tag).expect("a tag"));
        let ran = run(&runner, vec![code(MEASURED)], doc! { "body": { "text": text.as_str(), "tag": tag } }).await;
        measured(&ran, &text, tag);
    }
    // And side by side : the frame of a short run can follow the one of a long run in the same write.
    let (long, short) = (letters(16 << 20, 5), letters(100, 6));
    let (first, second) = tokio::join!(
        run(&runner, vec![code(MEASURED)], doc! { "body": { "text": long.as_str(), "tag": 5 } }),
        run(&runner, vec![code(MEASURED)], doc! { "body": { "text": short.as_str(), "tag": 6 } }),
    );
    measured(&first, &long, 5);
    measured(&second, &short, 6);
}

on_every_runtime!(
    a_large_request_arrives_whole_however_its_frame_is_cut,
    a_date_of_the_request_which_the_code_changed_comes_back,
    a_large_request_is_never_made_a_text_as_a_whole,
    the_parts_of_a_request_are_read_when_the_code_reads_them,
    what_an_api_made_is_read_when_a_hook_reads_it,
    the_mocks_of_a_test_case_answer_values_errors_and_functions_as_often_as_they_say,
    every_session_of_coverage_counts_the_blocks_which_did_not_run,
    code_gets_the_request_and_what_it_returns_is_the_output,
    only_what_the_code_changed_of_the_request_comes_back,
    values_arrive_as_what_they_are,
    bytes_which_are_the_answer_come_back_as_bytes,
    a_list_a_run_which_is_not_plain_answers_with_is_kept_as_the_json_of_its_values,
    an_error_names_the_lines_of_the_code_as_it_was_written,
    what_is_thrown_becomes_the_errors_of_the_answer,
    the_logger_writes_to_the_logs_of_the_answer,
    what_g_sys_is_asked_for_is_done_by_this_process,
    code_finds_every_method_of_g_sys_however_it_looks_at_it,
    a_part_of_g_sys_is_a_plain_object_to_whoever_prints_or_closes_it,
    a_call_which_fails_says_its_reason_as_an_error_does,
    what_code_does_not_wait_for_is_done_all_the_same,
    a_function_of_a_schema_is_called_with_a_value_and_its_row,
    a_request_of_http_the_backend_asks_for_leaves_from_the_runner,
    a_body_which_is_no_text_goes_and_comes_back_as_the_bytes_it_is,
    what_a_hook_returns_ends_the_run_unless_it_is_the_code_of_the_api,
    code_which_exports_an_object_answers_with_it,
    the_enums_of_api_maker_are_the_module_types_under_the_name_of_before_too,
    utility_classes_of_the_account_are_modules_of_its_code,
    runs_wait_without_holding_each_other_up,
    code_which_does_not_end_is_given_up_on_and_a_process_which_ends_is_noticed,
);
