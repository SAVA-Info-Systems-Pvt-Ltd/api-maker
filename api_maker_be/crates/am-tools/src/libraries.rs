//! The libraries of JavaScript the pages of the admin panel ask for, run by QuickJS : the answers are the ones of the
//! very libraries, without Node.js.
//!
//! - quicktype-core, the models (classes, interfaces, structs) of a JSON value in 20 languages
//!   (`POST /api/sites/mock/get-model-from-json`, `QuickTypeUtils.generateInterfaceFromJson`) : [`model_from_json`].
//! - postman-code-generators, a request as code in 37 languages and their variants (`POST
//!   /api/sites/postman/language-list` and `/get-snippet`, `PostmanCGUtils`) : [`snippet_languages`] and [`snippet`].
//!
//! The bundles (`assets/*.js.br`) are written by `tools/js/bundle_js_libraries.mjs` from the packages of
//! `tools/package.json` (`assets/versions.json`). Each library runs on a thread of its own : it is loaded the first time
//! it is asked for, and let go when nothing asked for it for a while. The thread ends with it, what the library held is
//! given back to the system ([`memory::give_back`]), and the next call starts another thread. The program itself ends
//! when the server has nothing more to ask, which gives everything back. A call blocks while it runs.

use std::io::Read as _;
use std::sync::mpsc::{Receiver, RecvTimeoutError, SendError, Sender, channel};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use am_tools_client::Library;
use parking_lot::Mutex;
use rquickjs::{Context, Function, Runtime};
use serde_json::Value;

use crate::memory;

/// What the libraries find in a browser or in Node.js and QuickJS has not, and how a call is made.
static PRELUDE: &str = include_str!("../assets/prelude.js");
/// The libraries are let go, and their threads end, when nothing asked for them for this long.
#[cfg(not(test))]
const IDLE: Duration = Duration::from_secs(600);
#[cfg(test)]
const IDLE: Duration = Duration::from_millis(500);
/// A call which runs longer is stopped : no input of the pages takes more than a fraction of a second.
const MOST_TIME: Duration = Duration::from_secs(30);

/// The bundle of a library, compressed.
fn bundle(library: Library) -> &'static [u8] {
    match library {
        Library::Quicktype => include_bytes!("../assets/quicktype.js.br"),
        Library::Postman => include_bytes!("../assets/postman.js.br"),
    }
}

/// Where the thread of a library takes its jobs, while it runs : `None` before the first call, and once the thread
/// ended. The thread ends under this lock, so a job given here is a job the thread takes.
fn worker(library: Library) -> &'static Mutex<Option<Sender<Job>>> {
    static QUICKTYPE: Mutex<Option<Sender<Job>>> = Mutex::new(None);
    static POSTMAN: Mutex<Option<Sender<Job>>> = Mutex::new(None);
    match library {
        Library::Quicktype => &QUICKTYPE,
        Library::Postman => &POSTMAN,
    }
}

/// The versions of the libraries bundled, as `{ "package": "version" }`.
#[must_use]
pub fn versions() -> &'static str {
    include_str!("../assets/versions.json")
}

/// The models of a JSON value in a language of quicktype (`TypeScript`, `C#`, `Go`, …), named `class_name`, without
/// the code which reads and writes them (`just-types`) : its lines.
///
/// # Errors
///
/// What quicktype threw (a language it does not know), or that it could not run.
pub fn model_from_json(language: &str, class_name: &str, json: &Value) -> Result<Vec<String>, String> {
    let made =
        call(Library::Quicktype, "model", &Value::Array(vec![language.into(), class_name.into(), json.clone()]))?;
    match made {
        Value::Array(lines) => {
            Ok(lines.into_iter().map(|line| line.as_str().map(str::to_owned).unwrap_or_default()).collect())
        }
        other => Err(format!("quicktype answered no lines : {other}")),
    }
}

