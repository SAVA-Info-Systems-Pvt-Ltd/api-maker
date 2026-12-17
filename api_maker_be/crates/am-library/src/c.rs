//! The functions of C of the library (`include/am_engine.h` says the same in C).
//!
//! Texts and bytes are given by their first byte and their length : nothing ends with a zero byte, but the name of the
//! build. What the library gives ([`AmBytes`]) is its own : it is given back with [`am_engine_free`]. Every function
//! may be called from any thread ; none waits but the ones whose name ends with `_wait`, `am_engine_take` and
//! `am_engine_close`, and none of those is to be called from the function `done` (the threads of the engine call it).
//!
//! An answer is given in one of three ways, as suits the language :
//!
//! - on the thread which asks, which waits for it (`…_wait`) : the code of a language with threads ;
//! - to a function of the app (`done`), called on a thread of the engine with the answer, which it copies and comes
//!   back at once : .NET, the addon of Node.js ;
//! - kept in a queue of the app (`queue`, [`am_engine_queue`]), which a thread of the language takes from
//!   ([`am_engine_take`]) or an event loop does when its descriptor says one waits ([`am_engine_signal`],
//!   [`am_engine_poll`]) : Go, the JVM, asyncio of Python.

use std::collections::HashMap;
use std::ffi::{c_char, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use futures_util::FutureExt as _;
use parking_lot::Mutex;

use crate::engine::{self, Engine, Options};
use crate::pieces::{self, Command};
use crate::queue::Queue;
use crate::wire;

/// The version of these functions : a client checks it before it calls them.
pub const ABI: u32 = 1;

/// The calls of `g.sys` take and give their values in the form of the runner of JavaScript (`flags` of
/// [`am_engine_sys`]) : dates, bytes, ids of MongoDB keep their kinds.
pub const AM_TAGGED: u32 = 1;

/// Bytes the library made : `len` bytes at `ptr`. Given back with [`am_engine_free`], once.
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
    /// Bytes handed over : the library lets go of them until they are given back.
    #[must_use]
    pub fn of(bytes: Vec<u8>) -> Self {
        let mut bytes = std::mem::ManuallyDrop::new(bytes);
        Self { ptr: bytes.as_mut_ptr(), len: bytes.len(), cap: bytes.capacity() }
    }

    /// No bytes.
    #[must_use]
    pub const fn none() -> Self {
        Self { ptr: std::ptr::null_mut(), len: 0, cap: 0 }
    }
}

/// A function of the app which is handed an answer : `context` as the app gave it, the number of what it answers, the
/// answer (the library's : gone when the function comes back).
pub type AmDone = unsafe extern "C" fn(context: *mut c_void, id: u64, answer: *const u8, len: usize);

/// Where an answer goes.
#[derive(Clone)]
enum To {
    /// To a function of the app, with its context.
    Function(AmDone, usize),
    /// Into a queue of the app.
    Queue(Arc<Queue>),
}

impl To {
    /// Where the app said an answer goes : its function when it gave one, else its queue. `None` when it gave neither.
    fn of(queue: u64, done: Option<AmDone>, context: *mut c_void) -> Option<Self> {
        match done {
            Some(done) => Some(Self::Function(done, context as usize)),
            None => find_queue(queue).map(Self::Queue),
        }
    }

    fn give(&self, id: u64, answer: &[u8]) {
        match self {
            Self::Function(done, context) => {
                // SAFETY: the function the app gave, with the context it gave, and bytes alive while it runs.
                let _ = catch_unwind(AssertUnwindSafe(|| unsafe {
                    done(*context as *mut c_void, id, answer.as_ptr(), answer.len());
                }));
            }
            Self::Queue(queue) => queue.put(id, answer.to_vec()),
        }
    }

    fn give_owned(&self, id: u64, answer: Vec<u8>) {
        match self {
            Self::Queue(queue) => queue.put(id, answer),
            Self::Function(..) => self.give(id, &answer),
        }
    }
}

