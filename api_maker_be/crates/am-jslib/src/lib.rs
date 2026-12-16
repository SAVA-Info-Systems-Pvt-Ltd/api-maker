//! JavaScript run by QuickJS, in the process.
//!
//! Code of the accounts : their settings, which the server runs itself when they are saved ([`settings`]), and lean
//! code, which a request runs where it is answered ([`lean`]). The settings find what [`host`] gives them.
//!
//! The libraries the pages of the admin panel ask for (quicktype-core, postman-code-generators, the audit of packages)
//! are no part of the server : they run in the program `am_tools` (crate `am-tools`), which the server starts when a
//! page asks for one, and which ends when nothing asked for a while.

pub mod host;
pub mod lean;
mod memory;
pub mod settings;
