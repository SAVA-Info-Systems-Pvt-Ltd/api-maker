//! How the agent of Node.js, Bun and Deno reaches the core of API Maker.
//!
//! The core is one library of functions of C (`libam_agent.so`, crate `am-ffi`), which holds everything an agent does.
//! Node.js, Bun and Deno load a library which has to speak Node-API : that is a thin door (crate `am-napi`), and this crate
//! is what it does to reach the core : it finds the library, loads it, and calls its functions.
//!
//! The library is the one the environment names (`AM_AGENT_LIBRARY`), else the one next to the door. What a door gets
//! from it is an error when neither is there : its runner then works as one without an agent.
#![allow(
    unsafe_code,
    reason = "a library loaded while the process runs : its functions are found by their names, and take texts by their first byte and their length"
)]

use std::borrow::Cow;
use std::ffi::{OsString, c_char};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use libloading::Library;

/// The runner keeps the code it is sent under its number (`flags` of [`Core::attach`]).
pub const REFS: u32 = 2;

/// What a message is : the backend is gone, nothing follows. The numbers are the ones of `include/am_agent.h`.
pub const GONE: i32 = 0;
/// What a message is : a frame of the backend the runner is to read itself.
pub const FROM_BACKEND: i32 = 1;
/// What a message is : a message of the agent in this process.
pub const FROM_AGENT: i32 = 2;
/// What a message is : the answer of a call of `g.sys`.
pub const ANSWER: i32 = 3;

/// The variable of the environment of a runner which names the library of the core.
const NAMED_BY: &str = "AM_AGENT_LIBRARY";
/// The name of the library as a package of API Maker delivers it : in the images of the sandboxes too.
const DELIVERED: &str = "libam_agent.so";

/// A function of a door which is handed each message, from a thread of the agent : `kind` is what it is, `id` the
/// number of the call it answers, and `text` its bytes, which are read before the function comes back.
pub type Listener = unsafe extern "C" fn(kind: i32, id: u64, text: *const u8, len: usize);

/// Bytes the core made, as its functions give them.
#[repr(C)]
#[derive(Debug)]
struct Bytes {
    ptr: *mut u8,
    len: usize,
    cap: usize,
}

impl Bytes {
    const fn none() -> Self {
        Self { ptr: std::ptr::null_mut(), len: 0, cap: 0 }
    }
}

type Attach = unsafe extern "C" fn(i32, i32, *const u8, usize, u32, Option<Listener>, *mut Bytes) -> i32;
type Call = unsafe extern "C" fn(i32, u64, *const u8, usize, *const u8, usize, u64) -> i32;
type Say = unsafe extern "C" fn(i32, *const u8, usize);
type Print = unsafe extern "C" fn(*const u8, usize);
type Free = unsafe extern "C" fn(Bytes);
type Build = unsafe extern "C" fn() -> *const c_char;

/// The library of the core, loaded : it stays for as long as the process runs.
#[derive(Debug)]
pub struct Core {
    attach: Attach,
    call: Call,
    say: Say,
    print: Print,
    free: Free,
    build: Build,
    _library: Library,
}

/// Bytes of the core : they go back to it when they are dropped.
#[derive(Debug)]
pub struct Given {
    bytes: Bytes,
    free: Free,
}

impl Given {
    /// The bytes.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        if self.bytes.ptr.is_null() || self.bytes.len == 0 {
            return &[];
        }
        // SAFETY: `len` bytes of the core at `ptr`, which stay until they are given back.
        unsafe { std::slice::from_raw_parts(self.bytes.ptr, self.bytes.len) }
    }

    /// The bytes as a text : what is no UTF-8 in them is replaced.
    #[must_use]
    pub fn text(&self) -> Cow<'_, str> {
        String::from_utf8_lossy(self.as_bytes())
    }
}

impl Drop for Given {
    fn drop(&mut self) {
        let bytes = std::mem::replace(&mut self.bytes, Bytes::none());
        // SAFETY: bytes the core gave, given back once.
        unsafe { (self.free)(bytes) };
    }
}

// SAFETY: the bytes belong to this value alone, and the core takes them back from any thread.
unsafe impl Send for Given {}

