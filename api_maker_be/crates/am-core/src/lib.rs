//! API Maker itself : what happens between a request and its answer.
//!
//! The Node.js backend defined what the APIs do, down to the words of every error. This crate does the same
//! things in Rust. Where the Node.js backend keeps data which is not code (the schemas requests are validated
//! with, the texts of the errors, the models of API Maker's own collections), that data is kept here (`assets/`) and
//! built into the program, so a client is answered with the words it always got.

// Whether a future is `Send` is asked of every future it awaits : a pull of git goes through more than the 128 levels of
// the default, down into the driver of MongoDB.
#![recursion_limit = "256"]

/// The stack of the threads which answer requests : of the server, and of the agent of a sandbox, which answers the
/// calls of the code of its runner with the handlers of the APIs.
///
/// What a caller sends may nest 512 deep (lists in lists, objects in objects : JSON and JSON5 are read no deeper,
/// [`am_value::json::MAX_DEPTH`]), and what walks it takes a piece of the stack for every level : up to 4.5 kB in a
/// build which is not optimised, measured where a query is made flat (`tests/never_panics.rs`). The 2 MiB a thread
/// has unless it is told do not hold that, and the end of a stack ends the process : it is no panic, nothing catches
/// it. Nothing of a stack is used before it is reached, so a tall one costs nothing.
pub const WORKER_STACK: usize = 8 << 20;

/// A hash map for what every request looks up, by keys which are no secret : faster than the default hasher.
pub(crate) type FastMap<K, V> = std::collections::HashMap<K, V, foldhash::fast::RandomState>;
/// A hash set for the same : [`FastMap`] without values.
pub(crate) type FastSet<T> = std::collections::HashSet<T, foldhash::fast::RandomState>;

/// The number of something which is looked for again and again, instead of its texts. (Two things are never taken for one : it has
/// 128 bits, and nobody outside of this process can work it out.)
pub(crate) fn number_of<T: std::hash::Hash + ?Sized>(what: &T) -> u128 {
    use std::hash::BuildHasher;
    static HASHERS: std::sync::LazyLock<[foldhash::quality::RandomState; 2]> =
        std::sync::LazyLock::new(Default::default);
    let [high, low] = HASHERS.each_ref().map(|hasher| u128::from(hasher.hash_one(what)));
    high << 64 | low
}

/// A large future on the heap, behind `dyn Future` : `boxed(one(…)).await` in place of `Box::pin(one(…)).await`.
///
/// The compiler compiles the body of an `async fn` where its future is polled, and the polls of every `Pin<Box<…>>` of a
/// crate in one unit : a change of any function awaited that way compiled the bodies of all of them again. Behind
/// `dyn Future` a body is compiled with the function which awaits it. (Not for a function which awaits itself : whether
/// its own future is `Send` can not be asked in its body.)
// Inlined : else the bodies are compiled with this function, all of them in one unit again.
#[inline]
pub(crate) fn boxed<'a, T>(
    future: impl Future<Output = T> + Send + 'a,
) -> std::pin::Pin<Box<dyn Future<Output = T> + Send + 'a>> {
    Box::pin(future)
}

pub mod agent;
pub mod app;
/// The appearance of the admin panel for each person : light or dark, the palette, flat colours, the font and its size.
pub mod appearance;
pub mod aqp;
pub mod background;
pub mod cache;
pub mod chance;
pub mod code;
pub mod code_locks;
pub mod configuration;
pub mod console;
pub mod consts;
pub mod cron;
pub mod custom;
pub mod cycle;
pub mod data_store;
pub mod db;
pub mod db_installer;
pub mod db_tokens;
pub mod engine;
pub mod env_secrets;
pub mod error;
pub mod events;
pub mod fetch;
pub mod files;
pub mod functions;
pub mod git;
pub mod instance;
#[cfg(test)]
mod jest_vectors;
pub mod jobs;
pub mod kept;
pub mod kv;
pub(crate) mod lean;
pub(crate) mod links;
pub mod listeners;
pub mod local_run;
pub mod locks;
pub mod logs;
pub mod machine;
pub mod messages;
pub mod migrations;
pub mod model_indexes;
#[cfg(test)]
mod native_agent_tests;
pub mod native_languages;
pub mod net;
pub mod nodes;
pub mod num;
pub mod oidc;
pub mod oldest;
pub mod payload;
pub mod product;
pub mod product_tour;
pub mod program;
pub mod project_files;
pub mod quiet;
pub mod recorder;
pub mod registries;
pub mod request;
pub mod response;
mod room;
pub mod rows;
pub mod s3;
pub mod saml;
pub mod sandbox_env;
pub mod sandbox_files;
pub mod sandbox_functions;
pub mod sandbox_permissions;
pub mod sandbox_resources;
pub mod saving;
pub mod security;
pub mod self_update;
pub mod server_ops;
pub mod servers;
pub mod signatures;
pub mod sites;
pub mod skills;
pub mod sorting;
pub mod ssr;
pub mod standalone;
pub mod startup;
pub(crate) mod stored_code;
pub mod supabase;
pub mod sys;
pub mod system;
pub mod test_cases;
#[cfg(test)]
pub(crate) mod testing;
pub mod throttle;
pub mod tools;
pub mod validation;
pub mod webauthn;
pub mod written;
pub mod ws;

/// How many runs of lean code this process made to their end (`lean`) : code run by the server itself, with QuickJS.
/// What a test of a whole server tells such a run by.
#[must_use]
pub fn lean_runs_done() -> u64 {
    lean::done()
}

/// What the runtime of the server calls each time it parks one of its threads : the engines of lean code that thread
/// keeps and nothing used for a while go, once a minute at most ([`am_jslib::lean::let_idle_engines_go`]), and after a
/// quiet minute what the allocator holds free for the thread goes back to the system ([`quiet::thread_parked`]).
pub fn thread_parked() {
    am_jslib::lean::let_idle_engines_go();
    quiet::thread_parked();
}
