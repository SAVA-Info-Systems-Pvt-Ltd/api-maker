//! The functions of C of the agent of a sandbox : the core of API Maker as the library `libam_agent.so` (crate `am-ffi`)
//! gives it to the thin library of Node.js, Bun and Deno (crate `am-napi`, through `am-door`). They are a crate of their
//! own so that the tests call them without loading anything, and `am-ffi` is nothing but a `cdylib`, which is what
//! cargo gives a link-time optimization of the whole library.
//!
//! A runner loads the library when its image has it (`libam_agent.so` next to the runner), and hands it the pipe to
//! its backend when it starts ([`am_agent_attach`]) : from then on the agent ([`am_embed::Agent`]) reads and writes
//! the pipe on threads of its own. What is for the code is handed to a function of the runner, from any thread
//! (`listener` of [`am_agent_attach`]), and a call of `g.sys` is answered later, as a message ([`am_agent_call`]) : the
//! addon of Node.js, Bun and Deno.
//!
//! `include/am_agent.h` says the same in C. Texts are UTF-8, given by their first byte and their length. What the
//! library gives is its own ([`AmBytes`]) : it is given back with [`am_agent_free`].
#![allow(
    unsafe_code,
    reason = "a library of functions of C : what calls them gives texts by their first byte and their length"
)]
#![allow(
    clippy::missing_safety_doc,
    reason = "every function says what its caller gives it : the same for all of them, at the top of the file"
)]

use std::ffi::c_char;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, OnceLock};

use am_embed::{Agent, Kind, Options, Runner};

/// The runner keeps the code it is sent under its number (`flags` of [`am_agent_attach`]).
pub const AM_REFS: u32 = 2;

/// Bytes the library made : `len` bytes at `ptr`. Given back with [`am_agent_free`], once.
#[repr(C)]
#[derive(Debug)]
pub struct AmBytes {
    /// The first byte.
    pub ptr: *mut u8,
    /// How many bytes.
    pub len: usize,
    /// The room the bytes have.
    pub cap: usize,
}

impl AmBytes {
    fn of(bytes: Vec<u8>) -> Self {
        let mut bytes = std::mem::ManuallyDrop::new(bytes);
        Self { ptr: bytes.as_mut_ptr(), len: bytes.len(), cap: bytes.capacity() }
    }

    const fn none() -> Self {
        Self { ptr: std::ptr::null_mut(), len: 0, cap: 0 }
    }
}

/// A function of the runner which is handed each message, from a thread of the agent.
pub type AmListener = unsafe extern "C" fn(kind: i32, id: u64, text: *const u8, len: usize);

/// The agent of this process.
static ATTACHED: OnceLock<Arc<Agent>> = OnceLock::new();

/// A runner which is handed its messages by a function of its language.
struct Listening(AmListener);

impl Listening {
    fn tell(&self, kind: Kind, id: u64, text: &[u8]) {
        // SAFETY: the runner gave a function which takes a message from any thread, and reads it before it comes back.
        unsafe { (self.0)(kind as i32, id, text.as_ptr(), text.len()) };
    }
}

impl Runner for Listening {
    fn from_backend(&self, frame: Vec<u8>) {
        self.tell(Kind::Backend, 0, &frame);
    }

    fn from_agent(&self, message: Vec<u8>) {
        self.tell(Kind::Agent, 0, &message);
    }

    fn answered(&self, id: u64, answer: Vec<u8>) {
        self.tell(Kind::Answer, id, &answer);
    }

    fn gone(&self) {
        self.tell(Kind::Gone, 0, &[]);
    }
}

/// The bytes a caller gives : `len` bytes at `text`.
///
/// # Safety
///
/// `text` is the first of `len` bytes which stay as they are while they are read, or `len` is 0.
unsafe fn bytes<'a>(text: *const u8, len: usize) -> &'a [u8] {
    if text.is_null() || len == 0 {
        return &[];
    }
    // SAFETY: as the caller says.
    unsafe { std::slice::from_raw_parts(text, len) }
}

/// The text a caller gives. What is no UTF-8 in it is replaced.
///
/// # Safety
///
/// See [`bytes`].
unsafe fn text<'a>(text: *const u8, len: usize) -> std::borrow::Cow<'a, str> {
    // SAFETY: as the caller says.
    String::from_utf8_lossy(unsafe { bytes(text, len) })
}

/// Writes what the library gives where the caller wants it.
///
/// # Safety
///
/// `to` is null, or a place an [`AmBytes`] can be written to.
unsafe fn give(to: *mut AmBytes, given: Vec<u8>) {
    if !to.is_null() {
        // SAFETY: as the caller says.
        unsafe { to.write(AmBytes::of(given)) };
    }
}

/// The name of the sources the library was built from, ended by a zero byte.
static BUILD: OnceLock<std::ffi::CString> = OnceLock::new();

