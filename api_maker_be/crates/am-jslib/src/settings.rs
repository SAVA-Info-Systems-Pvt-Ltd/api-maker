//! The settings of an account, run by QuickJS in this process.
//!
//! Settings are the code of an account which describes something to API Maker and runs once, when it is saved : the
//! Basic Info of a custom API or of a token generator, the settings of the APIs of a table or of a system API, a
//! schema, a secret. They are TypeScript, compiled to JavaScript when they are saved, and what
//! their module exports is what is kept : JSON, on its way to the database. Nothing of that needs a sandbox, so the
//! server runs them itself, here.
//!
//! [`run`] runs one piece of settings on a thread of its own, in an engine of its own which is let go with it :
//! nothing one run left is there for the next one, of whatever account. It has a time to end by, a most memory
//! (64 MB) and a most depth of calls, and it reaches nothing of the machine : no file, no network, no variable of
//! the process.
//!
//! What settings find is what [`crate::host`] gives (JavaScript itself, `require('types')`, `console`, the timers,
//! `Buffer`, `process.env` with the variables it is handed, `crypto`), and the utility classes of their account which
//! are written in TypeScript or JavaScript ([`Classes`]). The packages of npm and the other modules of Node.js are in
//! the sandboxes : `require` of one throws, and says so. The answer is the one a runner of JavaScript gives for the
//! same code (`assets/settings.js` follows `runner.js` of `am-sandbox`) : the same value, a function in it as
//! `{ code, hash }`, and what was thrown as the errors of an answer, with the lines of the TypeScript.

use std::cell::RefCell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use rquickjs::{Context, Ctx, Function, Module, Object, Runtime, Value};

pub use crate::host::Host;
use crate::host::thrown;

/// How settings are run (see the file) : run after what they find (`assets/host.js`).
static SETTINGS: &str = include_str!("../assets/settings.js");
/// What settings find, as declarations of TypeScript : what the code editors of settings are given, so that they
/// offer what is there when settings run and nothing else (no package of npm, no other module of Node.js). The
/// module `types` and the utility classes of an account are declared by who knows them.
pub static DECLARATIONS: &str = include_str!("../assets/settings.d.ts");
/// The name settings are compiled under : the one the stack of an error names, as in a runner of JavaScript.
pub const FILE: &str = "MainSandbox.ts";
/// The most memory settings and what they make take.
const MEMORY: usize = 64 << 20;
/// How deep settings may call (the stack of QuickJS), and the stack of the thread they run on.
const STACK: usize = 4 << 20;
const THREAD_STACK: usize = 16 << 20;

/// A utility class of an account, as settings ask for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Class {
    /// Its code as it runs : JavaScript, a CommonJS module.
    pub code: String,
    /// The source map from that code to the code as it was written : empty for none.
    pub map: String,
}

/// Who gives the utility classes of the account, by the name code asks for them with (its folder and its name :
/// `utils/Tax`). None for a name which is no class of the account written in TypeScript or JavaScript.
pub type Classes = Arc<dyn Fn(&str) -> Option<Class> + Send + Sync>;

/// Settings to run.
pub struct Settings {
    /// The code as it runs : JavaScript, a CommonJS module.
    pub code: String,
    /// The source map from that code to the TypeScript : empty for none.
    pub map: String,
    /// The utility classes of the account.
    pub classes: Classes,
    /// What the settings get from this process.
    pub host: Host,
    /// How long the settings may take : code which does not come back is stopped.
    pub patience: Duration,
}

/// What settings describe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Described {
    /// What their module exports, as JSON.
    Value(String),
    /// Nothing : a module which exports a function which returns nothing, or a list.
    Nothing,
}

/// Why settings describe nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// What they threw, as the errors of an answer : the JSON of a list of `{ code, message, stack }`.
    Errors(String),
    /// They did not end in the time they were given.
    TimedOut,
    /// They could not be run, or wait for what never comes : why.
    Stopped(String),
}

/// Who is told what settings describe.
pub type Done = Box<dyn FnOnce(Result<Described, Failure>) + Send>;

/// Runs settings on a thread of their own. `done` is told what they describe, on that thread : it must not wait
/// there.
pub fn run(settings: Settings, done: Done) {
    // The one who is told is taken by who tells : the thread, or this call when no thread starts.
    let told = Arc::new(Mutex::new(Some(done)));
    let tell = Arc::clone(&told);
    let started =
        std::thread::Builder::new().name("am-settings".to_owned()).stack_size(THREAD_STACK).spawn(move || {
            let answer = catch_unwind(AssertUnwindSafe(|| described(&settings)));
            let answer = answer.unwrap_or_else(|_| {
                Err(Failure::Stopped("The settings could not be run : the engine of JavaScript failed.".to_owned()))
            });
            // Taken, then told : who is told is called with nothing held.
            let done = tell.lock().take();
            if let Some(done) = done {
                done(answer);
            }
        });
    if let Err(error) = started {
        tracing::error!(%error, "a thread for settings could not start");
        let done = told.lock().take();
        if let Some(done) = done {
            done(Err(Failure::Stopped(
                "The settings could not be run : no thread could be started for them.".to_owned(),
            )));
        }
    }
}

/// A piece of code compiled under the name of its file, as what makes its module : a function which takes
/// `require`, `module`, `exports`, `__filename` and `__dirname`, and returns what the module exports. The code
/// starts on the second line (`WRAPPER_LINES` of `assets/settings.js`).
fn module_of<'js>(context: &Ctx<'js>, name: &str, code: &str) -> rquickjs::Result<Function<'js>> {
    // A line break before the end : the last line of the code can be a comment.
    let source = format!(
        "export default (function (require, module, exports, __filename, __dirname) {{\n{code}\n; return module.exports;\n}});\n"
    );
    let (module, _evaluated) = Module::declare(context.clone(), name, source)?.eval()?;
    module.get("default")
}

