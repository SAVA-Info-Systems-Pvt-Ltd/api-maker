//! Dynamic values of API Maker and the JavaScript semantics its APIs are defined by.
//!
//! API Maker's public behaviour was defined by a JavaScript implementation : how a query string value becomes a
//! number, how a number is printed in a response, in which order the keys of an object are listed. Clients and
//! stored data depend on those rules, so they are implemented here once, exactly, and used everywhere else in the
//! workspace.
//!
//! Values are [`bson::Bson`] : the superset of JSON which MongoDB stores, with ordered documents. [`json`] reads
//! and writes them as the text JavaScript would.

pub mod base64;
pub mod js;
pub mod json;
pub mod json5;
pub mod moment;
pub mod xml;
pub mod yaml;
pub mod yaml_parse;
