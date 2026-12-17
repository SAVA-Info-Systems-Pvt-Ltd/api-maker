//! The functions the JVM calls : the native methods of the class `dev.apimaker.EngineNative` of the client of Java and
//! Kotlin, which loads this library itself (`System.load`). No library of the JVM sits between them : each method
//! is the function of C of the same name ([`am_library::c`]), its bytes copied from and to arrays of Java.
//!
//! No thread of the engine enters the JVM : a call whose answer comes later goes into a queue of the client
//! (`queue`), which a thread of the client takes from (`take`).
#![allow(unsafe_code, reason = "the native methods of a class of the JVM are found by their names")]
#![allow(
    non_snake_case,
    missing_docs,
    clippy::needless_pass_by_value,
    reason = "the native methods are named and typed by the class which declares them"
)]

use am_library::c::{self, AmBytes};
use jni::errors::{Error, ThrowRuntimeExAndDefault};
use jni::objects::{JByteArray, JClass};
use jni::strings::JNIString;
use jni::sys::{jboolean, jint, jlong};
use jni::{Env, EnvUnowned};

/// A number of Java which names an engine, a queue, a stream : the library's numbers are below 2⁶³.
#[expect(clippy::cast_sign_loss, reason = "the library's numbers are below 2⁶³")]
const fn number(value: jlong) -> u64 {
    value as u64
}

#[expect(clippy::cast_possible_wrap, reason = "the library's numbers are below 2⁶³")]
const fn of_number(value: u64) -> jlong {
    value as jlong
}

/// Milliseconds of Java : a negative number is none.
fn millis(value: jint) -> u32 {
    u32::try_from(value).unwrap_or(0)
}

/// The bytes the library gave, copied into an array of Java and given back.
fn array_of<'local>(env: &mut Env<'local>, bytes: AmBytes) -> Result<JByteArray<'local>, Error> {
    let array = if bytes.ptr.is_null() {
        env.byte_array_from_slice(&[])
    } else {
        // SAFETY: bytes the library gave, alive until they are given back below.
        env.byte_array_from_slice(unsafe { std::slice::from_raw_parts(bytes.ptr, bytes.len) })
    };
    // SAFETY: given back once.
    unsafe { c::am_engine_free(bytes) };
    array
}

/// The bytes of an array of Java : none for `null`.
fn bytes_of(env: &Env<'_>, array: &JByteArray<'_>) -> Result<Vec<u8>, Error> {
    if array.is_null() { Ok(Vec::new()) } else { env.convert_byte_array(array) }
}

/// Throws an `IllegalStateException` which says why.
fn refuse(env: &mut Env<'_>, why: &str) -> Result<(), Error> {
    env.throw_new(JNIString::from("java/lang/IllegalStateException"), JNIString::from(why))
}

/// `static native int abi()`.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_apimaker_EngineNative_abi<'caller>(
    _env: EnvUnowned<'caller>,
    _class: JClass<'caller>,
) -> jint {
    jint::try_from(c::am_engine_abi()).unwrap_or(0)
}