/// What gives settings a utility class of their account (`__amModule`) : what makes its module and its source map,
/// nothing for a name which is no class.
fn giver_of<'js>(context: &Ctx<'js>, classes: Classes) -> rquickjs::Result<Function<'js>> {
    Function::new(context.clone(), move |context: Ctx<'js>, name: String| -> rquickjs::Result<Value<'js>> {
        let Some(class) = classes(&name) else { return Ok(Value::new_undefined(context)) };
        let given = Object::new(context.clone())?;
        given.set("make", module_of(&context, &format!("{name}.js"), &class.code)?)?;
        given.set("map", class.map)?;
        Ok(given.into_value())
    })
}

/// Tells an error as the one of the settings (`__amFailed` of `assets/settings.js`), with its place in the TypeScript.
fn failed<'js>(context: &Ctx<'js>, error: Value<'js>, map: &str) -> Result<(), String> {
    let failed: Function<'_> = context.globals().get("__amFailed").map_err(|error| error.to_string())?;
    failed.call::<_, ()>((error, map)).map_err(|error| thrown(context, error))
}

/// Runs settings on this thread : what they describe.
fn described(settings: &Settings) -> Result<Described, Failure> {
    let not_run = |error: String| Failure::Stopped(format!("The settings could not be run : {error}"));
    let said = |error: rquickjs::Error| error.to_string();
    let runtime = Runtime::new().map_err(|error| not_run(said(error)))?;
    runtime.set_memory_limit(MEMORY);
    runtime.set_max_stack_size(STACK);
    let deadline = Instant::now() + settings.patience;
    // QuickJS was told to stop what ran : code which is stopped may be caught by the promise it runs for, which
    // then only fails, and it is stopped all the same.
    let over: Arc<AtomicBool> = Arc::default();
    let told = Arc::clone(&over);
    runtime.set_interrupt_handler(Some(Box::new(move || {
        let late = Instant::now() > deadline;
        if late {
            told.store(true, Ordering::Release);
        }
        late
    })));
    let context = Context::full(&runtime).map_err(|error| not_run(said(error)))?;
    // What `assets/settings.js` says once the settings settled : what it is (0 what they describe, 3 nothing, 1
    // the errors of the answer), and its JSON.
    let settled: Rc<RefCell<Option<(i32, String)>>> = Rc::default();
    let started = context.with(|context| -> Result<(), String> {
        let globals = context.globals();
        let tell = Rc::clone(&settled);
        let done = Function::new(context.clone(), move |kind: f64, text: String| {
            #[expect(clippy::cast_possible_truncation, reason = "one of three kinds, as it was given")]
            let kind = kind as i32;
            *tell.borrow_mut() = Some((kind, text));
        });
        globals.set("__amDone", done.map_err(said)?).map_err(said)?;
        globals.set("__amModule", giver_of(&context, Arc::clone(&settings.classes)).map_err(said)?).map_err(said)?;
        crate::host::give(&context, &settings.host)?;
        context.eval::<(), _>(SETTINGS).map_err(|error| thrown(&context, error))?;
        match module_of(&context, FILE, &settings.code) {
            Ok(make) => {
                let describe: Function<'_> = globals.get("__amDescribe").map_err(said)?;
                match describe.call::<_, ()>((make, settings.map.as_str())) {
                    // What no code catches (`host::of_the_engine` : the memory is used up) is the error of the settings.
                    Err(rquickjs::Error::Exception) => failed(&context, context.catch(), &settings.map),
                    described => described.map_err(said),
                }
            }
            // What the engine does not compile is the error of the settings.
            Err(rquickjs::Error::Exception) => failed(&context, context.catch(), &settings.map),
            Err(other) => Err(other.to_string()),
        }
    });
    let is_over = || over.load(Ordering::Acquire);
    if is_over() {
        return Err(Failure::TimedOut);
    }
    started.map_err(not_run)?;
    // The jobs of the promises and the timers which are due, until the settings settled or their time is over.
    loop {
        while settled.borrow().is_none() && runtime.is_job_pending() && !is_over() {
            // A job the engine stopped (the memory is used up) leaves its promise waiting for ever : what it was
            // stopped with is the error of the settings.
            let ran = context.with(|context| match crate::host::stopped_job(&context) {
                Some(error) if !is_over() => failed(&context, error, &settings.map),
                _ => Ok(()),
            });
            ran.map_err(not_run)?;
        }
        if is_over() {
            return Err(Failure::TimedOut);
        }
        if let Some((kind, text)) = settled.borrow_mut().take() {
            return match kind {
                0 => Ok(Described::Value(text)),
                3 => Ok(Described::Nothing),
                1 => Err(Failure::Errors(text)),
                _ => Err(not_run("they said nothing which can be read.".to_owned())),
            };
        }
        let wait = context.with(|context| -> Result<f64, String> {
            let tick: Function<'_> = context.globals().get("__amTick").map_err(said)?;
            tick.call(()).map_err(|error| thrown(&context, error))
        });
        if is_over() {
            return Err(Failure::TimedOut);
        }
        let wait = wait.map_err(not_run)?;
        if runtime.is_job_pending() || settled.borrow().is_some() {
            continue;
        }
        if wait < 0.0 {
            return Err(Failure::Stopped("The settings never finished : they wait for what never comes.".to_owned()));
        }
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(Failure::TimedOut);
        }
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "milliseconds until a timer, not negative"
        )]
        std::thread::sleep(Duration::from_millis(wait as u64).min(left));
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;

    use super::*;

    const PATIENCE: Duration = Duration::from_secs(20);
    const TYPES: &str = "\"use strict\";\nexports.EType = { string: 'string', number: 'number' };\nexports.ERequestMethod = { POST: 'POST' };\n";

    /// The utility classes of a test, by their names.
    fn classes_of(classes: &[(&str, &str)]) -> Classes {
        let classes: Vec<(String, String)> =
            classes.iter().map(|(name, code)| ((*name).to_owned(), (*code).to_owned())).collect();
        Arc::new(move |name: &str| {
            classes
                .iter()
                .find(|(known, _)| known == name)
                .map(|(_, code)| Class { code: code.clone(), map: String::new() })
        })
    }

    fn settings(code: &str) -> Settings {
        Settings {
            code: code.to_owned(),
            map: String::new(),
            classes: classes_of(&[]),
            host: Host { types: TYPES, env: Vec::new(), print: Arc::new(|_: &str| {}) },
            patience: PATIENCE,
        }
    }

    fn ran(settings: Settings) -> Result<Described, Failure> {
        let (tell, told) = channel();
        run(settings, Box::new(move |answer| drop(tell.send(answer))));
        told.recv_timeout(Duration::from_secs(60)).expect("an answer")
    }

    /// What settings describe, read as JSON.
    fn value_of(code: &str) -> serde_json::Value {
        match ran(settings(code)) {
            Ok(Described::Value(json)) => serde_json::from_str(&json).expect("JSON"),
            other => panic!("{code} : {other:?}"),
        }
    }

    /// The errors of settings which threw, read as JSON.
    fn errors_of(settings: Settings) -> serde_json::Value {
        match ran(settings) {
            Err(Failure::Errors(json)) => serde_json::from_str(&json).expect("JSON"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn what_the_module_exports_is_what_is_described() {
        let code = "\"use strict\";\nconst T = require(\"types\");\nlet api = { name: 'orders', requestMethod: T.ERequestMethod.POST, path: '/orders', enableCaching: false, list: [1, 'a', null], nested: { deep: true } };\nmodule.exports = api;\n";
        assert_eq!(
            value_of(code),
            serde_json::json!({ "name": "orders", "requestMethod": "POST", "path": "/orders", "enableCaching": false, "list": [1, "a", null], "nested": { "deep": true } })
        );
        // What JSON has no place for is left out, as JSON leaves it out : a date is its text.
        let odd = value_of(
            "module.exports = { at: new Date(Date.UTC(2026, 0, 2)), none: undefined, nan: NaN, list: [undefined, () => 1], id: Symbol('s'), re: /a/g, big: 1e21, small: 0.1 + 0.2 };",
        );
        assert_eq!(odd["at"], "2026-01-02T00:00:00.000Z");
        assert_eq!(odd["nan"], serde_json::Value::Null);
        assert_eq!(odd["re"], serde_json::json!({}));
        assert_eq!((odd["big"].as_f64(), odd["small"].as_f64()), (Some(1e21), Some(0.300_000_000_000_000_04)));
        assert!(odd.get("none").is_none() && odd.get("id").is_none(), "{odd}");
        // A function in a list is its text too.
        assert_eq!(odd["list"], serde_json::json!([null, { "code": "() => 1", "hash": "-1949332687" }]));
        // What is exported one by one is the module.
        assert_eq!(value_of("exports.name = 'a'; exports.count = 2;"), serde_json::json!({ "name": "a", "count": 2 }));
        // A module which exports nothing describes an empty object, and one which exports a plain value that value.
        assert_eq!(value_of("const unused = 1;"), serde_json::json!({}));
        assert_eq!(value_of("module.exports = 5;"), serde_json::json!(5));
        assert_eq!(value_of("module.exports = null;"), serde_json::Value::Null);
        assert_eq!(value_of("module.exports = 'a text';"), serde_json::json!("a text"));
        // A list describes nothing.
        assert_eq!(ran(settings("module.exports = [{ name: 'a test' }];")), Ok(Described::Nothing));
    }

    #[test]
    fn a_function_of_a_schema_is_kept_as_its_text() {
        let code = "const T = require('types');\nlet schema = {\n    title: { __type: T.EType.string, conversions: { conversionFun: (value, row) => value.trim() }, validations: { validatorFun: async function (value) { return value.length > 2 || 'Too short.'; } } },\n    kind: { conversions: { defaults: { defaultFun() { return 'a'; } } } },\n};\nmodule.exports = { schema };\n";
        let described = value_of(code);
        let title = &described["schema"]["title"];
        assert_eq!(title["__type"], "string");
        // The text is the function as it was written, and its hash the one `String.hashCode` of API Maker counts.
        assert_eq!(
            title["conversions"]["conversionFun"],
            serde_json::json!({ "code": "(value, row) => value.trim()", "hash": "2015384139" })
        );
        assert_eq!(
            title["validations"]["validatorFun"]["code"],
            "async function (value) { return value.length > 2 || 'Too short.'; }"
        );
        assert_eq!(
            described["schema"]["kind"]["conversions"]["defaults"]["defaultFun"]["code"],
            "defaultFun() { return 'a'; }"
        );
        // A class is a function : its text.
        assert_eq!(
            value_of("module.exports = { made: class A { b() { return 1; } } };")["made"]["code"],
            "class A { b() { return 1; } }"
        );
    }

    #[test]
    fn a_module_which_exports_a_function_is_asked_what_it_returns() {
        assert_eq!(
            value_of("module.exports = function main(g) { return { body: g.req.body, name: 'made' }; };"),
            serde_json::json!({ "body": {}, "name": "made" })
        );
        // It may wait : a promise, a timer.
        let later = "module.exports = async function main(g) { await new Promise(done => setTimeout(done, 20)); return { waited: true }; };";
        assert_eq!(value_of(later), serde_json::json!({ "waited": true }));
        // What it returns is JSON as it is : a function in it is left out.
        assert_eq!(value_of("module.exports = () => ({ kept: 1, fun: () => 2 });"), serde_json::json!({ "kept": 1 }));
        assert_eq!(ran(settings("module.exports = async () => {};")), Ok(Described::Nothing));
        // Settings call no API, and are told so.
        let errors = errors_of(settings(
            "module.exports = async function main(g) { return await g.sys.db.getAll({ collection: 'a' }); };",
        ));
        let message = errors[0]["message"].as_str().unwrap_or_default();
        assert!(message.starts_with("g.sys.db.getAll can not be called from settings"), "{message}");
        // The errors a function leaves in `g.res.errors` are the errors.
        let errors = errors_of(settings(
            "module.exports = function main(g) { g.res.errors = [{ code: 400, message: 'no' }]; return 1; };",
        ));
        assert_eq!(errors, serde_json::json!([{ "code": 400, "message": "no" }]));
    }

    #[test]
    fn settings_find_types_and_what_of_node_is_here() {
        let printed: Arc<Mutex<String>> = Arc::default();
        let said = Arc::clone(&printed);
        let mut asked = settings(
            "console.log('saving', { a: 1 });\nmodule.exports = { same: require('types') === require('store-types'), stage: process.env.STAGE, home: process.env.HOME === undefined, engine: process.versions.quickjs, sha: require('crypto').createHash('sha256').update('abc').digest('hex'), id: require('node:crypto').randomUUID().length, text: Buffer.from('aGk=', 'base64').toString(), said: require('util').format('%s has %d', 'a', 2), fs: typeof fetch + typeof XMLHttpRequest };",
        );
        asked.host.env = vec![("STAGE".to_owned(), "test".to_owned())];
        asked.host.print = Arc::new(move |text: &str| said.lock().push_str(text));
        let Ok(Described::Value(json)) = ran(asked) else { panic!("a value") };
        let described: serde_json::Value = serde_json::from_str(&json).expect("JSON");
        assert_eq!(
            described,
            serde_json::json!({ "same": true, "stage": "test", "home": true, "engine": "1", "sha": "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad", "id": 36, "text": "hi", "said": "a has 2", "fs": "undefinedundefined" })
        );
        assert_eq!(printed.lock().as_str(), "saving { a: 1 }\n");
    }

    #[test]
    fn a_package_of_npm_is_not_here_and_settings_are_told() {
        for name in ["lodash", "fs", "node:path", "./next", "utils/Missing"] {
            let errors =
                errors_of(settings(&format!("const found = require('{name}');\nmodule.exports = {{ found }};")));
            let message = errors[0]["message"].as_str().unwrap_or_default();
            assert!(
                message.starts_with(&format!("Cannot find module '{name}' : settings are run by the server itself")),
                "{message}"
            );
            assert!(message.ends_with("not the packages of npm, nor the other modules of Node.js."), "{message}");
            assert_eq!(errors[0]["code"], 500);
        }
        // Settings which catch that go on.
        assert_eq!(
            value_of(
                "let found; try { found = require('lodash'); } catch (e) { found = e.code; }\nmodule.exports = { found };"
            ),
            serde_json::json!({ "found": "MODULE_NOT_FOUND" })
        );
    }

    #[test]
    fn settings_use_the_utility_classes_of_their_account() {
        let round = "\"use strict\";\nObject.defineProperty(exports, \"__esModule\", { value: true });\nexports.round = (value) => Math.round(value * 100) / 100;\nexports.loaded = (globalThis.__loaded = (globalThis.__loaded || 0) + 1);\n";
        let tax = "\"use strict\";\nconst Round = require('./Round');\nconst Types = require('types');\nclass Tax { static of(amount) { return Round.round(amount * 0.2); } }\nmodule.exports = { Tax, kinds: [Types.EType.number], again: require('utils/Round').loaded };\n";
        let mut asked = settings(
            "const { Tax, kinds, again } = require('utils/Tax');\nconst Round = require('utils/Round.js');\nmodule.exports = { tax: Tax.of(10.126), kinds, again, loaded: Round.loaded, rounded: Round.round(1.005 * 3) };",
        );
        asked.classes = classes_of(&[("utils/Round", round), ("utils/Tax", tax)]);
        let Ok(Described::Value(json)) = ran(asked) else { panic!("a value") };
        // Each class ran once, whoever asked for it and by whichever name.
        assert_eq!(json, r#"{"tax":2.03,"kinds":["number"],"again":1,"loaded":1,"rounded":3.01}"#);
        // A class which asks for a package of npm can not be used by settings : its own `require` says so.
        let mut asked = settings("module.exports = require('utils/Dates');");
        asked.classes =
            classes_of(&[("utils/Dates", "const dayjs = require('dayjs');\nmodule.exports = { now: () => dayjs() };")]);
        let errors = errors_of(asked);
        assert!(
            errors[0]["message"].as_str().is_some_and(|message| message.starts_with("Cannot find module 'dayjs'")),
            "{errors}"
        );
        // The stack names the class, then the settings.
        let stack: Vec<&str> =
            errors[0]["stack"].as_array().expect("a stack").iter().filter_map(serde_json::Value::as_str).collect();
        assert_eq!(stack.len(), 3, "{stack:?}");
        assert!(stack[1].contains("(utils/Dates.ts:1:"), "{stack:?}");
        assert!(stack[2].starts_with("    at fn (MainSandbox.ts:1:"), "{stack:?}");
        // A class named as what Node.js has is the class.
        let mut asked = settings("module.exports = require('util');");
        asked.classes = classes_of(&[("util", "module.exports = { mine: true };")]);
        assert_eq!(ran(asked), Ok(Described::Value(r#"{"mine":true}"#.to_owned())));
    }

    #[test]
    fn what_settings_throw_is_the_error_of_the_answer_with_the_lines_of_the_typescript() {
        // Compiled by swc from : line 1 `import * as T from 'types';`, 2 empty, 3 `function check(name: string) {`,
        // 4 `    if (!name) throw new Error('A name, please.');`, 5 `    return name;`, 6 `}`, 7 `let api = { name: check('') };`,
        // 8 `module.exports = api;`.
        let code = "\"use strict\";\nObject.defineProperty(exports, \"__esModule\", {\n    value: true\n});\nfunction check(name) {\n    if (!name) throw new Error('A name, please.');\n    return name;\n}\nlet api = {\n    name: check('')\n};\nmodule.exports = api;\n";
        let map = r#"{"version":3,"sources":["main.ts"],"names":["check","name","Error","api","module","exports"],"mappings":";;;;AAEA,SAASA,MAAMC,IAAY;IACvB,IAAI,CAACA,MAAM,MAAM,IAAIC,MAAM;IAC3B,OAAOD;AACX;AACA,IAAIE,MAAM;IAAEF,MAAMD,MAAM;AAAI;AAC5BI,OAAOC,OAAO,GAAGF"}"#;
        let mut asked = settings(code);
        asked.map = map.to_owned();
        let errors = errors_of(asked);
        assert_eq!(errors[0]["code"], 500);
        assert_eq!(errors[0]["message"], "A name, please.");
        let stack: Vec<&str> =
            errors[0]["stack"].as_array().expect("a stack").iter().filter_map(serde_json::Value::as_str).collect();
        assert_eq!(stack[0], "Error: A name, please.");
        assert!(stack[1].starts_with("    at check (MainSandbox.ts:4:"), "{stack:?}");
        assert!(stack[2].starts_with("    at fn (MainSandbox.ts:7:"), "{stack:?}");
        assert_eq!(stack.len(), 3, "nothing of what runs the settings : {stack:?}");
        // Without a map the lines are the ones of the code which ran.
        let errors = errors_of(settings(code));
        assert!(
            errors[0]["stack"][1].as_str().is_some_and(|line| line.starts_with("    at check (MainSandbox.ts:6:")),
            "{errors}"
        );
        // An error of the engine says what V8 says of the same.
        let errors = errors_of(settings("const api = undefined;\nmodule.exports = { name: api.name };"));
        assert_eq!(errors[0]["message"], "Cannot read properties of undefined (reading 'name')");
        assert_eq!(errors[0]["stack"][0], "TypeError: Cannot read properties of undefined (reading 'name')");
        // What is thrown and is no error : a text, an object, a list (which is the errors themselves), nothing.
        assert_eq!(
            errors_of(settings("throw 'only words';")),
            serde_json::json!([{ "code": 500, "message": "only words" }])
        );
        assert_eq!(
            errors_of(settings("throw { message: 'an object', field: 'name' };")),
            serde_json::json!([{ "code": 500, "message": "an object" }])
        );
        assert_eq!(
            errors_of(settings(
                "throw [{ code: 400, message: 'Give a name.' }, { code: 400, message: 'Give a path.' }];"
            )),
            serde_json::json!([{ "code": 400, "message": "Give a name." }, { "code": 400, "message": "Give a path." }])
        );
        assert_eq!(errors_of(settings("throw null;")), serde_json::json!([{ "code": 500, "message": null }]));
        // What can not be written as JSON is the error of the settings.
        let errors = errors_of(settings("const api = { name: 'a' }; api.self = api;\nmodule.exports = api;"));
        assert!(errors[0]["message"].as_str().is_some_and(|message| message.contains("circular")), "{errors}");
        // What the engine does not compile says so.
        let errors = errors_of(settings("module.exports = { name: 'a' ;"));
        assert!(errors[0]["message"].as_str().is_some_and(|message| !message.is_empty()), "{errors}");
        assert!(errors[0]["stack"][0].as_str().is_some_and(|line| line.starts_with("SyntaxError: ")), "{errors}");
    }

    #[test]
    fn settings_which_nest_deep_are_an_error_of_the_settings() {
        // The engine reads and runs code by walking it : it stops where its own stack ends (`STACK`), and says so. The
        // stack of its thread is taller (`THREAD_STACK`), so the process goes on.
        for (what, code) in [
            ("brackets", format!("module.exports = {}1{};", "[".repeat(200_000), "]".repeat(200_000))),
            ("brackets which do not close", "(".repeat(500_000)),
            ("objects", format!("module.exports = {}1{};", "{a:".repeat(100_000), "}".repeat(100_000))),
            ("functions which call themselves", "const again = () => again(); module.exports = again();".to_owned()),
            (
                "a value which holds itself, written as JSON",
                "const a = []; let b = a; for (let i = 0; i < 1e6; i++) { b[0] = []; b = b[0]; } module.exports = a;"
                    .to_owned(),
            ),
        ] {
            match ran(settings(&code)) {
                Err(Failure::Errors(json)) => {
                    let errors: serde_json::Value = serde_json::from_str(&json).expect("JSON");
                    assert_eq!(errors[0]["code"], 500, "{what} : {errors}");
                }
                other => panic!("{what} : {other:?}"),
            }
        }
        // A text put together from a hundred thousand pieces is no deep code for the engine : it is what it says.
        let sum = format!("module.exports = {{ text: 'a'{} }};", " + 'b'".repeat(100_000));
        assert_eq!(value_of(&sum)["text"].as_str().map(str::len), Some(100_001));
        // The next settings run as if nothing had happened.
        assert_eq!(value_of("module.exports = { fine: true };"), serde_json::json!({ "fine": true }));
    }

    #[test]
    fn settings_which_do_not_come_back_are_stopped() {
        let started = Instant::now();
        let mut looping = settings("for (;;) {}\nmodule.exports = {};");
        looping.patience = Duration::from_millis(300);
        assert_eq!(ran(looping), Err(Failure::TimedOut));
        // Code which catches everything is stopped all the same.
        let mut catching = settings("for (;;) { try { for (;;) {} } catch (e) {} }");
        catching.patience = Duration::from_millis(300);
        assert_eq!(ran(catching), Err(Failure::TimedOut));
        // So is a function which waits for a timer which is too far.
        let mut waiting = settings("module.exports = () => new Promise(done => setTimeout(done, 60000));");
        waiting.patience = Duration::from_millis(300);
        assert_eq!(ran(waiting), Err(Failure::TimedOut));
        // Stopped inside a job of its promises : such a job fails, and the process goes on (`host::stopped_job`).
        for code in [
            "module.exports = async () => { for (;;) await null; };",
            "module.exports = () => new Promise(() => { const spin = () => { Promise.resolve().then(spin); }; spin(); });",
            "module.exports = async () => { await 1; for (;;) {} };",
        ] {
            let mut spinning = settings(code);
            spinning.patience = Duration::from_millis(300);
            assert_eq!(ran(spinning), Err(Failure::TimedOut), "{code}");
        }
        // A chain of promises which grows without end (each waits for the next) is ended by its time or by its memory,
        // whichever comes first : either way the run ends and says so, and the next settings run.
        let mut growing = settings(
            "module.exports = () => new Promise(() => { const spin = () => Promise.resolve().then(spin); spin(); });",
        );
        growing.patience = Duration::from_millis(300);
        let ended = ran(growing);
        assert!(matches!(ended, Err(Failure::TimedOut | Failure::Stopped(_))), "{ended:?}");
        assert_eq!(
            ran(settings("module.exports = { next: true };")),
            Ok(Described::Value(r#"{"next":true}"#.to_owned()))
        );
        assert!(started.elapsed() < Duration::from_secs(20), "{:?}", started.elapsed());
        // What waits for what never comes is told at once.
        let started = Instant::now();
        let never = ran(settings("module.exports = () => new Promise(() => {});"));
        assert_eq!(
            never,
            Err(Failure::Stopped("The settings never finished : they wait for what never comes.".to_owned()))
        );
        assert!(started.elapsed() < Duration::from_secs(5), "{:?}", started.elapsed());
    }

    #[test]
    fn settings_have_a_most_memory_and_a_most_depth() {
        let errors = errors_of(settings("const all = []; for (;;) all.push(new Array(100000).fill('x'.repeat(100)));"));
        assert!(errors[0]["message"].as_str().is_some_and(|message| message.contains("memory")), "{errors}");
        // The same behind a promise, which nothing settles then : it is said at once, not when their time is over.
        let started = Instant::now();
        let errors = errors_of(settings(
            "module.exports = async () => { await 1; const all = []; for (;;) all.push(new Array(100000).fill('x'.repeat(100))); };",
        ));
        assert!(errors[0]["message"].as_str().is_some_and(|message| message.contains("memory")), "{errors}");
        assert!(started.elapsed() < PATIENCE, "{:?}", started.elapsed());
        let errors = errors_of(settings("const deep = () => deep(); deep();"));
        assert!(
            errors[0]["message"].as_str().is_some_and(|message| message.to_lowercase().contains("stack")),
            "{errors}"
        );
        // The next settings run as if nothing was : each has an engine of its own.
        assert_eq!(value_of("module.exports = { fine: true };"), serde_json::json!({ "fine": true }));
    }

    #[test]
    fn nothing_one_run_left_is_there_for_the_next() {
        assert_eq!(
            value_of(
                "globalThis.left = 1; Object.prototype.poisoned = true; Array.prototype.map = () => 'gone'; module.exports = { set: true };"
            ),
            serde_json::json!({ "set": true })
        );
        assert_eq!(
            value_of(
                "module.exports = { left: typeof left, poisoned: ({}).poisoned === undefined, mapped: [1, 2].map(n => n * 2) };"
            ),
            serde_json::json!({ "left": "undefined", "poisoned": true, "mapped": [2, 4] })
        );
        // What this process gives the settings is not theirs to call.
        let reached = value_of(
            "module.exports = { host: typeof __amHost, done: typeof __amDone, module: typeof __amModule, print: typeof __amPrint, hash: typeof __amHash };",
        );
        assert_eq!(
            reached,
            serde_json::json!({ "host": "undefined", "done": "undefined", "module": "undefined", "print": "undefined", "hash": "undefined" })
        );
    }

    /// What the declarations for the editors (`assets/settings.d.ts`) declare, read as text : the globals, the
    /// modules with what each exports, and the members of everything which has members.
    #[derive(Debug, Default)]
    struct Declared {
        /// `declare const`, `declare let`, `declare function` : each name once.
        globals: Vec<String>,
        /// `declare module 'name'` : the name, and what it exports which is there when code runs (functions,
        /// constants, classes), or the module it is (`export * from`).
        modules: Vec<(String, Vec<String>, Option<String>)>,
        /// The members of what has some, by what holds them : `console`, `process`, `crypto webcrypto` (a constant
        /// of a module), `buffer Buffer` (an interface or a class of a module).
        members: Vec<(String, Vec<String>)>,
    }

    /// The first name of a text : its letters, digits, `_` and `$`.
    fn name_at(text: &str) -> String {
        text.chars().take_while(|letter| letter.is_ascii_alphanumeric() || *letter == '_' || *letter == '$').collect()
    }

    fn declared() -> Declared {
        let mut declared = Declared::default();
        // What the lines are inside of : a module, and what holds members there or at the top.
        let mut module: Option<usize> = None;
        let mut holder: Option<usize> = None;
        for line in DECLARATIONS.lines() {
            let text = line.trim();
            if text.is_empty() || text.starts_with("//") || text.starts_with("/*") || text.starts_with('*') {
                continue;
            }
            if let Some(at) = holder {
                if text.starts_with('}') {
                    holder = None;
                    continue;
                }
                let member = name_at(text.trim_start_matches("readonly ").trim_start_matches("static "));
                if !member.is_empty() && !declared.members[at].1.contains(&member) {
                    declared.members[at].1.push(member);
                }
                continue;
            }
            if let Some(named) = text.strip_prefix("declare module '") {
                declared.modules.push((named.split('\'').next().unwrap_or_default().to_owned(), Vec::new(), None));
                module = Some(declared.modules.len() - 1);
                continue;
            }
            if let Some(at) = module {
                if text.starts_with('}') {
                    module = None;
                    continue;
                }
                if let Some(of) = text.strip_prefix("export * from '") {
                    declared.modules[at].2 = Some(of.split('\'').next().unwrap_or_default().to_owned());
                    continue;
                }
                let Some(exported) = text.strip_prefix("export ") else { continue };
                let (kind, rest) = exported.split_once(' ').unwrap_or((exported, ""));
                let name = name_at(rest);
                // Types are no values : nothing of them is there when code runs.
                if matches!(kind, "function" | "const" | "class") && !declared.modules[at].1.contains(&name) {
                    declared.modules[at].1.push(name.clone());
                }
                if text.ends_with('{') && matches!(kind, "const" | "class" | "interface") {
                    declared.members.push((format!("{} {name}", declared.modules[at].0), Vec::new()));
                    holder = Some(declared.members.len() - 1);
                }
                continue;
            }
            let Some(global) = text.strip_prefix("declare ") else { continue };
            let (kind, rest) = global.split_once(' ').unwrap_or((global, ""));
            let name = name_at(rest);
            assert!(matches!(kind, "const" | "let" | "function"), "`{text}` : what is declared at the top is a value");
            if !declared.globals.contains(&name) {
                declared.globals.push(name.clone());
            }
            if text.ends_with('{') {
                declared.members.push((name, Vec::new()));
                holder = Some(declared.members.len() - 1);
            }
        }
        declared
    }

    /// The editors of settings are given `assets/settings.d.ts` : what it declares is what is there when settings
    /// run, name for name. A name added to the file without being in `host.js`, or the other way, fails here.
    #[test]
    fn settings_find_what_their_editors_are_told() {
        let told = declared();
        // The file was read : what it is known to hold is there.
        for global in [
            "Buffer",
            "crypto",
            "TextEncoder",
            "TextDecoder",
            "console",
            "setTimeout",
            "process",
            "global",
            "module",
            "exports",
            "require",
            "__filename",
            "__dirname",
        ] {
            assert!(told.globals.iter().any(|name| name == global), "no `{global}` among {:?}", told.globals);
        }
        let modules: Vec<&str> = told.modules.iter().map(|(name, ..)| name.as_str()).collect();
        assert_eq!(modules, ["buffer", "node:buffer", "crypto", "node:crypto", "util", "node:util"]);

        // 1. Every global which is declared is there, and is what it is declared as.
        let looked: Vec<String> = told.globals.iter().map(|name| format!("{name:?}: typeof {name}")).collect();
        let found = value_of(&format!("module.exports = {{ {} }};", looked.join(", ")));
        for name in &told.globals {
            let kind = found[name.as_str()].as_str().unwrap_or_default();
            let wanted: &[&str] = match name.as_str() {
                "console" | "process" | "crypto" | "module" | "exports" | "global" => &["object"],
                "__filename" | "__dirname" => &["string"],
                _ => &["function"],
            };
            assert!(wanted.contains(&kind), "`{name}` is declared, and is `{kind}` when settings run");
        }

        // 2. A module which is declared is there, and exports what is declared of it : no less, and no more (what
        //    is there and is not declared is never offered).
        for (name, exports, same_as) in &told.modules {
            if let Some(other) = same_as {
                assert_eq!(
                    value_of(&format!("module.exports = require({name:?}) === require({other:?});")),
                    serde_json::json!(true),
                    "{name} is {other}"
                );
                continue;
            }
            // (In an object : settings which export a list describe nothing.)
            let mut there: Vec<String> = serde_json::from_value(
                value_of(&format!("module.exports = {{ names: Object.keys(require({name:?})) }};"))["names"].clone(),
            )
            .expect("names");
            let mut wanted = exports.clone();
            there.sort();
            wanted.sort();
            assert_eq!(there, wanted, "what `{name}` exports");
        }

        // 3. The members which are declared are there. What holds them when settings run :
        let holders = [
            ("console", "console"),
            ("process", "process"),
            ("crypto webcrypto", "require('crypto').webcrypto"),
            ("buffer Buffer", "Buffer.alloc(1)"),
            ("buffer BufferConstructor", "Buffer"),
            ("crypto Hash", "require('crypto').createHash('md5')"),
            ("util TextEncoder", "new TextEncoder()"),
            ("util TextDecoder", "new TextDecoder()"),
        ];
        for (holder, members) in &told.members {
            let Some((_, made)) = holders.iter().find(|(name, _)| name == holder) else {
                panic!("`{holder}` has members : say here what holds them when settings run")
            };
            assert!(!members.is_empty(), "`{holder}` declares no member");
            let looked: Vec<String> =
                members.iter().map(|member| format!("{member:?}: typeof held[{member:?}]")).collect();
            let found = value_of(&format!("const held = {made};\nmodule.exports = {{ {} }};", looked.join(", ")));
            for member in members {
                assert_ne!(
                    found[member.as_str()],
                    "undefined",
                    "`{holder}.{member}` is declared, and is not there when settings run"
                );
            }
        }
        assert_eq!(
            told.members.len(),
            holders.len(),
            "{:?}",
            told.members.iter().map(|(holder, _)| holder).collect::<Vec<_>>()
        );
        // `console` and `process` hold nothing which is not declared : what Node.js has more of them is not here.
        for (holder, members) in
            told.members.iter().filter(|(holder, _)| matches!(holder.as_str(), "console" | "process"))
        {
            let mut there: Vec<String> = serde_json::from_value(
                value_of(&format!("module.exports = {{ names: Object.keys({holder}) }};"))["names"].clone(),
            )
            .expect("names");
            let mut wanted = members.clone();
            there.sort();
            wanted.sort();
            assert_eq!(there, wanted, "{holder}");
        }
        // What `crypto` is without `require` is what its module names `webcrypto`.
        assert_eq!(
            value_of(
                "module.exports = crypto === require('crypto').webcrypto && Buffer === require('buffer').Buffer && TextEncoder === require('util').TextEncoder;"
            ),
            serde_json::json!(true)
        );
        // The hashes which are declared are the ones which are here : each makes a hash, and no other name does.
        let names = DECLARATIONS
            .lines()
            .find_map(|line| line.trim().strip_prefix("export type HashName = "))
            .expect("the hashes");
        let hashes: Vec<&str> =
            names.trim_end_matches(';').split('|').map(|name| name.trim().trim_matches('\'')).collect();
        assert_eq!(hashes, ["md5", "sha1", "sha256", "sha384", "sha512"]);
        for hash in &hashes {
            assert!(
                value_of(&format!(
                    "module.exports = require('crypto').createHash({hash:?}).update('a').digest('hex');"
                ))
                .as_str()
                .is_some_and(|hex| hex.len() >= 32),
                "{hash}"
            );
        }
        for none in ["sha3-256", "ripemd160", "whirlpool"] {
            let errors = errors_of(settings(&format!("require('crypto').createHash({none:?});")));
            assert_eq!(errors[0]["message"], "Digest method not supported", "{none}");
        }
        // The encodings which are declared are the ones a text of bytes can be written in.
        let names = DECLARATIONS
            .lines()
            .find_map(|line| line.trim().strip_prefix("export type BufferEncoding = "))
            .expect("the encodings");
        let encodings: Vec<&str> =
            names.trim_end_matches(';').split('|').map(|name| name.trim().trim_matches('\'')).collect();
        assert_eq!(encodings, ["utf8", "utf-8", "hex", "base64", "base64url", "latin1", "binary", "ascii"]);
        for encoding in &encodings {
            assert_eq!(
                value_of(&format!(
                    "module.exports = Buffer.from(Buffer.from('hi').toString({encoding:?}), {encoding:?}).toString();"
                )),
                serde_json::json!("hi"),
                "{encoding}"
            );
        }

        // 4. What the editors are not told is not there : the other modules of Node.js, the packages of npm, and
        //    what a browser or Node.js has besides JavaScript itself.
        for name in [
            "fs",
            "path",
            "os",
            "http",
            "https",
            "net",
            "child_process",
            "stream",
            "events",
            "url",
            "zlib",
            "worker_threads",
            "node:fs",
            "lodash",
            "moment",
        ] {
            assert!(!modules.contains(&name), "`{name}` is declared");
            let errors = errors_of(settings(&format!("require({name:?});")));
            assert_eq!(errors[0]["code"], 500, "{name}");
            assert!(
                errors[0]["message"]
                    .as_str()
                    .is_some_and(|message| message.starts_with(&format!("Cannot find module '{name}'"))),
                "{name} : {errors}"
            );
        }
        let absent = [
            "fetch",
            "URL",
            "URLSearchParams",
            "structuredClone",
            "atob",
            "btoa",
            "AbortController",
            "XMLHttpRequest",
            "WebSocket",
            "window",
            "document",
            "navigator",
            "Deno",
            "Bun",
        ];
        let looked: Vec<String> = absent.iter().map(|name| format!("{name:?}: typeof {name}")).collect();
        let found = value_of(&format!("module.exports = {{ {} }};", looked.join(", ")));
        for name in absent {
            assert_eq!(found[name], "undefined", "`{name}` is there when settings run, and the editors are not told");
            assert!(!told.globals.iter().any(|global| global == name), "`{name}` is declared");
        }
        // One name the editors do offer is not there : `Intl` is declared by the library of JavaScript TypeScript reads
        // (`lib.es5.d.ts`), which no file of declarations can take a name out of, and QuickJS has none. Said to the
        // people who write settings where settings are described ; a QuickJS which gets it makes this line fail.
        assert_eq!(value_of("module.exports = { intl: typeof Intl };"), serde_json::json!({ "intl": "undefined" }));
        // What only looks like it is there is not : the module of settings is no module of Node.js.
        assert_eq!(
            value_of(
                "module.exports = { exit: typeof process.exit, argv: typeof process.argv, time: typeof console.time, read: typeof Buffer.alloc(1).readUInt8 };"
            ),
            serde_json::json!({ "exit": "undefined", "argv": "undefined", "time": "undefined", "read": "undefined" })
        );
    }

    #[test]
    fn many_settings_run_side_by_side() {
        let started = Instant::now();
        let waiting: Vec<_> = (0..40)
            .map(|number| {
                let (tell, told) = channel();
                run(settings(&format!("module.exports = {{ number: {number}, list: Array.from({{ length: 50 }}, (_, at) => at * {number}) }};")), Box::new(move |answer| drop(tell.send(answer))));
                told
            })
            .collect();
        for (number, told) in waiting.into_iter().enumerate() {
            let Ok(Described::Value(json)) = told.recv_timeout(Duration::from_secs(60)).expect("an answer") else {
                panic!("a value")
            };
            assert!(json.starts_with(&format!(r#"{{"number":{number},"#)), "{json}");
        }
        assert!(started.elapsed() < Duration::from_secs(30), "{:?}", started.elapsed());
    }
}
