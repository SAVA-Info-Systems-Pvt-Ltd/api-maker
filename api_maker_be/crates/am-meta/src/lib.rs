//! API Maker's own data : users, instances, schemas, settings and hooks.
//!
//! The data lives in a MongoDB database, in the collections and with the documents the Node.js backend writes, so
//! both backends work on the same installation. [`MetaStore`] reads it, [`MetaCache`] keeps what was read, and
//! [`events`] keeps the caches of all processes of an installation in step.

pub mod cache;
pub mod events;
pub mod single_flight;
pub mod store;

pub use cache::{Cached, MetaCache};
pub use store::{Documents, Error, Is, MetaStore};
