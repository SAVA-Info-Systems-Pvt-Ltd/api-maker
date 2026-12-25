//! API Maker as a library of an app : the engine of the app's project folder (`api_maker/`) inside the app's own
//! process, reached by functions of C instead of the network.
//!
//! The clients of every language load the library of this crate (`libam_engine`, crate `am-engine`) : supabase-js and
//! the other clients of Supabase send their requests to it, `g.sys` makes its calls through it, Realtime's sockets
//! open in it. Nothing goes over HTTP between the app and its engine.
//!
//! | Language | How it calls the library |
//! |---|---|
//! | Node.js, Bun, Deno | the addon `am_engine.node` (crate `am-engine-napi`) |
//! | Python | `ctypes` |
//! | Go | cgo |
//! | Rust | `libloading` |
//! | .NET | function pointers (P/Invoke) |
//! | Java, Kotlin | JNI : the functions of `dev.apimaker.EngineNative` are in the library itself |
//! | PHP | FFI |
//!
//! # The engine in the app's process
//!
//! [`engine::open`] starts the engine of a folder the way `api_maker_be project dev` starts it ([`am_server::boot`]) :
//! its Redis and its PostgreSQL in Docker first when `config.toml` asks for them, then the whole server : the
//! Supabase-compatible endpoints, `g.sys`, the schedulers, the code of the project. It opens no port of the project
//! unless the app asks for them (`listen`) : one process of a machine may open them, and an app of many processes (a
//! cluster of Node.js, gunicorn, PHP-FPM) runs an engine in each, which answers its own process. Such an engine listens
//! on a port of 127.0.0.1 it took itself, which the Edge Functions of the project call, and nothing else is told of.
//! Its sandboxes, its folders and its name among the servers of the installation are told apart by that port.
//!
//! An engine opened twice in one process is the same one. The last close stops it, as the server stops : what the
//! requests left behind is written, the locks of the schedulers are let go, the sandboxes are removed.
//!
//! # Calls
//!
//! A request of the app ([`c::am_engine_fetch`]) is answered by the endpoints of the project, `/am/v1/sys` among them,
//! or by the router of the server for any other path, as on the port. A call of `g.sys` ([`c::am_engine_sys`]) is the
//! call the code of the project makes, without a request : the app holds the project's secrets itself. A body which
//! comes in pieces (an Edge Function which streams, the rows of a stream of `g.sys`) and the messages of a socket of
//! Realtime are taken a piece at a time ([`c::am_engine_next`]) : nothing is read ahead of the app. [`wire`] says how
//! requests and answers are written.
#![allow(
    unsafe_code,
    reason = "a library of functions of C : what calls them gives bytes by their first byte and their length"
)]
#![allow(
    clippy::missing_safety_doc,
    reason = "every function of C says what its caller gives it, in its own documentation"
)]

pub mod c;
pub mod engine;
pub mod pieces;
mod place;
pub mod queue;
pub mod wire;

#[cfg(test)]
mod tests;