/// The queues of the app, by their numbers.
static QUEUES: OnceLock<Mutex<HashMap<u64, Arc<Queue>>>> = OnceLock::new();

fn queues() -> &'static Mutex<HashMap<u64, Arc<Queue>>> {
    QUEUES.get_or_init(Mutex::default)
}

fn find_queue(id: u64) -> Option<Arc<Queue>> {
    queues().lock().get(&id).cloned()
}

/// Bytes the app gave : none for a null pointer.
///
/// # Safety
///
/// `ptr` is null, or `len` bytes the app holds while the call runs.
unsafe fn bytes_of<'a>(ptr: *const u8, len: usize) -> &'a [u8] {
    if ptr.is_null() || len == 0 {
        &[]
    } else {
        // SAFETY: what the caller says.
        unsafe { std::slice::from_raw_parts(ptr, len) }
    }
}

/// Writes bytes where the app said, when it gave a place.
///
/// # Safety
///
/// `out` is null, or a place the app gave for an [`AmBytes`].
unsafe fn put(out: *mut AmBytes, bytes: Vec<u8>) {
    if out.is_null() {
        return;
    }
    // SAFETY: what the caller says.
    unsafe { out.write(AmBytes::of(bytes)) };
}

/// Runs a future on the threads of the engine, and hands its answer where the app said.
fn spawn_to<F>(to: To, id: u64, future: F) -> i32
where
    F: Future<Output = Vec<u8>> + Send + 'static,
{
    let Ok(runtime) = engine::runtime() else { return 0 };
    runtime.spawn(async move {
        let answer = AssertUnwindSafe(future).catch_unwind().await.unwrap_or_else(|_| wire::refused(500, "panicked"));
        to.give_owned(id, answer);
    });
    1
}

/// Runs a future on the threads of the engine, and waits for its answer on the thread which asks.
fn wait_for<F>(future: F, failed: fn(u16, &str) -> Vec<u8>) -> Vec<u8>
where
    F: Future<Output = Vec<u8>> + Send + 'static,
{
    let runtime = match engine::runtime() {
        Ok(runtime) => runtime,
        Err(why) => return failed(503, &why),
    };
    let (answered, answer) = std::sync::mpsc::sync_channel::<Vec<u8>>(1);
    runtime.spawn(async move {
        let given = AssertUnwindSafe(future).catch_unwind().await.unwrap_or_else(|_| failed(500, "panicked"));
        let _ = answered.send(given);
    });
    answer.recv().unwrap_or_else(|_| failed(500, "the engine did not answer"))
}

/// The engine of a number : one which answers that it is not there when the process has none of that number.
fn engine_of(id: u64) -> Result<Arc<Engine>, String> {
    engine::find(id).ok_or_else(|| format!("no engine {id} in this process : it was closed, or never opened"))
}

/// The version of these functions ([`ABI`]).
#[unsafe(no_mangle)]
pub extern "C" fn am_engine_abi() -> u32 {
    ABI
}

/// The name of the sources the library was built from : sixteen hexadecimal digits, ended by a zero byte.
#[unsafe(no_mangle)]
pub extern "C" fn am_engine_build() -> *const c_char {
    static NAME: OnceLock<std::ffi::CString> = OnceLock::new();
    NAME.get_or_init(|| std::ffi::CString::new(am_build::BUILD).unwrap_or_default()).as_ptr()
}

/// Gives bytes of the library back.
///
/// # Safety
///
/// Bytes the library gave, given back once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn am_engine_free(bytes: AmBytes) {
    if bytes.ptr.is_null() {
        return;
    }
    // SAFETY: bytes the library made with this length and room ([`AmBytes::of`]), given back once.
    drop(unsafe { Vec::from_raw_parts(bytes.ptr, bytes.len, bytes.cap) });
}

