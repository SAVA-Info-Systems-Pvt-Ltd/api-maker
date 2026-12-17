//! The engine of the app's project folder, inside this process : the library of the engine (`libam_engine`), loaded
//! with `libloading` and called by its functions of C, without the network. Every request of the app's Supabase
//! client, every call of `g` and every socket of Realtime of the local engine goes through here : no HTTP between the
//! app and its engine.
//!
//! ```ignore
//! let engine = api_maker_client::Engine::open(std::path::Path::new("api_maker"), Default::default())?;
//! let answer = engine.fetch("GET", "/rest/v1/notes?select=*", &[("apikey", &key)], b"");
//! ```
//!
//! A call waits on the thread which makes it while the engine works on its own threads (in async code :
//! `spawn_blocking`). The library is the one `AM_ENGINE_LIBRARY` names ; else the one next to `AM_ENGINE_PATH`, next to
//! `api_maker_be` on the `PATH`, or in the npm package of the engine for this machine
//! (`node_modules/<engine package>-<platform>-<arch>`, looked for from the current folder up).

use std::collections::HashMap;
use std::ffi::{CStr, c_char};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Duration;

use serde_json::Value;

use crate::{Error, names};

/// The version of the functions of the library this client calls (`am_engine_abi`).
pub const ABI: u32 = 1;

/// The calls of `g` in the form of the runner of JavaScript : the client of Rust sends plain JSON.
const TAGGED: u32 = 1;
/// The body of an answer comes in pieces.
const STREAMED: u16 = 1;

/// The file of the library of the engine on this system.
#[must_use]
pub const fn library_file() -> &'static str {
    if cfg!(windows) {
        "am_engine.dll"
    } else if cfg!(target_os = "macos") {
        "libam_engine.dylib"
    } else {
        "libam_engine.so"
    }
}

/// This machine as npm names the packages of the engine : `darwin-arm64`, `linux-x64`, `win32-x64`.
fn npm_platform() -> String {
    let system = match std::env::consts::OS {
        "macos" => "darwin",
        "windows" => "win32",
        other => other,
    };
    let arch = match std::env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        other => other,
    };
    format!("{system}-{arch}")
}

/// The library of the engine : `AM_ENGINE_LIBRARY`, else next to `AM_ENGINE_PATH`, next to `api_maker_be` on the
/// `PATH`, or in the npm package of the engine for this machine, looked for from `cwd` up.
///
/// # Errors
///
/// [`Error::Engine`] which says what to install when it is nowhere.
pub fn library_path(cwd: &Path) -> Result<PathBuf, Error> {
    if let Some(named) = std::env::var_os("AM_ENGINE_LIBRARY").filter(|named| !named.is_empty()) {
        let path = std::path::absolute(PathBuf::from(named)).map_err(|error| Error::Engine(error.to_string()))?;
        if !path.is_file() {
            return Err(Error::Engine(format!(
                "AM_ENGINE_LIBRARY names {}, which is not there : the file of the API Maker engine library ({})",
                path.display(),
                library_file()
            )));
        }
        return Ok(path);
    }
    let mut places = Vec::new();
    if let Some(program) = std::env::var_os("AM_ENGINE_PATH").filter(|program| !program.is_empty())
        && let Some(folder) =
            std::path::absolute(PathBuf::from(program)).ok().and_then(|program| program.parent().map(Path::to_path_buf))
    {
        places.push(folder.join(library_file()));
    }
    let program = if cfg!(windows) { "api_maker_be.exe" } else { "api_maker_be" };
    if let Some(paths) = std::env::var_os("PATH") {
        places.extend(
            std::env::split_paths(&paths)
                .filter(|folder| folder.join(program).is_file())
                .map(|folder| folder.join(library_file())),
        );
    }
    let packaged: PathBuf = format!("{}-{}", names::ENGINE_PACKAGE, npm_platform()).split('/').collect();
    let cwd = std::path::absolute(cwd).unwrap_or_else(|_| cwd.to_path_buf());
    places.extend(cwd.ancestors().map(|folder| folder.join("node_modules").join(&packaged).join(library_file())));
    places.into_iter().find(|place| place.is_file()).ok_or_else(|| {
        Error::Engine(format!(
            "the API Maker engine library ({}) is not found : npm install {} in the app's folder (or set AM_ENGINE_LIBRARY to the file of the library)",
            library_file(),
            names::ENGINE_PACKAGE
        ))
    })
}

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

