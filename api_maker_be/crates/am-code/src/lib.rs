//! What the server is told of code without reading it.
//!
//! The server reads no code : the parser of swc, as all of swc, is a part of the program `am_tools` (crates `am-parse`,
//! `am-tsc`), which reads code when it is saved, or when a page of the admin panel asks for it. What it finds is data,
//! which crosses from the program to the server as JSON, and the rules the server applies with it are here :
//!
//! - [`lean`] : whether compiled code needs nothing but what it is handed, and runs in the server itself. The program
//!   seals it into the JavaScript it compiles ([`lean::seal`]) : a request reads it in the code ([`lean::unseal`]).
//! - [`hooks`] : what a pre-hook does with the request, for the security report.
//! - [`schema`] : what a table says of its columns, and the code of a schema which says the same.
//! - [`ssr`] : the rules of HTML the compiled pages of the SSR websites and the server which sends them share, and what
//!   a compiled file says of itself ([`ssr::Facts`]).

pub mod hooks;
pub mod lean;
pub mod schema;
pub mod ssr;
