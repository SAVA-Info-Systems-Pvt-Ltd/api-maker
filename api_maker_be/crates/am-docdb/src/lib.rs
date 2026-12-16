//! MongoDB's rules on documents, with no I/O.
//!
//! API Maker keeps its own data (users, instances, schemas, settings, hooks, logs…) as MongoDB documents. A store
//! which is not MongoDB (the embedded store of `am-internal-db`, SQLite inside the process) answers the same
//! questions with this crate, so that every query of the engine gets MongoDB's answer whatever the store is :
//!
//! - [`order`] : MongoDB's order of values. The types first (null, numbers, strings, documents, lists, binaries, ids,
//!   booleans, dates…), then the values ; numbers compared across Int32, Int64, Double and Decimal128.
//! - [`path`] : the values a dotted path reaches in a document, lists walked as MongoDB walks them.
//! - [`filter`] : the query operators (`$eq` `$in` `$regex` `$elemMatch` `$expr`…), with MongoDB's rules for lists,
//!   missing fields and `null`.
//! - [`update`] : the update operators (`$set` `$inc` `$push` `$addToSet` `$pull`…), replacements and upserts.
//! - [`projection`] and [`sort`] : what a find gives back, and in which order.
//! - [`expr`] and [`pipeline`] : the expressions, stages and accumulators of an aggregation.
//! - [`keys`] : the bytes of the key of an index, which sort as bytes in MongoDB's order.
//! - [`plan`] : which index a query reads, and which ranges of its keys.
//!
//! What MongoDB runs and this crate does not is refused with a clear error ([`Error::Unsupported`]), never answered
//! another way. `tests/vectors.rs` holds every part to what a real MongoDB 8.0 answered to the same questions
//! (`tests/data/vectors.json`).

pub mod error;
pub mod expr;
pub mod filter;
pub mod keys;
pub mod number;
pub mod order;
pub mod path;
pub mod pipeline;
pub mod plan;
pub mod projection;
pub mod regex;
pub mod sort;
pub mod update;

pub use error::Error;
pub use filter::Filter;
pub use order::{compare, equal};
pub use pipeline::{Pipeline, Source};
pub use projection::Projection;
pub use sort::Sort;
pub use update::{Update, Upsert};

/// The result of every function of this crate.
pub type Result<T> = std::result::Result<T, Error>;

/// The largest document MongoDB keeps : 16 MB.
pub const MAX_DOCUMENT_SIZE: usize = 16 * 1024 * 1024;
