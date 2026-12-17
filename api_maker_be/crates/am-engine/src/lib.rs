//! API Maker as a library of an app, as one file (`libam_engine.so`, `libam_engine.dylib`, `am_engine.dll`) : the
//! functions of C of crate [`am_library`] (`crates/am-library/include/am_engine.h`), and the ones the JVM calls
//! ([`jvm`]). A `cdylib` exports the functions of C of the crates it is linked with : naming the crate is all it takes.

use am_library as _;

pub mod jvm;

// The allocator of the engine, unless the build asks for the one of the system.
#[cfg(not(feature = "system-allocator"))]
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;