/// `static native long open(byte[] options)` : the number of the engine ; throws why it could not be opened.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_apimaker_EngineNative_open<'caller>(
    mut env: EnvUnowned<'caller>,
    _class: JClass<'caller>,
    options: JByteArray<'caller>,
) -> jlong {
    env.with_env(|env| -> Result<_, Error> {
        let options = bytes_of(env, &options)?;
        let mut error = AmBytes::none();
        // SAFETY: bytes of this call, and a place for bytes.
        let engine = unsafe { c::am_engine_open(options.as_ptr(), options.len(), &raw mut error) };
        if engine == 0 {
            let why = String::from_utf8_lossy(&taken(error)).into_owned();
            refuse(env, &why)?;
        }
        Ok(of_number(engine))
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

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

/// `static native int waitFor(long engine, int millis)` : `1` once the engine answers, `0` while it starts ; throws
/// why it could not start.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_apimaker_EngineNative_waitFor<'caller>(
    mut env: EnvUnowned<'caller>,
    _class: JClass<'caller>,
    engine: jlong,
    wait: jint,
) -> jint {
    env.with_env(|env| -> Result<_, Error> {
        let mut error = AmBytes::none();
        // SAFETY: a place for bytes.
        let waited = unsafe { c::am_engine_wait(number(engine), millis(wait), &raw mut error) };
        if waited < 0 {
            let why = String::from_utf8_lossy(&taken(error)).into_owned();
            refuse(env, &why)?;
        }
        Ok(waited)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// `static native void close(long engine, int millis)`.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_apimaker_EngineNative_close<'caller>(
    _env: EnvUnowned<'caller>,
    _class: JClass<'caller>,
    engine: jlong,
    wait: jint,
) {
    c::am_engine_close(number(engine), millis(wait));
}

/// `static native byte[] describe(long engine)` : what the engine says of itself (JSON) ; throws why it can not.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_apimaker_EngineNative_describe<'caller>(
    mut env: EnvUnowned<'caller>,
    _class: JClass<'caller>,
    engine: jlong,
) -> JByteArray<'caller> {
    env.with_env(|env| -> Result<_, Error> {
        let mut answer = AmBytes::none();
        // SAFETY: a place for bytes.
        if unsafe { c::am_engine_describe(number(engine), &raw mut answer) } == 0 {
            let why = String::from_utf8_lossy(&taken(answer)).into_owned();
            refuse(env, &why)?;
            return Ok(JByteArray::null());
        }
        array_of(env, answer)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// `static native byte[] fetchWait(long engine, byte[] head, byte[] body)` : the answer of a request.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_apimaker_EngineNative_fetchWait<'caller>(
    mut env: EnvUnowned<'caller>,
    _class: JClass<'caller>,
    engine: jlong,
    head: JByteArray<'caller>,
    body: JByteArray<'caller>,
) -> JByteArray<'caller> {
    env.with_env(|env| -> Result<_, Error> {
        let (head, body) = (bytes_of(env, &head)?, bytes_of(env, &body)?);
        let mut answer = AmBytes::none();
        // SAFETY: bytes of this call, and a place for bytes.
        unsafe {
            c::am_engine_fetch_wait(
                number(engine),
                head.as_ptr(),
                head.len(),
                body.as_ptr(),
                body.len(),
                &raw mut answer,
            );
        }
        array_of(env, answer)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// `static native int fetch(long engine, byte[] head, byte[] body, long queue, long id)` : the answer goes into the
/// queue under `id`.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_apimaker_EngineNative_fetch<'caller>(
    mut env: EnvUnowned<'caller>,
    _class: JClass<'caller>,
    engine: jlong,
    head: JByteArray<'caller>,
    body: JByteArray<'caller>,
    queue: jlong,
    id: jlong,
) -> jint {
    env.with_env(|env| -> Result<_, Error> {
        let (head, body) = (bytes_of(env, &head)?, bytes_of(env, &body)?);
        // SAFETY: bytes of this call ; no function, the queue.
        Ok(unsafe {
            c::am_engine_fetch(
                number(engine),
                head.as_ptr(),
                head.len(),
                body.as_ptr(),
                body.len(),
                number(queue),
                None,
                std::ptr::null_mut(),
                number(id),
            )
        })
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// `static native byte[] sysWait(long engine, byte[] call, byte[] args, int flags)` : the answer of a call of `g.sys`.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_apimaker_EngineNative_sysWait<'caller>(
    mut env: EnvUnowned<'caller>,
    _class: JClass<'caller>,
    engine: jlong,
    call: JByteArray<'caller>,
    args: JByteArray<'caller>,
    flags: jint,
) -> JByteArray<'caller> {
    env.with_env(|env| -> Result<_, Error> {
        let (call, args) = (bytes_of(env, &call)?, bytes_of(env, &args)?);
        let mut answer = AmBytes::none();
        // SAFETY: bytes of this call, and a place for bytes.
        unsafe {
            c::am_engine_sys_wait(
                number(engine),
                call.as_ptr(),
                call.len(),
                args.as_ptr(),
                args.len(),
                u32::try_from(flags).unwrap_or(0),
                &raw mut answer,
            );
        }
        array_of(env, answer)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// `static native int sys(long engine, byte[] call, byte[] args, int flags, long queue, long id)`.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_apimaker_EngineNative_sys<'caller>(
    mut env: EnvUnowned<'caller>,
    _class: JClass<'caller>,
    engine: jlong,
    call: JByteArray<'caller>,
    args: JByteArray<'caller>,
    flags: jint,
    queue: jlong,
    id: jlong,
) -> jint {
    env.with_env(|env| -> Result<_, Error> {
        let (call, args) = (bytes_of(env, &call)?, bytes_of(env, &args)?);
        // SAFETY: bytes of this call ; no function, the queue.
        Ok(unsafe {
            c::am_engine_sys(
                number(engine),
                call.as_ptr(),
                call.len(),
                args.as_ptr(),
                args.len(),
                u32::try_from(flags).unwrap_or(0),
                number(queue),
                None,
                std::ptr::null_mut(),
                number(id),
            )
        })
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// `static native byte[] socketWait(long engine, byte[] head)` : a socket of Realtime opened, or why not.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_apimaker_EngineNative_socketWait<'caller>(
    mut env: EnvUnowned<'caller>,
    _class: JClass<'caller>,
    engine: jlong,
    head: JByteArray<'caller>,
) -> JByteArray<'caller> {
    env.with_env(|env| -> Result<_, Error> {
        let head = bytes_of(env, &head)?;
        let mut answer = AmBytes::none();
        // SAFETY: bytes of this call, and a place for bytes.
        unsafe { c::am_engine_socket_wait(number(engine), head.as_ptr(), head.len(), &raw mut answer) };
        array_of(env, answer)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// `static native int socket(long engine, byte[] head, long queue, long id)` : a socket of Realtime opened, its answer
/// in the queue under `id`.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_apimaker_EngineNative_socket<'caller>(
    mut env: EnvUnowned<'caller>,
    _class: JClass<'caller>,
    engine: jlong,
    head: JByteArray<'caller>,
    queue: jlong,
    id: jlong,
) -> jint {
    env.with_env(|env| -> Result<_, Error> {
        let head = bytes_of(env, &head)?;
        // SAFETY: bytes of this call ; no function, the queue.
        Ok(unsafe {
            c::am_engine_socket(
                number(engine),
                head.as_ptr(),
                head.len(),
                number(queue),
                None,
                std::ptr::null_mut(),
                number(id),
            )
        })
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// `static native boolean send(long socket, boolean binary, byte[] data)` : `false` once the socket is closed.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_apimaker_EngineNative_send<'caller>(
    mut env: EnvUnowned<'caller>,
    _class: JClass<'caller>,
    socket: jlong,
    binary: jboolean,
    data: JByteArray<'caller>,
) -> jboolean {
    env.with_env(|env| -> Result<_, Error> {
        let data = bytes_of(env, &data)?;
        // SAFETY: bytes of this call.
        let sent = unsafe { c::am_engine_send(number(socket), u32::from(binary), data.as_ptr(), data.len()) };
        Ok(sent == 1)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// `static native int next(long stream, long queue, long id)` : the next piece goes into the queue under `id`.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_apimaker_EngineNative_next<'caller>(
    _env: EnvUnowned<'caller>,
    _class: JClass<'caller>,
    stream: jlong,
    queue: jlong,
    id: jlong,
) -> jint {
    // SAFETY: no function, the queue.
    unsafe { c::am_engine_next(number(stream), number(queue), None, std::ptr::null_mut(), number(id)) }
}

/// `static native byte[] nextWait(long stream)` : the next piece of a stream or of a socket.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_apimaker_EngineNative_nextWait<'caller>(
    mut env: EnvUnowned<'caller>,
    _class: JClass<'caller>,
    stream: jlong,
) -> JByteArray<'caller> {
    env.with_env(|env| -> Result<_, Error> {
        let mut piece = AmBytes::none();
        // SAFETY: a place for bytes.
        unsafe { c::am_engine_next_wait(number(stream), &raw mut piece) };
        array_of(env, piece)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// `static native void drop(long stream)`.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_apimaker_EngineNative_drop<'caller>(
    _env: EnvUnowned<'caller>,
    _class: JClass<'caller>,
    stream: jlong,
) {
    c::am_engine_drop(number(stream));
}

/// `static native long queue()`.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_apimaker_EngineNative_queue<'caller>(
    _env: EnvUnowned<'caller>,
    _class: JClass<'caller>,
) -> jlong {
    of_number(c::am_engine_queue())
}

/// `static native byte[] take(long queue, int millis)` : the next answer of a queue, as eight bytes of its number
/// (little-endian) then the answer ; `null` when none came in time ; an empty array once the queue is closed.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_apimaker_EngineNative_take<'caller>(
    mut env: EnvUnowned<'caller>,
    _class: JClass<'caller>,
    queue: jlong,
    wait: jint,
) -> JByteArray<'caller> {
    env.with_env(|env| -> Result<_, Error> {
        let mut id = 0_u64;
        let mut answer = AmBytes::none();
        // SAFETY: a place for a number and one for bytes.
        let taken_one = unsafe { c::am_engine_take(number(queue), millis(wait), &raw mut id, &raw mut answer) };
        match taken_one {
            1 => {
                let answer = taken(answer);
                let mut out = Vec::with_capacity(8 + answer.len());
                out.extend_from_slice(&id.to_le_bytes());
                out.extend_from_slice(&answer);
                env.byte_array_from_slice(&out)
            }
            0 => Ok(JByteArray::null()),
            _ => env.byte_array_from_slice(&[]),
        }
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// `static native void queueClose(long queue)`.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_apimaker_EngineNative_queueClose<'caller>(
    _env: EnvUnowned<'caller>,
    _class: JClass<'caller>,
    queue: jlong,
) {
    c::am_engine_queue_close(number(queue));
}
