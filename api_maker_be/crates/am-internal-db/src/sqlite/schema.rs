//! The layout of an embedded store (format [`FORMAT`]) :
//!
//! ```sql
//! -- The store itself : its format, its database name, who made it, the version of its catalog, a move.
//! am_store_info        (key TEXT PRIMARY KEY, value)
//! -- The collections and their tables, the indexes and their specifications (as listIndexes gives them).
//! am_store_collections (name TEXT PRIMARY KEY, tbl TEXT UNIQUE, created_at INTEGER, options BLOB)
//! am_store_indexes     (collection TEXT, ix INTEGER, name TEXT, spec BLOB, is_unique INTEGER, multikey INTEGER,
//!                       state TEXT, PRIMARY KEY (collection, ix))
//! -- Per collection :
//! "<tbl>"     (seq INTEGER PRIMARY KEY AUTOINCREMENT, -- the order the documents came in
//!              id  BLOB NOT NULL UNIQUE,             -- the key bytes of _id
//!              doc BLOB NOT NULL,                    -- the BSON document, whole
//!              ver INTEGER NOT NULL)                 -- +1 at every write
//! "<tbl>$ix"  (ix INTEGER, key BLOB, seq INTEGER, PRIMARY KEY (ix, key, seq))  -- the keys of the indexes
//! "<tbl>$ux"  (ix INTEGER, key BLOB, seq INTEGER, PRIMARY KEY (ix, key))       -- of the unique ones
//! ```
//!
//! The keys of indexes are bytes which sort as MongoDB sorts (`am_docdb::keys`) : SQLite compares `BLOB`s with
//! `memcmp`. The `_id` index is the column `id` itself.

use std::collections::HashMap;
use std::sync::Arc;

use am_docdb::keys::IndexSpec;
use bson::{Document, doc};
use rusqlite::{Connection, OptionalExtension as _, params};
use sha2::Digest as _;

use crate::{Error, Result};

/// The layout this program writes and reads. A newer one is refused ; an older one is migrated forward.
pub const FORMAT: i64 = 1;

/// The first version of API Maker which reads each format, for the message of an older program.
pub(crate) fn version_of_format(format: i64) -> &'static str {
    match format {
        1 => "4.5.0",
        _ => "a newer release",
    }
}

/// What the store knows of a collection.
#[derive(Debug, Clone)]
pub(crate) struct CollectionInfo {
    /// The name of its table.
    pub table: String,
    /// Its indexes, `_id_` first (place 0, the column `id`).
    pub indexes: Vec<IndexInfo>,
}

/// An index.
#[derive(Debug, Clone)]
pub(crate) struct IndexInfo {
    /// Its place in the tables of keys.
    pub ix: i64,
    /// Its name.
    pub name: String,
    /// Its specification, read : with the specification as written (what listIndexes gives), [`IndexInfo::document`].
    pub spec: Arc<IndexSpec>,
    /// A document gave it more than one key, or a key from a list.
    pub multikey: bool,
}

impl IndexInfo {
    /// Its specification, as written (what listIndexes gives).
    pub(crate) fn document(&self) -> Document {
        self.spec.document()
    }

    /// Whether this is the index of `_id` (the column `id`).
    pub(crate) fn is_id(&self) -> bool {
        self.ix == 0
    }

    /// The table of its keys.
    pub(crate) fn table(&self, collection: &str) -> String {
        if self.spec.unique { format!("{collection}$ux") } else { format!("{collection}$ix") }
    }
}

/// The collections of the store, read at one version of the catalog.
#[derive(Debug, Clone, Default)]
pub(crate) struct Catalog {
    /// The version it was read at.
    pub version: i64,
    /// The collections by name.
    pub collections: HashMap<String, CollectionInfo>,
}

/// The specification of the index of `_id`.
pub(crate) fn id_index_spec() -> Document {
    doc! { "v": 2, "key": { "_id": 1 }, "name": "_id_" }
}

