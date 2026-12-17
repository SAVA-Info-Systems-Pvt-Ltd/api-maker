//! The file the engine runs from, and the files which come with it.
//!
//! The server is a program (`api_maker_be`) : what comes with it is next to it (`am_tools`, the cores of the sandboxes,
//! the admin panel of a package). An app which loads the engine into its own process (the library of crate
//! `am-library`, `libam_engine`) runs the engine from that library : what comes with it is next to the library then,
//! never next to the program of the app (`node`, `python3`, `java`…).

use std::path::PathBuf;
use std::sync::OnceLock;

/// The library the engine runs from, once an app loaded it.
static LIBRARY: OnceLock<PathBuf> = OnceLock::new();

/// Says that the engine of this process runs from the library at `path` (an app loaded it). Said once : a library is
/// loaded once by a process.
pub fn runs_from_library(path: PathBuf) {
    let _ = LIBRARY.set(path);
}

/// The file the engine runs from : its library when an app loaded it, else the program of the process.
#[must_use]
pub fn path() -> Option<PathBuf> {
    LIBRARY.get().cloned().or_else(|| std::env::current_exe().ok())
}

/// Whether the engine runs inside the process of an app, loaded as a library.
#[must_use]
pub fn in_app() -> bool {
    LIBRARY.get().is_some()
}