/// The languages a request can be written in : one row per variant (`{ key, label: "cURL - cURL", syntax_mode,
/// variant }`), as api_maker_be lists them.
///
/// # Errors
///
/// That the library could not run.
pub fn snippet_languages() -> Result<Value, String> {
    static LIST: OnceLock<Value> = OnceLock::new();
    if let Some(list) = LIST.get() {
        return Ok(list.clone());
    }
    let list = call(Library::Postman, "languageList", &Value::Array(Vec::new()))?;
    Ok(LIST.get_or_init(|| list).clone())
}

/// A request written in a language (`PostmanCGUtils.getSampleForNodeJs`) : `{ key, variant, options?, url, method,
/// header, body, bodyMode, queryParams }`. Empty without a language or a variant.
///
/// # Errors
///
/// What the generator threw (a language it does not know, a header without a value…), or that it could not run.
pub fn snippet(payload: &Value) -> Result<String, String> {
    match call(Library::Postman, "snippet", &Value::Array(vec![payload.clone()]))? {
        Value::String(code) => Ok(code),
        Value::Null => Ok(String::new()),
        other => Ok(other.to_string()),
    }
}

/// A call of a function of a library : its arguments and its value as JSON.
struct Job {
    function: String,
    arguments: String,
    reply: Sender<Result<Value, String>>,
}

/// Calls a function of a library with arguments (a JSON array) : its value.
///
/// # Errors
///
/// What the function threw, or that the library could not run.
pub fn call(library: Library, function: &str, arguments: &Value) -> Result<Value, String> {
    let stopped = || format!("the thread of {} stopped", library.name());
    let (reply, answer) = channel();
    let job = Job { function: function.to_owned(), arguments: arguments.to_string(), reply };
    hand_over(library, job).map_err(|()| stopped())?;
    answer.recv().map_err(|_| stopped())?
}

/// Gives a job to the thread of a library, started for it when none runs.
fn hand_over(library: Library, job: Job) -> Result<(), ()> {
    let mut worker = worker(library).lock();
    let job = match worker.as_ref() {
        Some(sender) => match sender.send(job) {
            Ok(()) => return Ok(()),
            // The thread is gone without a word (a panic) : another one takes the job.
            Err(SendError(job)) => job,
        },
        None => job,
    };
    let (sender, receiver) = channel::<Job>();
    let started = std::thread::Builder::new()
        .name(format!("am-tools-{}", library.name()))
        .stack_size(64 << 20)
        .spawn(move || work(library, &receiver));
    if let Err(error) = started {
        tracing::error!(%error, library = library.name(), "the thread of a library of JavaScript could not start");
        *worker = None;
        return Err(());
    }
    sender.send(job).map_err(|_| ())?;
    *worker = Some(sender);
    Ok(())
}

/// QuickJS with a library, and the time its call has to end by.
struct Loaded {
    runtime: Runtime,
    context: Context,
    deadline: Arc<Mutex<Option<Instant>>>,
}

/// The loop of the thread of a library : loaded for its first job, and the thread ends after a while without one, the
/// library with it.
fn work(library: Library, jobs: &Receiver<Job>) {
    let mut loaded: Option<Loaded> = None;
    loop {
        let job = match jobs.recv_timeout(IDLE) {
            Ok(job) => job,
            Err(RecvTimeoutError::Timeout) => {
                // Under the lock jobs are given under : a job given before is taken, one given after starts another
                // thread.
                let mut worker = worker(library).lock();
                match jobs.try_recv() {
                    Ok(job) => job,
                    Err(_) => {
                        *worker = None;
                        break;
                    }
                }
            }
            Err(RecvTimeoutError::Disconnected) => break,
        };
        if loaded.is_none() {
            match load(library) {
                Ok(library) => loaded = Some(library),
                Err(error) => {
                    let _ = job.reply.send(Err(error));
                    continue;
                }
            }
        }
        let Some(library) = &loaded else { continue };
        let made = run(library, &job.function, &job.arguments);
        // A library which ran out of time or memory may be left half way : it is loaded again for the next call.
        let broken = matches!(&made, Err(error) if error.starts_with(STOPPED));
        let _ = job.reply.send(made);
        if broken {
            loaded = None;
        }
    }
    // What the library held is free : the allocator of C gives it back to the system, which it does not by itself.
    drop(loaded);
    memory::give_back();
}