/// Makes the tables of the store and its first information, in a new file.
pub(crate) fn create(connection: &Connection, database: &str, made_by: &str) -> Result<()> {
    connection
        .execute_batch(
            "CREATE TABLE IF NOT EXISTS am_store_info (key TEXT PRIMARY KEY, value) WITHOUT ROWID;
             CREATE TABLE IF NOT EXISTS am_store_collections (name TEXT PRIMARY KEY, tbl TEXT NOT NULL UNIQUE, created_at INTEGER NOT NULL, options BLOB) WITHOUT ROWID;
             CREATE TABLE IF NOT EXISTS am_store_indexes (collection TEXT NOT NULL, ix INTEGER NOT NULL, name TEXT NOT NULL, spec BLOB NOT NULL, is_unique INTEGER NOT NULL, multikey INTEGER NOT NULL DEFAULT 0, state TEXT NOT NULL, PRIMARY KEY (collection, ix)) WITHOUT ROWID;",
        )
        .map_err(sql_error)?;
    let now = bson::DateTime::now().timestamp_millis();
    for (key, value) in [
        ("format", rusqlite::types::Value::Integer(FORMAT)),
        ("database", rusqlite::types::Value::Text(database.to_owned())),
        ("madeBy", rusqlite::types::Value::Text(made_by.to_owned())),
        ("createdAt", rusqlite::types::Value::Integer(now)),
        ("catalog", rusqlite::types::Value::Integer(1)),
    ] {
        connection
            .execute("INSERT OR IGNORE INTO am_store_info (key, value) VALUES (?1, ?2)", params![key, value])
            .map_err(sql_error)?;
    }
    Ok(())
}

/// A value of `am_store_info`.
pub(crate) fn info_value(connection: &Connection, key: &str) -> Result<Option<rusqlite::types::Value>> {
    connection
        .query_row("SELECT value FROM am_store_info WHERE key = ?1", [key], |row| row.get(0))
        .optional()
        .map_err(sql_error)
}

/// Sets a value of `am_store_info`.
pub(crate) fn set_info(connection: &Connection, key: &str, value: &rusqlite::types::Value) -> Result<()> {
    connection
        .execute("INSERT INTO am_store_info (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value", params![key, value])
        .map(|_| ())
        .map_err(sql_error)
}

/// The version of the catalog : it changes with every collection or index made or dropped.
pub(crate) fn catalog_version(connection: &Connection) -> Result<i64> {
    match info_value(connection, "catalog")? {
        Some(rusqlite::types::Value::Integer(version)) => Ok(version),
        _ => Ok(0),
    }
}

/// Moves the catalog to a new version : every connection reads it again.
pub(crate) fn bump_catalog(connection: &Connection) -> Result<()> {
    connection
        .execute("UPDATE am_store_info SET value = value + 1 WHERE key = 'catalog'", [])
        .map(|_| ())
        .map_err(sql_error)
}

/// Reads the catalog.
pub(crate) fn load_catalog(connection: &Connection) -> Result<Catalog> {
    let version = catalog_version(connection)?;
    let mut collections = HashMap::new();
    let mut statement = connection.prepare_cached("SELECT name, tbl FROM am_store_collections").map_err(sql_error)?;
    let rows =
        statement.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))).map_err(sql_error)?;
    for row in rows {
        let (name, table) = row.map_err(sql_error)?;
        collections.insert(name, CollectionInfo { table, indexes: Vec::new() });
    }
    let mut statement = connection
        .prepare_cached("SELECT collection, ix, name, spec, multikey FROM am_store_indexes ORDER BY collection, ix")
        .map_err(sql_error)?;
    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, Vec<u8>>(3)?,
                row.get::<_, i64>(4)?,
            ))
        })
        .map_err(sql_error)?;
    for row in rows {
        let (collection, ix, name, spec, multikey) = row.map_err(sql_error)?;
        let document = Document::from_reader(&mut spec.as_slice())
            .map_err(|error| Error::store(format!("a specification of an index : {error}")))?;
        let parsed = IndexSpec::parse(&document)?;
        if let Some(info) = collections.get_mut(&collection) {
            info.indexes.push(IndexInfo { ix, name, spec: Arc::new(parsed), multikey: multikey != 0 });
        }
    }
    Ok(Catalog { version, collections })
}

/// The name of the table of a collection : the name itself when it is a plain one, else a name made of its hash
/// (the catalog keeps the real name).
pub(crate) fn table_name(collection: &str) -> String {
    let plain = !collection.is_empty()
        && collection.len() <= 60
        && collection.chars().next().is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
        && collection.chars().all(|character| character.is_ascii_alphanumeric() || character == '_')
        && !collection.to_ascii_lowercase().starts_with("sqlite_")
        && !collection.starts_with("am_store_");
    if plain {
        return collection.to_owned();
    }
    let hash = sha2::Sha256::digest(collection.as_bytes());
    format!("c_{}", &hex::encode(hash)[..20])
}