/// The name of the sources this library was built from : a backend starts only an agent built from its own, and reads
/// it from the bytes of the file, which is why they carry it.
#[must_use]
pub fn build() -> &'static str {
    am_build::of_program(am_build::MARKED.as_bytes()).unwrap_or(am_build::BUILD)
}

/// The core of this process, loaded the first time it is asked for.
///
/// # Errors
///
/// When it can not be found or loaded : said every time it is asked.
pub fn core() -> Result<&'static Core, String> {
    static CORE: OnceLock<Result<Core, String>> = OnceLock::new();
    CORE.get_or_init(|| {
        let places = places(std::env::var_os(NAMED_BY), own_file().as_deref());
        let core = Core::found_in(&places)?;
        // A door and a core of other sources do not fit : the functions may have changed.
        let (built, door) = (core.built_from(), build());
        if built != door {
            return Err(format!("the core of the agent was built from other sources ({built}) than its door ({door})"));
        }
        Ok(core)
    })
    .as_ref()
    .map_err(Clone::clone)
}

/// The files the library of the core may be, the first first : what the environment names and nothing else when it
/// names one, else the file next to `own`, the library this code is part of, under the name a package delivers it with
/// and the one cargo builds it with. The last place is the name alone, which the system looks for.
fn places(named: Option<OsString>, own: Option<&Path>) -> Vec<PathBuf> {
    if let Some(named) = named.filter(|named| !named.is_empty()) {
        return vec![PathBuf::from(named)];
    }
    let built = format!("{}am_ffi{}", std::env::consts::DLL_PREFIX, std::env::consts::DLL_SUFFIX);
    let beside = own.and_then(Path::parent);
    let mut places: Vec<PathBuf> =
        beside.map(|folder| vec![folder.join(DELIVERED), folder.join(&built)]).unwrap_or_default();
    places.push(PathBuf::from(built));
    places
}

/// The file of the library this code is part of.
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
    Some(PathBuf::from(std::ffi::OsStr::from_bytes(name.to_bytes())))
}

/// The file of the library this code is part of : on Windows the server names the core (`AM_AGENT_LIBRARY`).
#[cfg(not(unix))]
const fn own_file() -> Option<PathBuf> {
    None
}

impl Core {
    /// The core in the first of `places` which loads.
    fn found_in(places: &[PathBuf]) -> Result<Self, String> {
        let mut why = String::from("no place to look in");
        for place in places {
            // A file which is not there says little : the next place is tried.
            if place.components().count() > 1 && !place.is_file() {
                why = format!("{} is not there", place.display());
                continue;
            }
            // SAFETY: the library of the core of this version of API Maker : what it does when it is loaded is
            // what `mimalloc` does, and nothing of it runs before it is called.
            match unsafe { Library::new(place) } {
                Ok(library) => return Self::of(library),
                Err(error) => why = format!("{} : {error}", place.display()),
            }
        }
        Err(format!("the core of the agent could not be loaded : {why}"))
    }

    fn of(library: Library) -> Result<Self, String> {
        /// A function of the library, by its name.
        fn function<T: Copy>(library: &Library, name: &str) -> Result<T, String> {
            // SAFETY: the type of each function is the one `include/am_agent.h` says.
            let found = unsafe { library.get::<T>(name) };
            found.map(|symbol| *symbol).map_err(|error| format!("the core of the agent has no {name} : {error}"))
        }
        Ok(Self {
            attach: function(&library, "am_agent_attach")?,
            call: function(&library, "am_agent_call")?,
            say: function(&library, "am_agent_say")?,
            print: function(&library, "am_agent_print")?,
            free: function(&library, "am_agent_free")?,
            build: function(&library, "am_agent_build")?,
            _library: library,
        })
    }

    /// The name of the sources the core was built from.
    #[must_use]
    pub fn built_from(&self) -> String {
        // SAFETY: a text of the core, ended by a zero byte, which stays.
        unsafe { std::ffi::CStr::from_ptr((self.build)()) }.to_string_lossy().into_owned()
    }

