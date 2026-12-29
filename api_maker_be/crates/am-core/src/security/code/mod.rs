//! What the report reads in the code of an account itself : the hooks, which decide whose rows a request reaches, and
//! every other piece of code (custom APIs, schedulers, events, utility classes ...), which can leak data on its own.
//!
//! Hooks are read by the compiler's own tree ([`super::hook_analyzer`]) ; the rules which look for leaks in any piece
//! of code read the tokens of [`lexer`] through [`reader`].

mod apart;
pub mod exceptions;
mod flow;
pub mod hooks;
pub mod lexer;
pub mod library;
pub mod methods;
pub mod patch;
mod patterns;
pub mod place;
pub mod reader;
pub mod scanner;
mod uses;
