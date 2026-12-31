//! The HTTP server of API Maker.
//!
//! [`Server`] owns the listening socket and the connections, on one port : the APIs, the encrypted channel of the
//! admin panel ([`secure`]) and the web sockets ([`ws`]); [`routes`] decides what answers a request; the other
//! modules are the pieces every answer is made of. [`panel`] serves the files of the admin panel on a port of their
//! own.
// The futures of a connection hold the whole of a request (its routes, its APIs) : the compiler proves they can move
// between threads deeper than its default limit, as in am-core.
#![recursion_limit = "256"]

pub mod api;
pub mod body;
pub mod boot;
pub mod compress;
pub mod cors;
pub mod envelope;
pub mod intake;
mod own_port;
pub mod panel;
pub mod public;
mod replays;
pub mod routes;
pub mod secure;
pub mod security_headers;
mod server;
pub mod supabase;
pub mod tcp_memory;
pub mod upload;
pub mod ws;

use std::sync::Arc;

use am_core::app::App;
use am_meta::MetaStore;
use am_settings::Settings;

pub use crate::server::{SHUTDOWN_GRACE, Server, open_files_limit, raise_open_files_limit};
pub use am_core::WORKER_STACK;

/// What every request handler works with. Shared by all connections.
#[derive(Debug)]
pub struct AppState {
    /// Settings of the process.
    pub settings: Arc<Settings>,
    /// API Maker's own data.
    pub meta: Arc<MetaStore>,
    /// What the APIs served by this process work with.
    pub core: Arc<App>,
    /// The encrypted channel of the admin panel.
    pub secure: secure::Channel,
    /// The web sockets which are open.
    pub ws: ws::Sessions,
    /// What the requests may take of the process while they arrive : memory, time, connections.
    pub intake: intake::Intake,
}

impl AppState {
    /// The state of a server with these settings, on this store.
    #[must_use]
    pub fn new(settings: Arc<Settings>, meta: Arc<MetaStore>) -> Self {
        let core = App::new(Arc::clone(&settings), Arc::clone(&meta));
        let secure = secure::Channel::new(&settings.am.pass_jwt);
        // The open files the process may have now : a server which starts raised them before ([`boot::serve`]).
        let intake = intake::Intake::of(&settings.am, open_files_limit());
        Self { settings, meta, core, secure, ws: ws::Sessions::default(), intake }
    }
}
