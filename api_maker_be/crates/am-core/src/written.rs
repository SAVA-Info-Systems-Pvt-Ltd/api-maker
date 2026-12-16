//! What a statement which writes gave.

use bson::Bson;

/// The part of the answer of a driver the backend uses after a statement which writes rows.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Written {
    /// The rows the statement gave back (`RETURNING`, or a `SELECT` which follows it).
    pub rows: Vec<Bson>,
    /// How many rows it wrote (`affectedRows`, `rowCount`, `rowsAffected`).
    pub affected: u64,
    /// How many rows it really changed, where the database says so (`changedRows` of MySQL).
    pub changed: u64,
    /// The id the database gave the first row it inserted (`insertId` of MySQL). 0 without one.
    pub insert_id: u64,
    /// What else the server said about the statement, where the driver of the Node.js backend hands it on
    /// (MySQL : `info`, `serverStatus`, `warningStatus`).
    pub said: Option<Said>,
}

/// What a MySQL server says about a statement which gives no rows, next to its counts.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Said {
    /// Its words : `Rows matched: 1  Changed: 1  Warnings: 0`, or nothing.
    pub info: String,
    /// The status of the server.
    pub status: u16,
    /// How many warnings the statement left.
    pub warnings: u16,
}