/// Opens the engine of a project folder in this process (`options` : JSON, [`Options::from_json`]) : its number, or
/// `0` with why in `error`. The engine starts beside the app : the requests wait until it answers
/// ([`am_engine_wait`] waits for it). An engine opened twice is the same one : each open is closed once.
///
/// # Safety
///
/// `options` : `len` bytes ; `error` : null, or a place for bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn am_engine_open(options: *const u8, len: usize, error: *mut AmBytes) -> u64 {
    // SAFETY: what the caller says.
    let options = unsafe { bytes_of(options, len) };
    let opened = catch_unwind(|| Options::from_json(options).and_then(engine::open))
        .unwrap_or_else(|_| Err("the engine panicked as it was opened".to_owned()));
    match opened {
        Ok(id) => id,
        Err(why) => {
            // SAFETY: what the caller says.
            unsafe { put(error, why.into_bytes()) };
            0
        }
    }
}

/// Waits at most `millis` milliseconds until the engine answers : `1` once it does, `0` while it still starts, `-1`
/// when it could not start (why in `error`).
///
/// # Safety
///
/// `error` : null, or a place for bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn am_engine_wait(engine: u64, millis: u32, error: *mut AmBytes) -> i32 {
    let waited = catch_unwind(|| {
        let engine = engine_of(engine)?;
        let runtime = engine::runtime()?;
        let (told, said) = std::sync::mpsc::sync_channel(1);
        runtime.spawn(async move {
            let _ = told.send(engine.wait(Duration::from_millis(u64::from(millis))).await);
        });
        said.recv().unwrap_or_else(|_| Err("the engine did not answer".to_owned()))
    })
    .unwrap_or_else(|_| Err("panicked".to_owned()));
    match waited {
        Ok(true) => 1,
        Ok(false) => 0,
        Err(why) => {
            // SAFETY: what the caller says.
            unsafe { put(error, why.into_bytes()) };
            -1
        }
    }
}

/// Closes an open of an engine : the last close stops it, waiting at most `millis` milliseconds while it finishes what
/// its requests left behind.
#[unsafe(no_mangle)]
pub extern "C" fn am_engine_close(engine: u64, millis: u32) {
    let _ = catch_unwind(|| engine::close(engine, Duration::from_millis(u64::from(millis))));
}

/// What the engine says of itself, as `.run/engine.json` says it (JSON) : its project, its keys, `api` (where it
/// answers). Waits until it answers. `1`, or `0` with why in `answer`.
///
/// # Safety
///
/// `answer` : a place for bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn am_engine_describe(engine: u64, answer: *mut AmBytes) -> i32 {
    let described = catch_unwind(|| {
        let engine = engine_of(engine)?;
        let runtime = engine::runtime()?;
        let (told, said) = std::sync::mpsc::sync_channel(1);
        runtime.spawn(async move {
            let _ = told.send(engine.describe().await);
        });
        said.recv().unwrap_or_else(|_| Err("the engine did not answer".to_owned()))
    })
    .unwrap_or_else(|_| Err("panicked".to_owned()));
    match described {
        Ok(described) => {
            // SAFETY: what the caller says.
            unsafe { put(answer, described.to_string().into_bytes()) };
            1
        }
        Err(why) => {
            // SAFETY: what the caller says.
            unsafe { put(answer, why.into_bytes()) };
            0
        }
    }
}