    /// Hands the pipe of the runner over to the agent : every message is handed to `listener`.
    ///
    /// # Errors
    ///
    /// Why the agent could not take the pipe : the runner reads it itself then.
    pub fn attach(&self, input: i32, output: i32, runtime: &str, flags: u32, listener: Listener) -> Result<(), String> {
        let mut why = Bytes::none();
        // SAFETY: a text of `runtime.len()` bytes, a place the core writes to, and a function which can be called from
        // any thread for as long as the process runs : what a door gives is a function of its own.
        let attached = unsafe {
            (self.attach)(input, output, runtime.as_ptr(), runtime.len(), flags, Some(listener), &raw mut why)
        };
        if attached == 0 {
            return Ok(());
        }
        Err(self.given(why).text().into_owned())
    }

    /// Bytes the core gave.
    const fn given(&self, bytes: Bytes) -> Given {
        Given { bytes, free: self.free }
    }

    /// A call of `g.sys` which is answered later, as a message of the kind [`ANSWER`] with the number `id`. `false` when
    /// the core of the agent did not start : nothing answers.
    #[must_use]
    pub fn call(&self, local: bool, run: u64, api: &str, args: &str, id: u64) -> bool {
        // SAFETY: two texts, which the core copies.
        let called =
            unsafe { (self.call)(i32::from(local), run, api.as_ptr(), api.len(), args.as_ptr(), args.len(), id) };
        called != 0
    }

    /// A message the runner says : to the agent in this process (`local`), or to the backend.
    pub fn say(&self, local: bool, frame: &[u8]) {
        // SAFETY: bytes the core copies.
        unsafe { (self.say)(i32::from(local), frame.as_ptr(), frame.len()) };
    }

    /// What the code printed : it goes to the console of its account.
    pub fn print(&self, text: &[u8]) {
        // SAFETY: bytes the core reads before it comes back.
        unsafe { (self.print)(text.as_ptr(), text.len()) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_environment_names_is_the_only_place() {
        let named = OsString::from("/opt/am/node/libam_agent.so");
        let own = Path::new("/opt/am/node/agent.node");
        assert_eq!(places(Some(named), Some(own)), [PathBuf::from("/opt/am/node/libam_agent.so")]);
    }

    #[test]
    fn the_core_is_looked_for_next_to_the_door_under_both_of_its_names() {
        let own = Path::new("/opt/am/node/agent.node");
        let built = format!("{}am_ffi{}", std::env::consts::DLL_PREFIX, std::env::consts::DLL_SUFFIX);
        let expected = [
            PathBuf::from("/opt/am/node/libam_agent.so"),
            Path::new("/opt/am/node").join(&built),
            PathBuf::from(&built),
        ];
        assert_eq!(places(None, Some(own)), expected);
        assert_eq!(places(Some(OsString::new()), Some(own)), expected, "an empty variable names nothing");
        assert_eq!(places(None, None), [PathBuf::from(built)]);
    }

    #[test]
    fn a_library_which_is_not_there_is_said_with_its_place() {
        let folder = tempfile::tempdir().expect("a folder");
        let missing = folder.path().join("libam_agent.so");
        let why = Core::found_in(std::slice::from_ref(&missing)).expect_err("nothing to load");
        assert!(why.contains("libam_agent.so") && why.contains("is not there"), "{why}");
        assert!(Core::found_in(&[]).expect_err("no place").contains("no place"));
    }

    #[test]
    fn a_file_which_is_no_library_is_refused() {
        let folder = tempfile::tempdir().expect("a folder");
        let file = folder.path().join("libam_agent.so");
        std::fs::write(&file, b"no library").expect("the file");
        let why = Core::found_in(&[file]).expect_err("no library");
        assert!(why.contains("could not be loaded"), "{why}");
    }

    #[cfg(unix)]
    #[test]
    fn this_code_knows_the_file_it_is_part_of() {
        let own = own_file().expect("the file of this test");
        assert!(own.is_file(), "{}", own.display());
    }

    #[test]
    fn the_name_of_the_sources_is_the_one_of_this_build() {
        assert_eq!(build(), am_build::BUILD);
    }
}
