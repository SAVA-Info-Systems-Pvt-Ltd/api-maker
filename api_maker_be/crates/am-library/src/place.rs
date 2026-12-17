//! What the process is told once, when an app opens its first engine : where the engine's files are (next to this
//! library), that the library stays loaded, where the engine writes what it says, and that its panics are said there.

use std::path::{Path, PathBuf};
use std::sync::Once;

use crate::engine::Log;

static SETTLED: Once = Once::new();

/// Settles the process for the engines, once : the first project opened says where they write what they say.
pub(crate) fn settle_once(project: &Path, log: Log) {
    SETTLED.call_once(|| {
        if let Some(library) = own_file() {
            keep_loaded(&library);
            am_core::program::runs_from_library(library);
        }
        start_log(project, log);
        say_panics();
    });
}

/// The file of this library : what the engine's files are next to.
#[cfg(unix)]
fn own_file() -> Option<PathBuf> {
    use std::os::unix::ffi::OsStrExt as _;

    let mut found = std::mem::MaybeUninit::<libc::Dl_info>::zeroed();
    let here: fn() -> Option<PathBuf> = own_file;
    // SAFETY: an address of this library, and a place the system writes what it found to.
    if unsafe { libc::dladdr(here as *const std::ffi::c_void, found.as_mut_ptr()) } == 0 {
        return None;
    }
    // SAFETY: the call above succeeded : it wrote the place.
    let name = unsafe { found.assume_init() }.dli_fname;
    if name.is_null() {
        return None;
    }
    // SAFETY: a text of the system, ended by a zero byte, for as long as the library is loaded.
    let name = unsafe { std::ffi::CStr::from_ptr(name) };
    let path = PathBuf::from(std::ffi::OsStr::from_bytes(name.to_bytes()));
    Some(std::fs::canonicalize(&path).unwrap_or(path))
}

/// The file of this library : what the engine's files are next to.
#[cfg(windows)]
fn own_file() -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt as _;

    const FROM_ADDRESS: u32 = 0x4;
    const UNCHANGED_REFCOUNT: u32 = 0x2;
    unsafe extern "system" {
        fn GetModuleHandleExW(flags: u32, name: *const u16, module: *mut *mut std::ffi::c_void) -> i32;
        fn GetModuleFileNameW(module: *mut std::ffi::c_void, name: *mut u16, size: u32) -> u32;
    }
    let here: fn() -> Option<PathBuf> = own_file;
    let mut module = std::ptr::null_mut();
    // SAFETY: an address of this library ; the module is not counted again.
    if unsafe { GetModuleHandleExW(FROM_ADDRESS | UNCHANGED_REFCOUNT, here as *const u16, &raw mut module) } == 0 {
        return None;
    }
    let mut name = vec![0_u16; 32_768];
    // SAFETY: a module of this process, and room for its name.
    let length = unsafe { GetModuleFileNameW(module, name.as_mut_ptr(), 32_768) };
    if length == 0 {
        return None;
    }
    name.truncate(length as usize);
    Some(PathBuf::from(std::ffi::OsString::from_wide(&name)))
}

#[cfg(not(any(unix, windows)))]
fn own_file() -> Option<PathBuf> {
    None
}

/// The library is never unloaded : the threads of its engines run its code until the process ends. (A language which
/// lets go of what it loaded, PHP at the end of a request, would unload it under them.)
#[cfg(unix)]
fn keep_loaded(library: &Path) {
    use std::os::unix::ffi::OsStrExt as _;

    let Ok(name) = std::ffi::CString::new(library.as_os_str().as_bytes()) else { return };
    // SAFETY: the file of a library this process loaded already : loading it again only counts it, and `NODELETE` keeps it.
    let _ = unsafe { libc::dlopen(name.as_ptr(), libc::RTLD_NOW | libc::RTLD_NOLOAD | libc::RTLD_NODELETE) };
}

/// The library is never unloaded : the threads of its engines run its code until the process ends.
#[cfg(windows)]
fn keep_loaded(_: &Path) {
    const FROM_ADDRESS: u32 = 0x4;
    const PIN: u32 = 0x1;
    unsafe extern "system" {
        fn GetModuleHandleExW(flags: u32, name: *const u16, module: *mut *mut std::ffi::c_void) -> i32;
    }
    let here: fn(&Path) = keep_loaded;
    let mut module = std::ptr::null_mut();
    // SAFETY: an address of this library ; pinned, it stays until the process ends.
    let _ = unsafe { GetModuleHandleExW(FROM_ADDRESS | PIN, here as *const u16, &raw mut module) };
}

#[cfg(not(any(unix, windows)))]
fn keep_loaded(_: &Path) {}

/// Where the engines write what they say, as the server's log is filtered (`AM_LOG`). A process whose log is set up
/// already (an app of Rust with its own) keeps it : the engines write there.
fn start_log(project: &Path, log: Log) {
    use tracing_subscriber::EnvFilter;

    let filter = || {
        EnvFilter::try_from_env("AM_LOG").unwrap_or_else(|_| {
            EnvFilter::new("info,swc=warn,tiberius::tds::stream::token=off,tiberius::client::tls_stream=error")
        })
    };
    let lines = tracing_subscriber::fmt()
        .with_env_filter(filter())
        .with_target(false)
        .with_timer(tracing_subscriber::fmt::time::ChronoLocal::new("%d-%m-%Y %H:%M:%S".to_owned()))
        .log_internal_errors(false);
    match log {
        Log::Off => {}
        Log::Stderr => {
            let ansi = std::io::IsTerminal::is_terminal(&std::io::stderr());
            let _ = lines.with_ansi(ansi).with_writer(std::io::stderr).try_init();
        }
        Log::File => {
            let folder = project.join(".run");
            let _ = std::fs::create_dir_all(&folder);
            let file = std::fs::OpenOptions::new().create(true).append(true).open(folder.join("app.log"));
            match file {
                Ok(file) => {
                    // One write for each line, at the end of the file : lines of several threads never mix.
                    let _ = lines.with_ansi(false).with_writer(std::sync::Arc::new(file)).try_init();
                }
                Err(_) => {
                    let _ = lines.with_ansi(false).with_writer(std::io::stderr).try_init();
                }
            }
        }
    }
}

/// A panic of the engine is said in its log, with where it happened, before what the app said of panics runs.
fn say_panics() {
    let earlier = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        let thread = std::thread::current();
        if thread.name().is_some_and(|name| name.starts_with("am-")) {
            let said = panic
                .payload()
                .downcast_ref::<&str>()
                .map(|said| (*said).to_owned())
                .or_else(|| panic.payload().downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "nothing which can be read".to_owned());
            let place = panic.location().map_or_else(|| "a place nobody noted".to_owned(), ToString::to_string);
            let backtrace = std::backtrace::Backtrace::force_capture();
            tracing::error!(thread = thread.name().unwrap_or_default(), at = %place, "panic : {said}\n{backtrace}");
            return;
        }
        earlier(panic);
    }));
}
