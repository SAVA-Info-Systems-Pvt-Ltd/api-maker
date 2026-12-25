//! The core of API Maker as one library of functions of C : every agent of a sandbox runs this file's code.
//!
//! The addon of Node.js, Bun and Deno is a thin door to it (crate `am-napi`, through `am-door`). The core is in the package of
//! API Maker once.
//!
//! The functions are the crate [`am_agent_c`] (`include/am_agent.h` says the same in C). A `cdylib` exports the functions
//! of C of the crates it is linked with : naming the crate is all it takes.

use am_agent_c as _;

// The allocator of the core, unless the build asks for the one of the system (the feature `system-allocator` : a build
// to look at the memory of a runner with the tools of the system, which see what malloc gives only).
#[cfg(not(feature = "system-allocator"))]
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;
