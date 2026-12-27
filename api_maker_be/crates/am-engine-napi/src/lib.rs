//! API Maker as a library of an app of Node.js, Bun or Deno : the addon (`am_engine.node`) through which the client
//! of JavaScript reaches the engine of the app's project folder, in the app's own process, without the network.
//!
//! The addon is thin : the engine is the library `libam_engine` (crate `am-engine`), which the client names
//! ([`load`]) and this addon loads and calls. A request, a call of `g.sys`, a piece of a stream are sent with a number
//! the client chose, and return at once ; the answer comes back through the function of the client which asked
//! ([`listen`]), called on its thread of JavaScript with that number and the answer's bytes (a `Buffer`, made without a
//! copy of them). The engine's threads never enter JavaScript : they hand the answer to Node-API's queue of the event
//! loop.
//!
//! A process may hold several clients : one in each of its `worker_threads`, in each context of a test runner. Each has
//! numbers of its own, so each call says whose function its answer is for (`listener`).
//!
//! The function of the client never keeps the event loop alive : the client does while it waits for answers, and only
//! then (a timer of its own). An app whose work is done ends, its engine with it.
#![allow(
    unsafe_code,
    reason = "the library of the engine is loaded while the process runs, and its functions take bytes by their first byte and their length"
)]
#![allow(
    missing_docs,
    unreachable_pub,
    clippy::needless_pass_by_value,
    reason = "the functions of the addon are named and typed by what JavaScript calls"
)]

use std::cell::Cell;
use std::ffi::{c_char, c_void};
use std::sync::OnceLock;

use napi::bindgen_prelude::*;
use napi::threadsafe_function::{ThreadsafeFunction, ThreadsafeFunctionCallMode};
use napi_derive::napi;
use parking_lot::Mutex;

/// The version of the functions of the library this addon calls (`AM_ENGINE_ABI`).
const ABI: u32 = 1;

/// Bytes the library made.
#[repr(C)]
struct AmBytes {
    ptr: *mut u8,
    len: usize,
    cap: usize,
}

impl AmBytes {
    const fn none() -> Self {
        Self { ptr: std::ptr::null_mut(), len: 0, cap: 0 }
    }
}

type Done = unsafe extern "C" fn(*mut c_void, u64, *const u8, usize);
type Abi = unsafe extern "C" fn() -> u32;
type Build = unsafe extern "C" fn() -> *const c_char;
type Free = unsafe extern "C" fn(AmBytes);
type Open = unsafe extern "C" fn(*const u8, usize, *mut AmBytes) -> u64;
type Wait = unsafe extern "C" fn(u64, u32, *mut AmBytes) -> i32;
type Close = unsafe extern "C" fn(u64, u32);
type Describe = unsafe extern "C" fn(u64, *mut AmBytes) -> i32;
type Fetch = unsafe extern "C" fn(u64, *const u8, usize, *const u8, usize, u64, Option<Done>, *mut c_void, u64) -> i32;
type Sys =
    unsafe extern "C" fn(u64, *const u8, usize, *const u8, usize, u32, u64, Option<Done>, *mut c_void, u64) -> i32;
type Socket = unsafe extern "C" fn(u64, *const u8, usize, u64, Option<Done>, *mut c_void, u64) -> i32;
type Send = unsafe extern "C" fn(u64, u32, *const u8, usize) -> i32;
type Next = unsafe extern "C" fn(u64, u64, Option<Done>, *mut c_void, u64) -> i32;
type Drop = unsafe extern "C" fn(u64);

/// The library of the engine, loaded : it stays for as long as the process runs.
struct Library {
    build: Build,
    free: Free,
    open: Open,
    wait: Wait,
    close: Close,
    describe: Describe,
    fetch: Fetch,
    sys: Sys,
    socket: Socket,
    send: Send,
    next: Next,
    drop: Drop,
    _library: libloading::Library,
}

static LIBRARY: OnceLock<Library> = OnceLock::new();

