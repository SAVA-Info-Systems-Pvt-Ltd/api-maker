//! The program `am_tools`, as this process asks it ([`tools`]).
//!
//! What a server needs only when code is saved or a page of the admin panel asks for it is no part of it : all of swc
//! (the compiler of TypeScript and its parser : the server reads no code), the declarations of TypeScript, quicktype,
//! postman-code-generators, the audit of packages and the encoders of images are the program `am_tools`, next to the
//! server (crates `am-tools`, `am-tools-client`). No request of an API waits for it : what a request runs was compiled
//! when it was saved, and whether it is lean was sealed into it then (`am_code::lean`). Only code compiled before
//! saves sealed it is asked of the program, once, the first time a request runs it ([`crate::lean`]).
//!
//! - A server finds the program where `--toolsProgram` or `AM_TOOLS_PROGRAM` says, else next to itself
//!   ([`am_tools_client::places`]), starts it the first time something is asked, and ends it once nothing was asked
//!   for 30 seconds, or 5 minutes once it loaded the compiler of TypeScript or a library (`AM_TOOLS_IDLE_SECONDS` sets
//!   both) : what its compilers and libraries took goes back to the system with its process.
//! - The agent of a sandbox has no program : what it would ask, it asks its server
//!   ([`crate::agent::TOOLS_ELSEWHERE`]).
//! - The tests of this crate, and the tests of the crates which start a whole server in their process (the feature
//!   `tools-in-process`), run the program on a thread of their own (`am_tools::serve`), through its frames.

use std::sync::{Arc, OnceLock};
use std::time::Duration;

use am_settings::Settings;
use am_tools_client::{Elsewhere, Options, Reach, Tools, Unavailable};

use crate::error::Thrown;

static TOOLS: OnceLock<Tools> = OnceLock::new();

/// The tools of this process : the ones it was given when its state was made, else the program next to it.
pub fn tools() -> &'static Tools {
    TOOLS.get_or_init(|| Tools::new(reach_of(None), options_of(None)))
}

/// The tools of a server with these settings : once, when the state of the process is made (a process with several
/// states, as the tests have, keeps the first).
pub(crate) fn of_server(settings: &Settings) {
    let tools = TOOLS.get_or_init(|| Tools::new(reach_of(Some(settings)), options_of(Some(settings))));
    // Said once, when the server starts : a server without the program saves no code.
    if let Reach::Program(places) = tools.reach()
        && !places.iter().any(|place| place.is_file())
    {
        let looked: Vec<String> = places.iter().map(|place| place.display().to_string()).collect();
        tracing::warn!(
            looked = looked.join(", "),
            "the program {} is not next to this server : code can not be saved, and the pages of the models, the \
             snippets and the images of the websites do not answer, until it is there",
            am_tools_client::PROGRAM
        );
    }
}

/// The tools of the agent of a sandbox : its server answers.
pub(crate) fn of_agent(server: Arc<dyn Elsewhere>) {
    // The tests run agents and servers in one process : they all keep the program on a thread of its own.
    if cfg!(any(test, feature = "tools-in-process")) {
        return;
    }
    let _ = TOOLS.get_or_init(|| Tools::new(Reach::Elsewhere(server), Options::default()));
}

/// What a variable says, in the settings or in the environment of the process.
fn said(settings: Option<&Settings>, name: &str) -> Option<String> {
    settings
        .and_then(|settings| settings.env.get(name).cloned())
        .or_else(|| std::env::var(name).ok())
        .filter(|value| !value.is_empty())
}

#[cfg(not(any(test, feature = "tools-in-process")))]
fn reach_of(settings: Option<&Settings>) -> Reach {
    let named = settings
        .and_then(|settings| settings.args.get_string("toolsProgram"))
        .filter(|path| !path.is_empty())
        .or_else(|| said(settings, "AM_TOOLS_PROGRAM"))
        .map(std::path::PathBuf::from);
    // Next to the program, or next to the library of the engine when an app loaded it (`crate::program`).
    Reach::Program(am_tools_client::places(named, crate::program::path().as_deref()))
}

#[cfg(any(test, feature = "tools-in-process"))]
fn reach_of(_: Option<&Settings>) -> Reach {
    Reach::Here(am_tools::serve)
}

fn options_of(settings: Option<&Settings>) -> Options {
    let mut options = Options::default();
    if let Some(seconds) = said(settings, "AM_TOOLS_IDLE_SECONDS").and_then(|seconds| seconds.parse::<f64>().ok())
        && seconds.is_finite()
        && seconds > 0.0
    {
        options.idle = Duration::from_secs_f64(seconds);
        options.idle_loaded = options.idle;
    }
    options
}

/// What a request is answered when the program could not answer : an error of the server, in words.
pub(crate) fn unavailable(what: &str, unavailable: &Unavailable) -> Thrown {
    Thrown::exception(format!("{what} : {unavailable}"))
}