/// A request of the app to its engine : `head` written as [`wire`] says, `body` apart. The answer goes to `done`, else
/// into `queue`, under `id`. `1` when it was sent ; `0` when the app gave neither, or the process can run no engine.
/// A number of an engine which is not there is answered (503).
///
/// # Safety
///
/// `head` and `body` : bytes the app holds while the call runs ; `done` : a function which may be called from any
/// thread, with `context`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn am_engine_fetch(
    engine: u64,
    head: *const u8,
    head_len: usize,
    body: *const u8,
    body_len: usize,
    queue: u64,
    done: Option<AmDone>,
    context: *mut c_void,
    id: u64,
) -> i32 {
    // SAFETY: what the caller says.
    let (head, body) = unsafe { (bytes_of(head, head_len), bytes_of(body, body_len)) };
    catch_unwind(AssertUnwindSafe(|| {
        let Some(to) = To::of(queue, done, context) else { return 0 };
        let request = engine::request_of(head, body);
        let engine = engine_of(engine);
        spawn_to(to, id, async move {
            match (engine, request) {
                (Ok(engine), Ok(request)) => engine.fetch(request).await,
                (Err(why), _) => wire::refused(503, &why),
                (_, Err(why)) => wire::refused(400, &why),
            }
        })
    }))
    .unwrap_or(0)
}

/// [`am_engine_fetch`], the answer waited for on the thread which asks.
///
/// # Safety
///
/// `head` and `body` : bytes the app holds while the call runs ; `answer` : a place for bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn am_engine_fetch_wait(
    engine: u64,
    head: *const u8,
    head_len: usize,
    body: *const u8,
    body_len: usize,
    answer: *mut AmBytes,
) {
    // SAFETY: what the caller says.
    let (head, body) = unsafe { (bytes_of(head, head_len), bytes_of(body, body_len)) };
    let given = catch_unwind(AssertUnwindSafe(|| {
        let request = engine::request_of(head, body);
        let engine = engine_of(engine);
        wait_for(
            async move {
                match (engine, request) {
                    (Ok(engine), Ok(request)) => engine.fetch(request).await,
                    (Err(why), _) => wire::refused(503, &why),
                    (_, Err(why)) => wire::refused(400, &why),
                }
            },
            wire::refused,
        )
    }))
    .unwrap_or_else(|_| wire::refused(500, "panicked"));
    // SAFETY: what the caller says.
    unsafe { put(answer, given) };
}

/// A call of `g.sys`, as the code of the project makes it : `call` names it (`db.getAll`), `args` is the list of its
/// arguments (JSON ; empty : none), `flags` [`AM_TAGGED`] or `0`. The answer ([`wire`] : the status, and what a runner
/// is answered ; a call which hands its rows over : a stream of lines) goes to `done`, else into `queue`, under `id`.
/// `1` when it was sent, `0` when the app gave neither.
///
/// # Safety
///
/// `call` and `args` : bytes the app holds while the call runs ; `done` : a function which may be called from any
/// thread, with `context`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn am_engine_sys(
    engine: u64,
    call: *const u8,
    call_len: usize,
    args: *const u8,
    args_len: usize,
    flags: u32,
    queue: u64,
    done: Option<AmDone>,
    context: *mut c_void,
    id: u64,
) -> i32 {
    // SAFETY: what the caller says.
    let (call, args) = unsafe { (bytes_of(call, call_len), bytes_of(args, args_len)) };
    catch_unwind(AssertUnwindSafe(|| {
        let Some(to) = To::of(queue, done, context) else { return 0 };
        let (call, args) = (String::from_utf8_lossy(call).into_owned(), args.to_vec());
        let engine = engine_of(engine);
        spawn_to(to, id, async move {
            match engine {
                Ok(engine) => engine.sys(&call, &args, flags & AM_TAGGED != 0).await,
                Err(why) => wire::sys_refused(503, &why),
            }
        })
    }))
    .unwrap_or(0)
}