/// The name of the sources the library was built from : sixteen hexadecimal digits, ended by a zero byte. A backend
/// starts only an agent built from its own sources.
#[unsafe(no_mangle)]
pub extern "C" fn am_agent_build() -> *const c_char {
    BUILD.get_or_init(|| std::ffi::CString::new(am_embed::build()).unwrap_or_default()).as_ptr()
}

/// Hands the pipe of the runner over to the agent : `input` and `output` are the descriptors the runner would read
/// its frames from and write them to, `runtime` what runs the runner (`bun 1.3.0`), `flags` what the runner says of
/// itself ([`AM_REFS`]), `listener` the function every message is handed to.
///
/// `0` when the agent has the pipe ; `-1` when it could not take it, with why in `error` (to be given back) : the
/// runner reads its pipe itself then. A runner without a listener is refused.
///
/// # Safety
///
/// `runtime` is the first of `runtime_len` bytes, `error` is null or a place an [`AmBytes`] can be written to, and
/// `listener` a function which can be called from any thread for as long as the process runs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn am_agent_attach(
    input: i32,
    output: i32,
    runtime: *const u8,
    runtime_len: usize,
    flags: u32,
    listener: Option<AmListener>,
    error: *mut AmBytes,
) -> i32 {
    // SAFETY: as the caller says.
    let runtime = unsafe { text(runtime, runtime_len) }.into_owned();
    let attaching = move || -> Result<(), String> {
        if ATTACHED.get().is_some() {
            return Err("the agent of this runner has the pipe already".to_owned());
        }
        let Some(listener) = listener else { return Err("the runner gives no function for its messages".to_owned()) };
        let threads = am_embed::runtime()?;
        let options = Options { runtime, refs: flags & AM_REFS != 0 };
        let agent = Agent::attach(threads.handle(), input, output, options, Arc::new(Listening(listener)))
            .map_err(|error| format!("the pipe to the backend : {error}"))?;
        ATTACHED.set(agent).map_err(|_| "the agent of this runner has the pipe already".to_owned())
    };
    let why = match catch_unwind(AssertUnwindSafe(attaching)) {
        Ok(Ok(())) => return 0,
        Ok(Err(why)) => why,
        Err(_) => "the agent could not take the pipe".to_owned(),
    };
    // SAFETY: as the caller says.
    unsafe { give(error, why.into_bytes()) };
    -1
}

/// A call of `g.sys` which is answered later, as a message of the kind `3` with the number `id` : `api` is the call
/// (`db.getAll`), `args` what it was called with (JSON), `run` the run of the code, started by the agent (`local`)
/// or by the backend. `1` when the call was made, `0` when the core of the agent did not start : nothing answers.
///
/// # Safety
///
/// `api` and `args` are the first of `api_len` and of `args_len` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn am_agent_call(
    local: i32,
    run: u64,
    api: *const u8,
    api_len: usize,
    args: *const u8,
    args_len: usize,
    id: u64,
) -> i32 {
    let Some(agent) = ATTACHED.get() else { return 0 };
    // The texts are copied : the call goes on when this function is back.
    // SAFETY: as the caller says of `api`.
    let api = unsafe { text(api, api_len) }.into_owned();
    // SAFETY: as the caller says of `args`.
    let args = unsafe { text(args, args_len) }.into_owned();
    let called = catch_unwind(AssertUnwindSafe(|| agent.call(local != 0, run, api, args, id)));
    i32::from(called.unwrap_or(false))
}

/// A message the runner says : to the agent in this process (`local`), or to the backend.
///
/// # Safety
///
/// `frame` is the first of `len` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn am_agent_say(local: i32, frame: *const u8, len: usize) {
    let Some(agent) = ATTACHED.get() else { return };
    // SAFETY: as the caller says.
    let frame = unsafe { bytes(frame, len) }.to_vec();
    let _ = catch_unwind(AssertUnwindSafe(|| agent.say(local != 0, frame)));
}

/// What the code printed : it goes to the console of its account.
///
/// # Safety
///
/// `printed` is the first of `len` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn am_agent_print(printed: *const u8, len: usize) {
    let Some(agent) = ATTACHED.get() else { return };
    // SAFETY: as the caller says.
    let printed = unsafe { text(printed, len) };
    let _ = catch_unwind(AssertUnwindSafe(|| agent.print(&printed)));
}

/// Gives bytes of the library back.
///
/// # Safety
///
/// The bytes are ones the library gave, given back once ; or none (`ptr` null).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn am_agent_free(bytes: AmBytes) {
    if !bytes.ptr.is_null() {
        // SAFETY: as the caller says : made by `AmBytes::of`.
        drop(unsafe { Vec::from_raw_parts(bytes.ptr, bytes.len, bytes.cap) });
    }
}

/// Nothing : what a caller starts with before the library writes into it.
#[must_use]
pub const fn no_bytes() -> AmBytes {
    AmBytes::none()
}

#[cfg(test)]
mod tests;