/// The start of the message of a call stopped by its deadline or its memory.
const STOPPED: &str = "stopped : ";

/// Runs a call : its promise, then the timers it set, until it settles.
fn run(library: &Loaded, function: &str, arguments: &str) -> Result<Value, String> {
    *library.deadline.lock() = Some(Instant::now() + MOST_TIME);
    let result = settle(library, function, arguments);
    *library.deadline.lock() = None;
    let result = result?;
    if let Some(error) = result.strip_prefix('E') {
        return Err(as_v8_words(error));
    }
    let value = result.strip_prefix('V').unwrap_or("null");
    serde_json::from_str(value).map_err(|error| error.to_string())
}

/// Starts a call and runs the jobs of its promises and its timers until it settles : what `__amResult` says then.
/// The jobs run outside of the context, which holds the runtime while it is used.
fn settle(library: &Loaded, function: &str, arguments: &str) -> Result<String, String> {
    library.context.with(|context| -> Result<(), String> {
        let start: Function<'_> = context.globals().get("__amRun").map_err(|error| thrown(&context, error))?;
        start.call::<_, ()>((function, arguments)).map_err(|error| thrown(&context, error))
    })?;
    loop {
        while library.runtime.is_job_pending() {
            // Until none waits, or one failed : through the context, which takes what it threw off itself.
            let stopped = library.context.with(|context| {
                let error = context.drain_jobs().err()?.into_value(&context).ok()?;
                let of_the_engine =
                    error.as_object()?.get::<_, String>("name").is_ok_and(|name| name == "InternalError");
                of_the_engine.then(|| error.as_exception().and_then(rquickjs::Exception::message).unwrap_or_default())
            });
            // What a job ran was stopped : the time of the call is over.
            let late = (*library.deadline.lock()).is_some_and(|deadline| Instant::now() > deadline);
            if late {
                return Err(format!("{STOPPED}a job of the call did not end in its time"));
            }
            // The engine stopped the job itself (its memory is used up) : its promise waits for ever.
            if let Some(why) = stopped {
                return Err(why);
            }
        }
        let (result, ran) = library.context.with(|context| -> Result<(String, u32), String> {
            let settled: Function<'_> = context.globals().get("__amResult").map_err(|error| thrown(&context, error))?;
            let result: String = settled.call(()).map_err(|error| thrown(&context, error))?;
            if !result.is_empty() {
                return Ok((result, 0));
            }
            let tick: Function<'_> = context.globals().get("__amTick").map_err(|error| thrown(&context, error))?;
            let ran: u32 = tick.call(()).map_err(|error| thrown(&context, error))?;
            Ok((result, ran))
        })?;
        if !result.is_empty() {
            return Ok(result);
        }
        if ran > 0 || library.runtime.is_job_pending() {
            continue;
        }
        return Err("the call never ended".to_owned());
    }
}

/// A message of QuickJS in the words of V8, which api_maker_be answers : `cannot read property 'x' of undefined` is
/// `Cannot read properties of undefined (reading 'x')`.
fn as_v8_words(message: &str) -> String {
    if let Some(rest) = message.strip_prefix("cannot read property '")
        && let Some((property, of)) = rest.split_once("' of ")
    {
        return format!("Cannot read properties of {of} (reading '{property}')");
    }
    message.to_owned()
}

/// The message of what JavaScript threw.
fn thrown(context: &rquickjs::Ctx<'_>, error: rquickjs::Error) -> String {
    match error {
        rquickjs::Error::Exception => {
            let caught = context.catch();
            let message =
                caught.as_exception().and_then(rquickjs::Exception::message).unwrap_or_else(|| format!("{caught:?}"));
            // An interrupted call : the deadline passed.
            if message.contains("interrupted") { format!("{STOPPED}{message}") } else { message }
        }
        other => other.to_string(),
    }
}