/// [`am_engine_sys`], the answer waited for on the thread which asks.
///
/// # Safety
///
/// `call` and `args` : bytes the app holds while the call runs ; `answer` : a place for bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn am_engine_sys_wait(
    engine: u64,
    call: *const u8,
    call_len: usize,
    args: *const u8,
    args_len: usize,
    flags: u32,
    answer: *mut AmBytes,
) {
    // SAFETY: what the caller says.
    let (call, args) = unsafe { (bytes_of(call, call_len), bytes_of(args, args_len)) };
    let given = catch_unwind(AssertUnwindSafe(|| {
        let (call, args) = (String::from_utf8_lossy(call).into_owned(), args.to_vec());
        let engine = engine_of(engine);
        wait_for(
            async move {
                match engine {
                    Ok(engine) => engine.sys(&call, &args, flags & AM_TAGGED != 0).await,
                    Err(why) => wire::sys_refused(503, &why),
                }
            },
            wire::sys_refused,
        )
    }))
    .unwrap_or_else(|_| wire::sys_refused(500, "panicked"));
    // SAFETY: what the caller says.
    unsafe { put(answer, given) };
}

/// Opens a socket of Realtime's channels : `head` is its request (`GET /realtime/v1/websocket?apikey=…&vsn=…`). The
/// answer is `101` with the stream of what the socket is sent, or why it was refused ; it goes to `done`, else into
/// `queue`, under `id`. What the app says on it : [`am_engine_send`] ; it closes with [`am_engine_drop`].
///
/// # Safety
///
/// `head` : bytes the app holds while the call runs ; `done` : a function which may be called from any thread, with
/// `context`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn am_engine_socket(
    engine: u64,
    head: *const u8,
    head_len: usize,
    queue: u64,
    done: Option<AmDone>,
    context: *mut c_void,
    id: u64,
) -> i32 {
    // SAFETY: what the caller says.
    let head = unsafe { bytes_of(head, head_len) };
    catch_unwind(AssertUnwindSafe(|| {
        let Some(to) = To::of(queue, done, context) else { return 0 };
        let request = engine::request_of(head, &[]);
        let engine = engine_of(engine);
        spawn_to(to, id, async move {
            match (engine, request) {
                (Ok(engine), Ok(request)) => engine.socket(request).await,
                (Err(why), _) => wire::refused(503, &why),
                (_, Err(why)) => wire::refused(400, &why),
            }
        })
    }))
    .unwrap_or(0)
}

/// [`am_engine_socket`], the answer waited for on the thread which asks.
///
/// # Safety
///
/// `head` : bytes the app holds while the call runs ; `answer` : a place for bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn am_engine_socket_wait(engine: u64, head: *const u8, head_len: usize, answer: *mut AmBytes) {
    // SAFETY: what the caller says.
    let head = unsafe { bytes_of(head, head_len) };
    let given = catch_unwind(AssertUnwindSafe(|| {
        let request = engine::request_of(head, &[]);
        let engine = engine_of(engine);
        wait_for(
            async move {
                match (engine, request) {
                    (Ok(engine), Ok(request)) => engine.socket(request).await,
                    (Err(why), _) => wire::refused(503, &why),
                    (_, Err(why)) => wire::refused(400, &why),
                }
            },
            wire::refused,
        )
    }))
    .unwrap_or_else(|_| wire::refused(500, "panicked"));
    // SAFETY: what the caller says.
    unsafe { put(answer, given) };
}

/// Says a message on a socket : of text (UTF-8), or of bytes when `binary` is not `0`. `1` when it was said, `0` when
/// the socket is closed.
///
/// # Safety
///
/// `data` : `len` bytes the app holds while the call runs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn am_engine_send(socket: u64, binary: u32, data: *const u8, len: usize) -> i32 {
    // SAFETY: what the caller says.
    let data = unsafe { bytes_of(data, len) };
    catch_unwind(AssertUnwindSafe(|| {
        let command = if binary == 0 {
            Command::Text(String::from_utf8_lossy(data).into_owned())
        } else {
            Command::Binary(data.to_vec())
        };
        i32::from(pieces::send(socket, command))
    }))
    .unwrap_or(0)
}