/// The function of a client which is handed its answers : a number, and the bytes. Weak : it never keeps the event loop
/// alive by itself ; the client does, while it waits for answers (a timer it refers and unrefers).
type Settle = ThreadsafeFunction<FnArgs<(f64, Buffer)>, (), FnArgs<(f64, Buffer)>, Status, false, true>;

/// The functions of the clients of this process, by their numbers (from 1). They stay for as long as it runs : an answer may
/// come after the thread of its client ended, and Node-API lets it go then.
static LISTENERS: Mutex<Vec<&'static Settle>> = Mutex::new(Vec::new());

thread_local! {
    /// The last function which was given on this thread : for a client which does not say its number (4.8.1 and older).
    static LAST: Cell<Option<&'static Settle>> = const { Cell::new(None) };
}

/// The function of a client, as the library gives it back with the answer.
#[expect(clippy::cast_possible_truncation, reason = "a number of `listen`")]
fn listener_of(listener: Option<f64>) -> *mut c_void {
    let named = listener.and_then(|number| LISTENERS.lock().get((whole(number) as usize).wrapping_sub(1)).copied());
    named.or(LAST.get()).map_or(std::ptr::null_mut(), |settle| std::ptr::from_ref(settle).cast_mut().cast())
}

fn library() -> Result<&'static Library> {
    LIBRARY.get().ok_or_else(|| Error::from_reason("the library of the engine is not loaded (load)"))
}

/// A function of the library, by its name.
///
/// # Safety
///
/// `T` is the type of the function of that name.
unsafe fn function<T: Copy>(library: &libloading::Library, name: &str) -> Result<T> {
    // SAFETY: what the caller says.
    unsafe { library.get::<T>(name.as_bytes()) }
        .map(|found| *found)
        .map_err(|error| Error::from_reason(format!("the library of the engine has no {name} : {error}")))
}

/// The bytes the library gave, copied out and given back.
fn taken(library: &Library, bytes: AmBytes) -> Vec<u8> {
    let copy = if bytes.ptr.is_null() {
        Vec::new()
    } else {
        // SAFETY: bytes the library gave, alive until they are given back below.
        unsafe { std::slice::from_raw_parts(bytes.ptr, bytes.len) }.to_vec()
    };
    // SAFETY: given back once.
    unsafe { (library.free)(bytes) };
    copy
}

/// A number JavaScript holds : the library's numbers count from 1, far below 2⁵³.
#[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a whole number JavaScript counts")]
fn whole(number: f64) -> u64 {
    number as u64
}

#[expect(clippy::cast_precision_loss, reason = "the library's numbers count from 1, far below 2⁵³")]
fn of_whole(number: u64) -> f64 {
    number as f64
}

/// Hands an answer to the client which asked, from a thread of the engine : through Node-API's queue of its event loop.
///
/// # Safety
///
/// `listener` : what [`listener_of`] gave. `answer` : `len` bytes, read before this function comes back.
unsafe extern "C" fn settled(listener: *mut c_void, id: u64, answer: *const u8, len: usize) {
    let bytes = if answer.is_null() || len == 0 {
        Vec::new()
    } else {
        // SAFETY: what the caller says.
        unsafe { std::slice::from_raw_parts(answer, len) }.to_vec()
    };
    // SAFETY: a function of `LISTENERS`, which stays for as long as the process runs.
    if let Some(settle) = unsafe { listener.cast::<Settle>().as_ref() } {
        settle.call((of_whole(id), Buffer::from(bytes)).into(), ThreadsafeFunctionCallMode::NonBlocking);
    }
}

// Every function of the addon is `catch_unwind` : a panic which left one would cross into the engine of JavaScript,
// which ends the process. Caught, it is an error JavaScript is thrown.