/// Makes the tables of a new collection and its index of `_id`.
pub(crate) fn create_collection(connection: &Connection, collection: &str) -> Result<CollectionInfo> {
    let table = table_name(collection);
    connection
        .execute_batch(&format!(
            "CREATE TABLE \"{table}\" (seq INTEGER PRIMARY KEY AUTOINCREMENT, id BLOB NOT NULL UNIQUE, doc BLOB NOT NULL, ver INTEGER NOT NULL);
             CREATE TABLE \"{table}$ix\" (ix INTEGER NOT NULL, key BLOB NOT NULL, seq INTEGER NOT NULL, PRIMARY KEY (ix, key, seq)) WITHOUT ROWID;
             CREATE TABLE \"{table}$ux\" (ix INTEGER NOT NULL, key BLOB NOT NULL, seq INTEGER NOT NULL, PRIMARY KEY (ix, key)) WITHOUT ROWID;"
        ))
        .map_err(sql_error)?;
    let now = bson::DateTime::now().timestamp_millis();
    connection
        .execute(
            "INSERT INTO am_store_collections (name, tbl, created_at) VALUES (?1, ?2, ?3)",
            params![collection, table, now],
        )
        .map_err(sql_error)?;
    let spec = id_index_spec();
    let bytes = spec.to_vec().map_err(|error| Error::store(error.to_string()))?;
    connection
        .execute(
            "INSERT INTO am_store_indexes (collection, ix, name, spec, is_unique, multikey, state) VALUES (?1, 0, '_id_', ?2, 1, 0, 'ready')",
            params![collection, bytes],
        )
        .map_err(sql_error)?;
    bump_catalog(connection)?;
    Ok(CollectionInfo {
        table,
        indexes: vec![IndexInfo {
            ix: 0,
            name: "_id_".to_owned(),
            spec: Arc::new(IndexSpec::parse(&spec)?),
            multikey: false,
        }],
    })
}

/// Drops the tables of a collection.
pub(crate) fn drop_collection(connection: &Connection, collection: &str, table: &str) -> Result<()> {
    connection
        .execute_batch(&format!("DROP TABLE IF EXISTS \"{table}\"; DROP TABLE IF EXISTS \"{table}$ix\"; DROP TABLE IF EXISTS \"{table}$ux\";"))
        .map_err(sql_error)?;
    connection.execute("DELETE FROM am_store_collections WHERE name = ?1", [collection]).map_err(sql_error)?;
    connection.execute("DELETE FROM am_store_indexes WHERE collection = ?1", [collection]).map_err(sql_error)?;
    bump_catalog(connection)
}

/// An error of SQLite : a busy file is a conflict which passes (the work can be done again).
#[allow(clippy::needless_pass_by_value)] // Given to `map_err`.
pub(crate) fn sql_error(error: rusqlite::Error) -> Error {
    match &error {
        rusqlite::Error::SqliteFailure(failure, _)
            if matches!(failure.code, rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked) =>
        {
            Error::transient(format!("the file of the store is busy : {error}"))
        }
        rusqlite::Error::SqliteFailure(failure, _) if failure.code == rusqlite::ErrorCode::OperationInterrupted => {
            Error::deadline()
        }
        rusqlite::Error::SqliteFailure(failure, _) if failure.code == rusqlite::ErrorCode::DiskFull => {
            Error::store(format!("the disk of the store is full : {error}"))
        }
        _ => Error::store(format!("SQLite : {error}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_tables() {
        assert_eq!(table_name("am_users"), "am_users");
        assert_eq!(table_name("Users2"), "Users2");
        let odd = table_name("weird name.x");
        assert!(odd.starts_with("c_") && odd.len() == 22, "{odd}");
        assert_eq!(odd, table_name("weird name.x"), "always the same");
        assert_ne!(table_name("sqlite_master"), "sqlite_master");
        assert_ne!(table_name("am_store_info"), "am_store_info");
        assert!(table_name(&"x".repeat(100)).starts_with("c_"));
    }

    #[test]
    fn a_new_store_has_its_information_and_an_empty_catalog() {
        let connection = Connection::open_in_memory().expect("a connection");
        create(&connection, "api_maker", "4.5.0").expect("made");
        assert_eq!(info_value(&connection, "format").expect("read"), Some(rusqlite::types::Value::Integer(FORMAT)));
        assert_eq!(catalog_version(&connection).expect("read"), 1);
        let info = create_collection(&connection, "am_users").expect("a collection");
        assert_eq!(info.indexes.len(), 1);
        let catalog = load_catalog(&connection).expect("a catalog");
        assert_eq!(catalog.version, 2);
        assert_eq!(catalog.collections["am_users"].indexes[0].name, "_id_");
        drop_collection(&connection, "am_users", "am_users").expect("dropped");
        assert!(load_catalog(&connection).expect("a catalog").collections.is_empty());
        // Made twice : nothing changes.
        create(&connection, "other", "9.9.9").expect("made again");
        assert_eq!(
            info_value(&connection, "database").expect("read"),
            Some(rusqlite::types::Value::Text("api_maker".into()))
        );
    }
}