/// The next piece of a stream or of a socket ([`wire`] : its kind, then its bytes ; `END` once there is none), made
/// when it is asked for. It goes to `done`, else into `queue`, under `id`. `1` when it was asked for, `0` when the app
/// gave neither.
///
/// # Safety
///
/// `done` : a function which may be called from any thread, with `context`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn am_engine_next(
    stream: u64,
    queue: u64,
    done: Option<AmDone>,
    context: *mut c_void,
    id: u64,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        let Some(to) = To::of(queue, done, context) else { return 0 };
        spawn_to(to, id, pieces::next(stream))
    }))
    .unwrap_or(0)
}

/// [`am_engine_next`], the piece waited for on the thread which asks.
///
/// # Safety
///
/// `piece` : a place for bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn am_engine_next_wait(stream: u64, piece: *mut AmBytes) {
    let given = catch_unwind(AssertUnwindSafe(|| {
        wait_for(pieces::next(stream), |_, why| wire::piece(wire::FAILED, why.as_bytes()))
    }))
    .unwrap_or_else(|_| wire::piece(wire::FAILED, b"panicked"));
    // SAFETY: what the caller says.
    unsafe { put(piece, given) };
}

/// Lets a stream go before its end (the rest of its rows are not read), or closes a socket.
#[unsafe(no_mangle)]
pub extern "C" fn am_engine_drop(stream: u64) {
    let _ = catch_unwind(|| pieces::forget(stream));
}

/// A new queue of answers : its number.
#[unsafe(no_mangle)]
pub extern "C" fn am_engine_queue() -> u64 {
    catch_unwind(|| {
        let id = engine::next_number();
        queues().lock().insert(id, Arc::new(Queue::new()));
        id
    })
    .unwrap_or(0)
}

/// The next answer of a queue, waited for at most `millis` milliseconds : `1` with its number in `id` and the answer in
/// `answer`, `0` when none came in time, `-1` when there is no such queue (it was closed).
///
/// # Safety
///
/// `id` : a place for a number ; `answer` : a place for bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn am_engine_take(queue: u64, millis: u32, id: *mut u64, answer: *mut AmBytes) -> i32 {
    let taken = catch_unwind(|| {
        let queue = find_queue(queue)?;
        Some(queue.take(Duration::from_millis(u64::from(millis))))
    })
    .unwrap_or(None);
    match taken {
        None => -1,
        Some(None) => 0,
        Some(Some((number, bytes))) => {
            // SAFETY: what the caller says.
            unsafe {
                if !id.is_null() {
                    id.write(number);
                }
                put(answer, bytes);
            }
            1
        }
    }
}

/// The next answer of a queue when one waits, without waiting : `1` with it, `0` when none waits, `-1` when there is
/// no such queue.
///
/// # Safety
///
/// `id` : a place for a number ; `answer` : a place for bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn am_engine_poll(queue: u64, id: *mut u64, answer: *mut AmBytes) -> i32 {
    let polled = catch_unwind(|| Some(find_queue(queue)?.poll())).unwrap_or(None);
    match polled {
        None => -1,
        Some(None) => 0,
        Some(Some((number, bytes))) => {
            // SAFETY: what the caller says.
            unsafe {
                if !id.is_null() {
                    id.write(number);
                }
                put(answer, bytes);
            }
            1
        }
    }
}

/// The descriptor which is readable while answers wait in a queue (Unix) : an event loop watches it, and polls the
/// queue until it is empty when it is. Nothing is to be read from it. `-1` where there is none.
#[unsafe(no_mangle)]
pub extern "C" fn am_engine_signal(queue: u64) -> i32 {
    catch_unwind(|| find_queue(queue).map_or(-1, |queue| queue.signal())).unwrap_or(-1)
}

/// Closes a queue : the answers which wait are let go, the threads which wait go, and answers which come later are
/// dropped.
#[unsafe(no_mangle)]
pub extern "C" fn am_engine_queue_close(queue: u64) {
    let _ = catch_unwind(|| {
        if let Some(queue) = queues().lock().remove(&queue) {
            queue.close();
        }
    });
}