/// Loads the library of the engine from `path` (once : a second call keeps the first). Its version of the functions
/// ([`ABI`]) must be this addon's.
#[napi(catch_unwind)]
pub fn load(path: String) -> Result<String> {
    if let Some(loaded) = LIBRARY.get() {
        // SAFETY: a text of the library ended by a zero byte.
        return Ok(unsafe { std::ffi::CStr::from_ptr((loaded.build)()) }.to_string_lossy().into_owned());
    }
    // SAFETY: the library of the engine : loading it runs nothing but what a library of Rust runs when it is loaded.
    let library = unsafe { libloading::Library::new(&path) }.map_err(|error| {
        Error::from_reason(format!("the library of the engine could not be loaded from {path} : {error}"))
    })?;
    // SAFETY: the functions of `include/am_engine.h`, with their types.
    let loaded = unsafe {
        let abi: Abi = function(&library, "am_engine_abi")?;
        let found = abi();
        if found != ABI {
            return Err(Error::from_reason(format!(
                "the library of the engine at {path} speaks version {found} of its functions, this client {ABI} : update both"
            )));
        }
        Library {
            build: function(&library, "am_engine_build")?,
            free: function(&library, "am_engine_free")?,
            open: function(&library, "am_engine_open")?,
            wait: function(&library, "am_engine_wait")?,
            close: function(&library, "am_engine_close")?,
            describe: function(&library, "am_engine_describe")?,
            fetch: function(&library, "am_engine_fetch")?,
            sys: function(&library, "am_engine_sys")?,
            socket: function(&library, "am_engine_socket")?,
            send: function(&library, "am_engine_send")?,
            next: function(&library, "am_engine_next")?,
            drop: function(&library, "am_engine_drop")?,
            _library: library,
        }
    };
    let loaded = LIBRARY.get_or_init(|| loaded);
    // SAFETY: a text of the library ended by a zero byte.
    Ok(unsafe { std::ffi::CStr::from_ptr((loaded.build)()) }.to_string_lossy().into_owned())
}

/// The function the answers of a client are handed to, on its thread of JavaScript : `settle(id, answer)`. Its number, which
/// each call then says. It does not keep the event loop alive : the client does, while it waits for answers.
#[napi(catch_unwind)]
pub fn listen(settle: Settle) -> f64 {
    let settle: &'static Settle = Box::leak(Box::new(settle));
    LAST.set(Some(settle));
    let mut listeners = LISTENERS.lock();
    listeners.push(settle);
    of_whole(listeners.len() as u64)
}

/// Opens the engine of a project folder (`options` : JSON, as `am_engine_open` takes them) : its number. Throws why
/// it could not be opened.
#[napi(catch_unwind)]
pub fn open(options: String) -> Result<f64> {
    let library = library()?;
    let mut error = AmBytes::none();
    // SAFETY: bytes of this call, and a place for bytes.
    let engine = unsafe { (library.open)(options.as_ptr(), options.len(), &raw mut error) };
    if engine == 0 {
        return Err(Error::from_reason(String::from_utf8_lossy(&taken(library, error)).into_owned()));
    }
    Ok(of_whole(engine))
}

/// Closes an open of an engine : the last close stops it, waiting at most `millis` while it finishes (the thread of
/// JavaScript waits : for the end of the app).
#[napi(catch_unwind)]
pub fn close(engine: f64, millis: u32) -> Result<()> {
    // SAFETY: a number the client was given.
    unsafe { (library()?.close)(whole(engine), millis) };
    Ok(())
}

/// What waits until the engine answers, on a thread of libuv : `true` once it does, `false` while it still starts.
pub struct Ready {
    engine: u64,
    millis: u32,
}

impl Task for Ready {
    type Output = bool;
    type JsValue = bool;

    fn compute(&mut self) -> Result<bool> {
        let library = library()?;
        let mut error = AmBytes::none();
        // SAFETY: a place for bytes.
        match unsafe { (library.wait)(self.engine, self.millis, &raw mut error) } {
            1 => Ok(true),
            0 => Ok(false),
            _ => Err(Error::from_reason(String::from_utf8_lossy(&taken(library, error)).into_owned())),
        }
    }

    fn resolve(&mut self, _: Env, ready: bool) -> Result<bool> {
        Ok(ready)
    }
}

/// Waits at most `millis` until the engine answers : `true` once it does ; rejects with why it could not start.
#[napi(catch_unwind)]
pub fn ready(engine: f64, millis: u32) -> AsyncTask<Ready> {
    AsyncTask::new(Ready { engine: whole(engine), millis })
}