/// QuickJS with the prelude and a library.
fn load(library: Library) -> Result<Loaded, String> {
    let runtime = Runtime::new().map_err(|error| error.to_string())?;
    runtime.set_memory_limit(1 << 30);
    runtime.set_max_stack_size(48 << 20);
    let deadline: Arc<Mutex<Option<Instant>>> = Arc::new(Mutex::new(None));
    let watched = Arc::clone(&deadline);
    runtime.set_interrupt_handler(Some(Box::new(move || {
        (*watched.lock()).is_some_and(|deadline| Instant::now() > deadline)
    })));
    let context = Context::full(&runtime).map_err(|error| error.to_string())?;
    let code = unpacked(bundle(library))?;
    let started = Instant::now();
    context.with(|context| {
        context
            .eval::<(), _>(PRELUDE)
            .map_err(|error| format!("the prelude of {} could not be loaded : {error}", library.name()))?;
        context.eval::<(), _>(code).map_err(|error| match error {
            rquickjs::Error::Exception => format!("{} could not be loaded : {:?}", library.name(), context.catch()),
            other => format!("{} could not be loaded : {other}", library.name()),
        })
    })?;
    tracing::debug!(library = library.name(), took = ?started.elapsed(), "a library of JavaScript loaded");
    Ok(Loaded { runtime, context, deadline })
}

fn unpacked(packed: &[u8]) -> Result<String, String> {
    let mut text = String::new();
    brotli::Decompressor::new(packed, 64 * 1024).read_to_string(&mut text).map_err(|error| error.to_string())?;
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_model_of_typescript() {
        let lines =
            model_from_json("TypeScript", "Person", &serde_json::json!({ "name": "Ann", "age": 7, "tags": ["a"] }))
                .expect("a model");
        assert_eq!(
            lines.join("\n"),
            "export interface Person {\n    name: string;\n    age:  number;\n    tags: string[];\n}\n"
        );
    }

    /// The thread of a library ends once nothing asked for it for a while ([`IDLE`]), the library with it, and the
    /// next call starts another one : the same answer.
    #[test]
    fn the_thread_of_a_library_ends_when_idle_and_starts_again_when_asked() {
        let json = serde_json::json!({ "id": 1, "label": "a" });
        let first = model_from_json("Go", "Item", &json).expect("a model");
        assert!(first.join("\n").contains("type Item struct"), "{first:?}");
        // No thread is left to give jobs to (the other tests of quicktype may keep one a while longer).
        let until = Instant::now() + Duration::from_secs(120);
        while worker(Library::Quicktype).lock().is_some() {
            assert!(Instant::now() < until, "the thread of quicktype did not end");
            std::thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(model_from_json("Go", "Item", &json).expect("a model from another thread"), first);
    }

    #[test]
    fn a_snippet_of_curl() {
        let payload = serde_json::json!({
            "key": "curl", "variant": "cURL", "url": "http://localhost:38246/api/custom-apis/bench/orders", "method": "POST",
            "header": { "x-am-authorization": "__token__", "Content-Type": "application/json" },
            "body": { "a": 1 }, "bodyMode": "raw", "queryParams": { "page": "1" },
        });
        let code = snippet(&payload).expect("a snippet");
        assert!(
            code.starts_with("curl --location 'http://localhost:38246/api/custom-apis/bench/orders?page=1'"),
            "{code}"
        );
        assert!(code.contains("--data '{\"a\":1}'"), "{code}");
    }

    #[test]
    fn messages_are_in_the_words_of_v8() {
        assert_eq!(
            as_v8_words("cannot read property 'trim' of undefined"),
            "Cannot read properties of undefined (reading 'trim')"
        );
        assert_eq!(
            as_v8_words("cannot read property 'toString' of null"),
            "Cannot read properties of null (reading 'toString')"
        );
        assert_eq!(as_v8_words("something else"), "something else");
    }

    #[test]
    fn errors_of_the_libraries_are_their_messages() {
        let error = model_from_json("Klingon", "X", &serde_json::json!({})).expect_err("no such language");
        assert_eq!(error, "Unknown language name: Klingon");
        let payload = serde_json::json!({ "key": "nope", "variant": "x", "url": "http://a", "method": "GET", "header": {}, "queryParams": {} });
        assert!(snippet(&payload).is_err());
        assert_eq!(snippet(&serde_json::json!({})).expect("nothing"), "");
    }
}
