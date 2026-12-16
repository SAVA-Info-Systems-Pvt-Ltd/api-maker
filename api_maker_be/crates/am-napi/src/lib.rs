//! The agent of a sandbox of JavaScript : the door of Node.js and Bun to the core of API Maker, as an addon (NAPI-RS).
//! Node.js and Bun load the same file : both speak Node-API.
//!
//! The runner (`runner.js`) loads this addon when its image has it, and hands it the pipe to its backend when it
//! starts ([`attach`]). The addon is thin : the core is the library `libam_agent.so` next to it (crate `am-ffi`), which
//! [`am_door`] loads, and from then on its agent reads and writes the pipe on threads of its own, and the event loop of
//! JavaScript never does. What is for the code is handed to three functions of the runner, called on its thread : the
//! frames of the backend the runner is to read itself, the messages of the core in this process (the code of a request
//! it answers), and the answers of the calls of `g.sys`.
//!
//! What the code asks of `g.sys` is [`call`] : a function of this addon, answered by the core in the process, with
//! the databases it reads itself. No frame, no socket. Its answer is handed back through one function of the runner,
//! with the number the call was made under.
//!
//! A text crosses between Rust and JavaScript as one string : rows reach the code as JSON the engine of JavaScript
//! parses, which is faster than building them value by value through Node-API (measured : 8.2 µs against 10.9 µs
//! for ten rows of ten columns, Node.js 24).
#![allow(
    unsafe_code,
    reason = "the core hands its messages to a function of C, with their first byte and their length"
)]
#![allow(
    missing_docs,
    unreachable_pub,
    clippy::needless_pass_by_value,
    reason = "the functions of the addon are named and typed by what JavaScript calls"
)]

use am_door::{ANSWER, Core, FROM_AGENT, FROM_BACKEND, GONE, REFS};
use napi::bindgen_prelude::*;
use napi::threadsafe_function::{ThreadsafeFunction, ThreadsafeFunctionCallMode};
use napi_derive::napi;
use parking_lot::RwLock;

/// What hands a message to the JavaScript of the runner : a function of `runner.js`, called on its thread.
type Deliver = ThreadsafeFunction<String, (), String, Status, false>;
/// What hands the answer of a call of `g.sys` to the JavaScript of the runner : the number of the call, and the
/// answer as a frame carries it.
type Answer = ThreadsafeFunction<FnArgs<(f64, String)>, (), FnArgs<(f64, String)>, Status, false>;

/// The descriptors a runner of JavaScript reads its frames from and writes them to.
const INPUT: i32 = 0;
const OUTPUT: i32 = 1;

/// The JavaScript of the runner, as the agent reaches it. Set while the agent has the pipe : a runner whose agent
/// could not take it has no function kept here, which would keep its event loop alive.
static JAVASCRIPT: RwLock<Option<JavaScript>> = RwLock::new(None);

/// The core, once its agent has the pipe.
static ATTACHED: std::sync::OnceLock<&'static Core> = std::sync::OnceLock::new();

/// The JavaScript of a runner, as its agent reaches it.
struct JavaScript {
    from_backend: Deliver,
    from_agent: Deliver,
    answered: Answer,
}

/// Hands a message of the core to the JavaScript of the runner, from a thread of the agent.
///
/// # Safety
///
/// `text` is the first of `len` bytes, read before this function comes back.
unsafe extern "C" fn heard(kind: i32, id: u64, text: *const u8, len: usize) {
    if kind == GONE {
        // The backend is gone : nothing is left to do.
        std::process::exit(0);
    }
    let bytes = if text.is_null() || len == 0 {
        &[]
    } else {
        // SAFETY: as the caller says.
        unsafe { std::slice::from_raw_parts(text, len) }
    };
    let message = String::from_utf8_lossy(bytes).into_owned();
    let javascript = JAVASCRIPT.read();
    let Some(javascript) = javascript.as_ref() else { return };
    match kind {
        FROM_BACKEND => {
            javascript.from_backend.call(message, ThreadsafeFunctionCallMode::NonBlocking);
        }
        FROM_AGENT => {
            javascript.from_agent.call(message, ThreadsafeFunctionCallMode::NonBlocking);
        }
        ANSWER => {
            #[expect(clippy::cast_precision_loss, reason = "the number of a call is a whole number JavaScript counts")]
            let id = id as f64;
            javascript.answered.call((id, message).into(), ThreadsafeFunctionCallMode::NonBlocking);
        }
        _ => {}
    }
}

// Every function of the addon is `catch_unwind` : a panic which left one would cross into the engine of JavaScript,
// which ends the process (the runner, and every run it has). Caught, it is an error the JavaScript of the runner
// is thrown.

/// The name of the sources this agent was built from : a backend starts only an agent built from its own.
#[napi(catch_unwind)]
pub fn build() -> String {
    am_door::build().to_owned()
}

/// Hands the pipe of the runner over to the agent : `runtime` is what runs the runner and its version
/// (`node v24.9.0`), `fromBackend` and `fromAgent` are handed the messages JavaScript is to read, of the backend and
/// of the core in this process, `answered` the answers of the calls of `g.sys` ([`call`]). Once this is done the
/// pipe to the backend belongs to the agent : JavaScript reads and writes it no more.
///
/// Throws what keeps the agent from taking the pipe : the runner then reads it itself, as one without an agent.
#[napi(catch_unwind)]
pub fn attach(runtime: String, from_backend: Deliver, from_agent: Deliver, answered: Answer) -> Result<()> {
    if ATTACHED.get().is_some() {
        return Err(Error::from_reason("the agent of this runner has the pipe already"));
    }
    let core = am_door::core().map_err(Error::from_reason)?;
    // Before the pipe is handed over : the first message may come at once.
    *JAVASCRIPT.write() = Some(JavaScript { from_backend, from_agent, answered });
    if let Err(why) = core.attach(INPUT, OUTPUT, &runtime, REFS, heard) {
        *JAVASCRIPT.write() = None;
        return Err(Error::from_reason(why));
    }
    ATTACHED.set(core).map_err(|_| Error::from_reason("the agent of this runner has the pipe already"))
}

/// The number of a run or of a call, as JavaScript counts it.
#[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a whole number JavaScript counts")]
fn whole(number: f64) -> u64 {
    number as u64
}

/// What the code asked of `g.sys`, answered by the core in this process : `api` is the call (`db.getAll`), `args`
/// what it was called with (JSON, as a frame carries it), `run` the run of the code, started by the core itself
/// (`local`) or by the backend, `id` the number the runner made the call under. The answer is handed to the function
/// the agent was given (`answered`), with that number, as a frame of the backend carries it
/// (`{"t":"result","ok":true,"value":…,"logs":[…]}`). `false` when the core did not start : nothing answers.
#[napi(catch_unwind)]
pub fn call(local: bool, run: f64, api: String, args: String, id: f64) -> bool {
    ATTACHED.get().is_some_and(|core| core.call(local, whole(run), &api, &args, whole(id)))
}

/// A message the JavaScript of the runner says : to the core in this process (`local`), or to the backend.
#[napi(catch_unwind)]
pub fn say(local: bool, frame: String) {
    if let Some(core) = ATTACHED.get() {
        core.say(local, frame.as_bytes());
    }
}

/// What the code printed (`console.log`) : it goes to the console of the account of the sandbox.
#[napi(catch_unwind)]
pub fn print(text: String) {
    if let Some(core) = ATTACHED.get() {
        core.print(text.as_bytes());
    }
}