/// The library of the engine, loaded once : the functions of `include/am_engine.h`.
struct Library {
    free: unsafe extern "C" fn(AmBytes),
    open: unsafe extern "C" fn(*const u8, usize, *mut AmBytes) -> u64,
    wait: unsafe extern "C" fn(u64, u32, *mut AmBytes) -> i32,
    close: unsafe extern "C" fn(u64, u32),
    describe: unsafe extern "C" fn(u64, *mut AmBytes) -> i32,
    fetch_wait: unsafe extern "C" fn(u64, *const u8, usize, *const u8, usize, *mut AmBytes),
    sys_wait: unsafe extern "C" fn(u64, *const u8, usize, *const u8, usize, u32, *mut AmBytes),
    socket_wait: unsafe extern "C" fn(u64, *const u8, usize, *mut AmBytes),
    send: unsafe extern "C" fn(u64, u32, *const u8, usize) -> i32,
    next_wait: unsafe extern "C" fn(u64, *mut AmBytes),
    drop: unsafe extern "C" fn(u64),
    build: unsafe extern "C" fn() -> *const c_char,
    _library: libloading::Library,
}

static LOADED: OnceLock<Result<Library, String>> = OnceLock::new();

/// A function of the library, by its name.
///
/// # Safety
///
/// `T` is the type of the function of that name.
unsafe fn function<T: Copy>(library: &libloading::Library, name: &str) -> Result<T, String> {
    // SAFETY: what the caller says.
    unsafe { library.get::<T>(name.as_bytes()) }
        .map(|found| *found)
        .map_err(|error| format!("the API Maker engine library has no {name} : {error}"))
}

fn load(path: &Path) -> Result<Library, String> {
    // SAFETY: the library of the engine : loading it runs nothing but what a library of Rust runs when it is loaded.
    let library = unsafe { libloading::Library::new(path) }
        .map_err(|error| format!("the API Maker engine library at {} could not be loaded : {error}", path.display()))?;
    // SAFETY: the functions of `include/am_engine.h`, with their types.
    unsafe {
        let abi: unsafe extern "C" fn() -> u32 = function(&library, "am_engine_abi")?;
        let found = abi();
        if found != ABI {
            return Err(format!(
                "the API Maker engine library at {} speaks version {found} of its functions, this client {ABI} : update both",
                path.display()
            ));
        }
        Ok(Library {
            free: function(&library, "am_engine_free")?,
            open: function(&library, "am_engine_open")?,
            wait: function(&library, "am_engine_wait")?,
            close: function(&library, "am_engine_close")?,
            describe: function(&library, "am_engine_describe")?,
            fetch_wait: function(&library, "am_engine_fetch_wait")?,
            sys_wait: function(&library, "am_engine_sys_wait")?,
            socket_wait: function(&library, "am_engine_socket_wait")?,
            send: function(&library, "am_engine_send")?,
            next_wait: function(&library, "am_engine_next_wait")?,
            drop: function(&library, "am_engine_drop")?,
            build: function(&library, "am_engine_build")?,
            _library: library,
        })
    }
}

/// The library, loaded the first time from where `cwd` finds it.
fn library(cwd: &Path) -> Result<&'static Library, Error> {
    let path = match LOADED.get() {
        Some(_) => None,
        None => Some(library_path(cwd)?),
    };
    LOADED
        .get_or_init(|| path.map_or_else(|| Err("the library was not found".to_owned()), |path| load(&path)))
        .as_ref()
        .map_err(|why| Error::Engine(why.clone()))
}

/// Whether this process loaded the library of the engine : it is loaded once.
#[must_use]
pub fn library_loaded() -> bool {
    LOADED.get().is_some_and(Result::is_ok)
}

