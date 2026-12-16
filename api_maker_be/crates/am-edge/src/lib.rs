//! What the HTTP server of API Maker shares with the files it serves.
//!
//! - [`handoff`] : the listening sockets kept across a restart, so the clients which come while the next program starts
//!   wait in the queue of the socket instead of being refused.
//! - [`sites::http_files`] : what sending files over HTTP takes (the kinds of files, ranges, conditions, paths).

pub mod handoff;
pub mod sites;
