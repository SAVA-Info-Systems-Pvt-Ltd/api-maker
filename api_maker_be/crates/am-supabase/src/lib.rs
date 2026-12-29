//! What Supabase's clients speak, read and written without I/O.
//!
//! A Supabase project moves to API Maker by changing one import : the engine answers Supabase's own protocols, so every
//! Supabase SDK works against it unchanged. This crate holds the protocols themselves, and nothing which reaches a
//! database, a socket or a file : the requests of PostgREST read into a plan and the SQL PostgREST would run for it
//! ([`rest`]), the settings of a project folder ([`config`]), the `.env` files the Supabase CLI reads ([`env_file`]),
//! and the names PostgreSQL gives things ([`ident`]). `am-core` does the I/O (`crates/am-core/src/supabase/`).
//!
//! The target is what a real Supabase answers : the conformance suite of
//! `tools/supabase_to_api_maker_project` records it, and the tests of this crate are written from those answers.

pub mod config;
pub mod env_file;
pub mod go_template;
pub mod ident;
pub mod import;
pub mod rest;
pub mod surface;

/// The TOML of the settings, for what reads their tables.
pub use toml;