impl Library {
    /// The bytes the library gave, copied and given back.
    fn taken(&self, given: AmBytes) -> Vec<u8> {
        if given.ptr.is_null() {
            return Vec::new();
        }
        // SAFETY: bytes the library gave, alive until they are given back below.
        let copy = unsafe { std::slice::from_raw_parts(given.ptr, given.len) }.to_vec();
        // SAFETY: given back once.
        unsafe { (self.free)(given) };
        copy
    }
}

/// How the engine of a folder runs in this process.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EngineOptions {
    /// The ports of the project open too (its APIs for browsers, the admin panel) : one process of a machine may.
    pub listen: bool,
    /// Where the engine writes what it says : `file` (`api_maker/.run/app.log`, the default), `stderr` or `off`.
    pub log: Option<String>,
}

/// An answer of the engine : its status, its headers, the stream its body comes from when it comes in pieces, its body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    /// The status.
    pub status: u16,
    /// The headers.
    pub headers: Vec<(String, String)>,
    /// The stream of a body which comes in pieces ([`Engine::next`]).
    pub stream: Option<u64>,
    /// The body (empty when it comes in pieces).
    pub body: Vec<u8>,
}

impl Answer {
    /// The value of a header : the first of that name, case aside.
    #[must_use]
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(named, _)| named.eq_ignore_ascii_case(name)).map(|(_, value)| value.as_str())
    }

    /// The body as JSON.
    ///
    /// # Errors
    ///
    /// When it is no JSON.
    pub fn json(&self) -> Result<Value, serde_json::Error> {
        serde_json::from_slice(&self.body)
    }
}

/// A piece of a stream or of a socket.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Piece {
    /// No more pieces : the stream ended, the socket closed.
    End,
    /// Bytes of a body, a line of a call of `g`, a message of text of a socket.
    Data(Vec<u8>),
    /// A message of bytes of a socket.
    Binary(Vec<u8>),
    /// The stream failed : why.
    Failed(String),
}

/// The head of a request, as the library reads it : the method, the target, the headers, lengths little-endian.
#[must_use]
pub fn write_head(method: &str, target: &str, headers: &[(&str, &str)]) -> Vec<u8> {
    fn text(head: &mut Vec<u8>, value: &str) {
        head.extend_from_slice(&u32::try_from(value.len()).unwrap_or(u32::MAX).to_le_bytes());
        head.extend_from_slice(value.as_bytes());
    }
    let size = 12
        + method.len()
        + target.len()
        + headers.iter().map(|(name, value)| 8 + name.len() + value.len()).sum::<usize>();
    let mut head = Vec::with_capacity(size);
    text(&mut head, method);
    text(&mut head, target);
    head.extend_from_slice(&u32::try_from(headers.len()).unwrap_or(u32::MAX).to_le_bytes());
    for (name, value) in headers {
        text(&mut head, name);
        text(&mut head, value);
    }
    head
}

/// An answer, as the library writes it.
///
/// # Errors
///
/// When it is cut short (never, unless the library and the client differ).
pub fn read_answer(data: &[u8]) -> Result<Answer, String> {
    let cut = || "an answer of the API Maker engine library is cut short".to_owned();
    let number = |at: usize| -> Result<usize, String> {
        data.get(at..at + 4)
            .map(|bytes| u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize)
            .ok_or_else(cut)
    };
    let status = data.get(0..2).map(|bytes| u16::from_le_bytes([bytes[0], bytes[1]])).ok_or_else(cut)?;
    let flags = data.get(2..4).map(|bytes| u16::from_le_bytes([bytes[0], bytes[1]])).ok_or_else(cut)?;
    let count = number(4)?;
    let mut at = 8;
    let mut headers = Vec::with_capacity(count.min(1024));
    for _ in 0..count {
        let mut text = || -> Result<String, String> {
            let length = number(at)?;
            let value = data.get(at + 4..at + 4 + length).ok_or_else(cut)?;
            at += 4 + length;
            Ok(String::from_utf8_lossy(value).into_owned())
        };
        let name = text()?;
        let value = text()?;
        headers.push((name, value));
    }
    let stream = if flags & STREAMED == 0 {
        None
    } else {
        let bytes = data.get(at..at + 8).ok_or_else(cut)?;
        at += 8;
        Some(u64::from_le_bytes(bytes.try_into().map_err(|_| cut())?))
    };
    Ok(Answer { status, headers, stream, body: data.get(at..).unwrap_or_default().to_vec() })
}