/// What the engine says of itself, on a thread of libuv (it waits until the engine answers) : JSON.
pub struct Described {
    engine: u64,
}

impl Task for Described {
    type Output = String;
    type JsValue = String;

    fn compute(&mut self) -> Result<String> {
        let library = library()?;
        let mut answer = AmBytes::none();
        // SAFETY: a place for bytes.
        let said = unsafe { (library.describe)(self.engine, &raw mut answer) };
        let text = String::from_utf8_lossy(&taken(library, answer)).into_owned();
        if said == 1 { Ok(text) } else { Err(Error::from_reason(text)) }
    }

    fn resolve(&mut self, _: Env, described: String) -> Result<String> {
        Ok(described)
    }
}

/// What the engine says of itself (JSON : its project, its keys, `api`).
#[napi(catch_unwind)]
pub fn describe(engine: f64) -> AsyncTask<Described> {
    AsyncTask::new(Described { engine: whole(engine) })
}

/// A request of the app (`head` written as the library reads it, `body` apart) : its answer is settled under `id`, by the
/// function of that `listener`.
#[napi(catch_unwind)]
pub fn fetch(engine: f64, head: Buffer, body: Option<Buffer>, id: f64, listener: Option<f64>) -> Result<bool> {
    let library = library()?;
    let (body_ptr, body_len) = body.as_ref().map_or((std::ptr::null(), 0), |body| (body.as_ptr(), body.len()));
    // SAFETY: bytes of this call, copied by the library before it returns ; the function which settles answers.
    let sent = unsafe {
        (library.fetch)(
            whole(engine),
            head.as_ptr(),
            head.len(),
            body_ptr,
            body_len,
            0,
            Some(settled),
            listener_of(listener),
            whole(id),
        )
    };
    Ok(sent == 1)
}

/// A call of `g.sys` (`args` : the list of its arguments as JSON) : its answer is settled under `id`.
#[napi(catch_unwind)]
pub fn sys(engine: f64, call: String, args: String, tagged: bool, id: f64, listener: Option<f64>) -> Result<bool> {
    let library = library()?;
    // SAFETY: bytes of this call, copied by the library before it returns ; the function which settles answers.
    let sent = unsafe {
        (library.sys)(
            whole(engine),
            call.as_ptr(),
            call.len(),
            args.as_ptr(),
            args.len(),
            u32::from(tagged),
            0,
            Some(settled),
            listener_of(listener),
            whole(id),
        )
    };
    Ok(sent == 1)
}

/// Opens a socket of Realtime (`head` : its request) : the answer (`101` and its stream, or a refusal) is settled
/// under `id`.
#[napi(catch_unwind)]
pub fn socket(engine: f64, head: Buffer, id: f64, listener: Option<f64>) -> Result<bool> {
    let library = library()?;
    // SAFETY: bytes of this call, copied by the library before it returns ; the function which settles answers.
    let sent = unsafe {
        (library.socket)(whole(engine), head.as_ptr(), head.len(), 0, Some(settled), listener_of(listener), whole(id))
    };
    Ok(sent == 1)
}

/// Says a message on a socket : `false` once it is closed.
#[napi(catch_unwind)]
pub fn send(socket: f64, binary: bool, data: Buffer) -> Result<bool> {
    // SAFETY: bytes of this call, copied by the library before it returns.
    let sent = unsafe { (library()?.send)(whole(socket), u32::from(binary), data.as_ptr(), data.len()) };
    Ok(sent == 1)
}

/// Asks for the next piece of a stream or of a socket : settled under `id`.
#[napi(catch_unwind)]
pub fn next(stream: f64, id: f64, listener: Option<f64>) -> Result<bool> {
    // SAFETY: the function which settles answers.
    let sent = unsafe { (library()?.next)(whole(stream), 0, Some(settled), listener_of(listener), whole(id)) };
    Ok(sent == 1)
}

/// Lets a stream go before its end, or closes a socket.
#[napi(catch_unwind, js_name = "dropStream")]
pub fn drop_stream(stream: f64) -> Result<()> {
    // SAFETY: a number the client was given.
    unsafe { (library()?.drop)(whole(stream)) };
    Ok(())
}