/// The engine of a project folder in this process ([`Engine::open`]).
pub struct Engine {
    id: u64,
    folder: PathBuf,
    listen: bool,
    library: &'static Library,
}

impl std::fmt::Debug for Engine {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Engine")
            .field("folder", &self.folder)
            .field("listen", &self.listen)
            .finish_non_exhaustive()
    }
}

/// The engines of this process, by their folder.
fn engines() -> &'static Mutex<HashMap<PathBuf, Arc<Engine>>> {
    static ENGINES: OnceLock<Mutex<HashMap<PathBuf, Arc<Engine>>>> = OnceLock::new();
    ENGINES.get_or_init(Mutex::default)
}

impl Engine {
    /// The engine of a project folder in this process : opened the first time, the same one after. It starts beside
    /// the app : the requests wait until it answers ([`Engine::wait`] waits for it). Close it as the app ends
    /// ([`close_all`]).
    ///
    /// # Errors
    ///
    /// [`Error::Engine`] : the library is not found, or the folder is no project.
    pub fn open(folder: &Path, options: EngineOptions) -> Result<Arc<Self>, Error> {
        let folder =
            std::fs::canonicalize(folder).map_err(|error| Error::Engine(format!("{} : {error}", folder.display())))?;
        let mut open = engines().lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(known) = open.get(&folder) {
            if known.listen != options.listen {
                return Err(Error::Engine(format!(
                    "the API Maker engine of {} runs in this process with listen {} : open it the same way",
                    folder.display(),
                    known.listen
                )));
            }
            return Ok(Arc::clone(known));
        }
        let library = library(&folder)?;
        let said = serde_json::json!({ "project": folder, "listen": options.listen, "log": options.log.as_deref().unwrap_or("file") })
            .to_string();
        let mut why = AmBytes::none();
        // SAFETY: bytes of this call, and a place for bytes.
        let id = unsafe { (library.open)(said.as_ptr(), said.len(), &raw mut why) };
        if id == 0 {
            return Err(Error::Engine(String::from_utf8_lossy(&library.taken(why)).into_owned()));
        }
        let engine = Arc::new(Self { id, folder: folder.clone(), listen: options.listen, library });
        open.insert(folder, Arc::clone(&engine));
        Ok(engine)
    }

    /// The project folder of the engine.
    #[must_use]
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// The name of the sources the library was built from.
    #[must_use]
    pub fn build(&self) -> String {
        // SAFETY: a text of the library ended by a zero byte.
        unsafe { CStr::from_ptr((self.library.build)()) }.to_string_lossy().into_owned()
    }

    /// Waits at most `patience` until the engine answers : `Ok(true)` once it does, `Ok(false)` while it still starts.
    ///
    /// # Errors
    ///
    /// Why it could not start.
    pub fn wait(&self, patience: Duration) -> Result<bool, String> {
        let mut why = AmBytes::none();
        let millis = u32::try_from(patience.as_millis()).unwrap_or(u32::MAX);
        // SAFETY: a place for bytes.
        match unsafe { (self.library.wait)(self.id, millis, &raw mut why) } {
            1 => Ok(true),
            0 => Ok(false),
            _ => Err(String::from_utf8_lossy(&self.library.taken(why)).into_owned()),
        }
    }

    /// What the engine says of itself : its project, its keys, `api` (where it answers). Waits until it answers.
    ///
    /// # Errors
    ///
    /// Why it can not say it.
    pub fn describe(&self) -> Result<Value, String> {
        let mut given = AmBytes::none();
        // SAFETY: a place for bytes.
        let said = unsafe { (self.library.describe)(self.id, &raw mut given) };
        let text = self.library.taken(given);
        if said != 1 {
            return Err(String::from_utf8_lossy(&text).into_owned());
        }
        serde_json::from_slice(&text).map_err(|error| error.to_string())
    }

    /// A request : its answer, as the port of the engine answers it.
    #[must_use]
    pub fn fetch(&self, method: &str, target: &str, headers: &[(&str, &str)], body: &[u8]) -> Answer {
        let head = write_head(method, target, headers);
        let mut given = AmBytes::none();
        // SAFETY: bytes of this call, and a place for bytes.
        unsafe {
            (self.library.fetch_wait)(self.id, head.as_ptr(), head.len(), body.as_ptr(), body.len(), &raw mut given)
        };
        self.answer(given)
    }

    /// A call of `g.sys` : `args` the list of its arguments as JSON. A call which hands its rows over has a stream.
    #[must_use]
    pub fn sys(&self, call: &str, args: &[u8], tagged: bool) -> Answer {
        let mut given = AmBytes::none();
        let flags = if tagged { TAGGED } else { 0 };
        // SAFETY: bytes of this call, and a place for bytes.
        unsafe {
            (self.library.sys_wait)(
                self.id,
                call.as_ptr(),
                call.len(),
                args.as_ptr(),
                args.len(),
                flags,
                &raw mut given,
            )
        };
        self.answer(given)
    }

    /// Opens a socket of Realtime (`/realtime/v1/websocket?apikey=…&vsn=…`) : `101` and its stream, or why it was
    /// refused.
    #[must_use]
    pub fn socket(&self, target: &str, headers: &[(&str, &str)]) -> Answer {
        let head = write_head("GET", target, headers);
        let mut given = AmBytes::none();
        // SAFETY: bytes of this call, and a place for bytes.
        unsafe { (self.library.socket_wait)(self.id, head.as_ptr(), head.len(), &raw mut given) };
        self.answer(given)
    }

    /// Says a message on a socket : `false` once it is closed.
    #[must_use]
    pub fn send(&self, socket: u64, data: &[u8], binary: bool) -> bool {
        // SAFETY: bytes of this call.
        unsafe { (self.library.send)(socket, u32::from(binary), data.as_ptr(), data.len()) == 1 }
    }

    /// The next piece of a stream or of a socket.
    #[must_use]
    pub fn next(&self, stream: u64) -> Piece {
        let mut given = AmBytes::none();
        // SAFETY: a place for bytes.
        unsafe { (self.library.next_wait)(stream, &raw mut given) };
        let piece = self.library.taken(given);
        match piece.split_first() {
            Some((1, data)) => Piece::Data(data.to_vec()),
            Some((2, data)) => Piece::Binary(data.to_vec()),
            Some((3, data)) => Piece::Failed(String::from_utf8_lossy(data).into_owned()),
            _ => Piece::End,
        }
    }

    /// Lets a stream go before its end, or closes a socket.
    pub fn drop_stream(&self, stream: u64) {
        // SAFETY: a number the library gave.
        unsafe { (self.library.drop)(stream) };
    }

    /// Closes the engine of this process : it stops, waiting at most `patience` while it finishes what its requests
    /// left behind (the locks of its schedulers and of Realtime, its sandboxes).
    pub fn close(&self, patience: Duration) {
        let mut open = engines().lock().unwrap_or_else(PoisonError::into_inner);
        if open.get(&self.folder).is_some_and(|known| std::ptr::eq(known.as_ref(), self)) {
            open.remove(&self.folder);
        }
        drop(open);
        // SAFETY: the number the library gave.
        unsafe { (self.library.close)(self.id, u32::try_from(patience.as_millis()).unwrap_or(u32::MAX)) };
    }

    fn answer(&self, given: AmBytes) -> Answer {
        read_answer(&self.library.taken(given)).unwrap_or_else(|why| Answer {
            status: 500,
            headers: Vec::new(),
            stream: None,
            body: serde_json::json!({ "message": why }).to_string().into_bytes(),
        })
    }
}

/// Closes every engine of this process, each waiting at most `patience` : what an app does as it ends.
pub fn close_all(patience: Duration) {
    let open: Vec<Arc<Engine>> = engines().lock().unwrap_or_else(PoisonError::into_inner).values().cloned().collect();
    for engine in open {
        engine.close(patience);
    }
}
