//! The operations of an embedded store on one connection : what SQLite reads and writes, and what `am-docdb`
//! decides of each document.
//!
//! **The index narrows, the matcher decides** : SQL reads ranges of keys of an index (or the whole collection), the
//! filter decides for each document. So every answer is MongoDB's, even where an index is not exact.

use std::cell::RefCell;
use std::collections::HashSet;
use std::sync::Arc;
use std::time::Instant;

use am_docdb::expr::Variables;
use am_docdb::keys::{IndexSpec, bytes_of, encode, encode_descending};
use am_docdb::pipeline::Pipeline;
use am_docdb::plan::{self, Candidate};
use am_docdb::projection::{Kind as ProjectionKind, Projection};
use am_docdb::update::{Context, Modifications, Update, Upsert};
use am_docdb::{Filter, Sort};
use bson::oid::ObjectId;
use bson::{Bson, Document, doc};
use rusqlite::{Connection, ErrorCode, params};

use super::schema::{self, Catalog, CollectionInfo, IndexInfo, sql_error};
use crate::operation::{FindSpec, Modify, Operation, Reply, UpdateModifications};
use crate::{Error, ErrorKind, Result};

/// How many documents a batch of a cursor holds.
pub(crate) const BATCH: usize = 1_000;

/// The catalog the connections of a store share : the newest one a connection read of what is committed. A version of
/// the catalog names one content once it is committed (every change of the catalog moves it on, a transaction which
/// is undone leaves it), so every connection which reads that version takes this copy instead of a copy of its own :
/// some hundreds of kilobytes for each of the connections of a store (the specifications of its indexes, read).
pub(crate) type SharedCatalog = Arc<parking_lot::Mutex<Option<Arc<Catalog>>>>;

/// A connection, with what it read of the catalog.
pub(crate) struct Conn {
    pub sql: Connection,
    catalog: Option<Arc<Catalog>>,
    /// The catalog of the store, which its connections share.
    shared: SharedCatalog,
    /// A reader (`query_only`) : it reads only what is committed, in or out of its transactions of reading.
    reads_committed_only: bool,
    /// The name of the database, in the text of a duplicate key.
    pub database: String,
    /// The transaction which holds the connection (the writer), by the id of its lease.
    pub lease: Option<u64>,
}

impl Conn {
    pub(crate) fn new(sql: Connection, database: String, shared: SharedCatalog, reads_committed_only: bool) -> Self {
        Self { sql, catalog: None, shared, reads_committed_only, database, lease: None }
    }

    /// The catalog, read again when another connection (or this one) changed it.
    pub(crate) fn catalog(&mut self) -> Result<Arc<Catalog>> {
        let version = schema::catalog_version(&self.sql)?;
        // The copy of the store is the one of this version, taken before a copy of its own (the writer reads the
        // catalog in its transactions, where it keeps what it read to itself) : no transaction can see another content
        // under a version which was committed, and the version of a change not committed yet is never in the shared
        // copy (the writer holds the store until it commits, and only what is committed is shared).
        let shared = self.shared.lock().as_ref().filter(|shared| shared.version == version).map(Arc::clone);
        if let Some(shared) = shared {
            self.catalog = Some(Arc::clone(&shared));
            return Ok(shared);
        }
        if let Some(catalog) = &self.catalog
            && catalog.version == version
        {
            return Ok(Arc::clone(catalog));
        }
        let read = Arc::new(schema::load_catalog(&self.sql)?);
        let catalog = {
            let mut slot = self.shared.lock();
            let committed = self.reads_committed_only || self.sql.is_autocommit();
            match slot.as_ref() {
                // Another connection read the same version meanwhile : one copy.
                Some(kept) if kept.version == read.version => Arc::clone(kept),
                // What a reader reads is committed, and so is what the writer reads outside a transaction : shared
                // when it is newer than the copy of the store.
                kept if committed && kept.is_none_or(|kept| kept.version < read.version) => {
                    *slot = Some(Arc::clone(&read));
                    read
                }
                _ => read,
            }
        };
        self.catalog = Some(Arc::clone(&catalog));
        Ok(catalog)
    }

    /// Forgets the catalog : the next operation reads it again.
    pub(crate) fn forget_catalog(&mut self) {
        self.catalog = None;
    }
}

/// When a read gives up.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Deadline(Option<Instant>);

impl Deadline {
    pub(crate) fn after(duration: Option<std::time::Duration>) -> Self {
        Self(duration.map(|duration| Instant::now() + duration))
    }

    fn check(self) -> Result<()> {
        match self.0 {
            Some(at) if Instant::now() > at => Err(Error::deadline()),
            _ => Ok(()),
        }
    }
}

fn decode(bytes: &[u8]) -> Result<Document> {
    Document::from_reader(&mut &bytes[..])
        .map_err(|error| Error::store(format!("a document of the store can not be read : {error}")))
}

fn encode_document(document: &Document) -> Result<Vec<u8>> {
    document.to_vec().map_err(|error| Error::store(format!("a document can not be written : {error}")))
}

fn raw_of(document: &Document) -> Result<bson::RawDocumentBuf> {
    bson::RawDocumentBuf::try_from(document)
        .map_err(|error| Error::store(format!("a document can not be written : {error}")))
}

// ───────────────────────────────────────────── reads ─────────────────────────────────────────────

/// A document read, with its place in the order of the collection.
pub(crate) struct Selected {
    pub seq: i64,
    pub document: Document,
}

/// The documents of a collection a filter matches : in the order of the sort, else of the collection. `enough` :
/// how many are wanted (a read may stop there when the order allows it).
pub(crate) fn select(
    sql: &Connection,
    info: &CollectionInfo,
    filter: &Filter,
    sort: Option<&Sort>,
    enough: Option<usize>,
    deadline: Deadline,
) -> Result<Vec<Selected>> {
    let natural = sort.and_then(Sort::natural);
    let sort = sort.filter(|sort| !sort.is_empty());
    let candidates: Vec<Candidate<'_>> =
        info.indexes.iter().map(|index| Candidate { spec: &index.spec, multikey: index.multikey }).collect();
    let chosen = if natural.is_some() { None } else { plan::plan(filter, &candidates, sort) };
    let mut out = Vec::new();
    let mut rows = 0_usize;
    let mut keep = |seq: i64, bytes: Vec<u8>, out: &mut Vec<Selected>| -> Result<()> {
        rows += 1;
        if rows % 256 == 0 {
            deadline.check()?;
        }
        let document = decode(&bytes)?;
        if filter.matches(&document)? {
            out.push(Selected { seq, document });
        }
        Ok(())
    };
    match chosen {
        None => {
            let order = if natural == Some(false) { "DESC" } else { "ASC" };
            let early = sort.is_none();
            let mut statement = sql
                .prepare_cached(&format!("SELECT seq, doc FROM \"{}\" ORDER BY seq {order}", info.table))
                .map_err(sql_error)?;
            let mut found = statement.query([]).map_err(sql_error)?;
            while let Some(row) = found.next().map_err(sql_error)? {
                keep(row.get(0).map_err(sql_error)?, row.get(1).map_err(sql_error)?, &mut out)?;
                if early && enough.is_some_and(|enough| out.len() >= enough) {
                    break;
                }
            }
            if let Some(sort) = sort {
                sort_selected(&mut out, sort)?;
            }
        }
        Some(chosen) => {
            let index = &info.indexes[chosen.index];
            let sorted = sort.is_some() && chosen.sorted.is_some();
            let backward = chosen.sorted == Some(false) && sort.is_some();
            let direction = if backward { "DESC" } else { "ASC" };
            let mut seen: HashSet<i64> = HashSet::new();
            let ranges: Vec<_> =
                if backward { chosen.ranges.iter().rev().collect() } else { chosen.ranges.iter().collect() };
            'ranges: for range in ranges {
                let query = if index.is_id() {
                    format!(
                        "SELECT seq, doc FROM \"{}\" WHERE id >= ?1 AND id < ?2 ORDER BY id {direction}",
                        info.table
                    )
                } else {
                    format!(
                        "SELECT i.seq, d.doc FROM \"{}\" i JOIN \"{}\" d ON d.seq = i.seq WHERE i.ix = ?3 AND i.key >= ?1 AND i.key < ?2 ORDER BY i.key {direction}, i.seq {direction}",
                        index.table(&info.table),
                        info.table
                    )
                };
                let mut statement = sql.prepare_cached(&query).map_err(sql_error)?;
                let mut found = if index.is_id() {
                    statement.query(params![range.low, range.high]).map_err(sql_error)?
                } else {
                    statement.query(params![range.low, range.high, index.ix]).map_err(sql_error)?
                };
                while let Some(row) = found.next().map_err(sql_error)? {
                    let seq: i64 = row.get(0).map_err(sql_error)?;
                    if index.multikey && !seen.insert(seq) {
                        continue;
                    }
                    keep(seq, row.get(1).map_err(sql_error)?, &mut out)?;
                    if sorted && enough.is_some_and(|enough| out.len() >= enough) {
                        break 'ranges;
                    }
                }
            }
            if !sorted {
                // The order of the collection, whatever index was read ; then the sort, which keeps it for ties.
                out.sort_by_key(|selected| selected.seq);
                if let Some(sort) = sort {
                    sort_selected(&mut out, sort)?;
                }
            }
        }
    }
    Ok(out)
}

fn sort_selected(selected: &mut Vec<Selected>, sort: &Sort) -> Result<()> {
    let mut keyed = Vec::with_capacity(selected.len());
    for item in selected.drain(..) {
        keyed.push((sort.key_of(&item.document)?, item));
    }
    keyed.sort_by(|(left, _), (right, _)| sort.compare_keys(left, right));
    selected.extend(keyed.into_iter().map(|(_, item)| item));
    Ok(())
}

/// The documents of a find, from the start (`after` : the last place given by the batch before, for a plain read
/// of the whole collection in batches).
pub(crate) fn find(conn: &mut Conn, collection: &str, spec: &FindSpec) -> Result<Vec<Document>> {
    let catalog = conn.catalog()?;
    let filter = Filter::parse(&spec.filter)?;
    let sort = spec.sort.as_ref().map(Sort::parse).transpose()?;
    let projection =
        spec.projection.as_ref().map(|projection| Projection::parse(projection, ProjectionKind::Find)).transpose()?;
    let Some(info) = catalog.collections.get(collection) else { return Ok(Vec::new()) };
    let skip = usize::try_from(spec.skip.unwrap_or(0)).unwrap_or(usize::MAX);
    let limit =
        spec.limit.filter(|limit| *limit != 0).map(|limit| usize::try_from(limit.unsigned_abs()).unwrap_or(usize::MAX));
    let enough = limit.map(|limit| limit.saturating_add(skip));
    let selected = select(&conn.sql, info, &filter, sort.as_ref(), enough, Deadline::after(spec.max_time))?;
    let variables = Variables::at(bson::DateTime::now());
    let mut out = Vec::new();
    for item in selected.into_iter().skip(skip).take(limit.unwrap_or(usize::MAX)) {
        out.push(match &projection {
            Some(projection) => projection.apply(&item.document, &variables)?,
            None => item.document,
        });
    }
    Ok(out)
}

/// Whether a find reads the whole collection in its order, without a sort, a limit, a skip or a projection : such a
/// read goes in batches ([`scan_batch`]).
pub(crate) fn is_plain_scan(spec: &FindSpec) -> bool {
    spec.filter.is_empty()
        && spec.sort.is_none()
        && spec.skip.is_none()
        && spec.limit.is_none_or(|limit| limit == 0)
        && spec.projection.is_none()
}

/// One batch of the documents of a collection, after the place `after`, and the last place read.
pub(crate) fn scan_batch(conn: &mut Conn, collection: &str, after: i64) -> Result<(Vec<Document>, Option<i64>)> {
    let catalog = conn.catalog()?;
    let Some(info) = catalog.collections.get(collection) else { return Ok((Vec::new(), None)) };
    let mut statement = conn
        .sql
        .prepare_cached(&format!("SELECT seq, doc FROM \"{}\" WHERE seq > ?1 ORDER BY seq LIMIT ?2", info.table))
        .map_err(sql_error)?;
    let mut rows = statement.query(params![after, i64::try_from(BATCH).unwrap_or(1000)]).map_err(sql_error)?;
    let mut documents = Vec::new();
    let mut last = None;
    while let Some(row) = rows.next().map_err(sql_error)? {
        last = Some(row.get::<_, i64>(0).map_err(sql_error)?);
        documents.push(decode(&row.get::<_, Vec<u8>>(1).map_err(sql_error)?)?);
    }
    let next = if documents.len() == BATCH { last } else { None };
    Ok((documents, next))
}

fn count(
    conn: &mut Conn,
    collection: &str,
    filter: &Document,
    skip: Option<u64>,
    limit: Option<u64>,
    max_time: Option<std::time::Duration>,
) -> Result<u64> {
    let catalog = conn.catalog()?;
    let filter = Filter::parse(filter)?;
    let Some(info) = catalog.collections.get(collection) else { return Ok(0) };
    let skip = skip.unwrap_or(0);
    let limit = limit.filter(|limit| *limit != 0);
    if filter.is_everything() {
        let total: i64 = conn
            .sql
            .query_row(&format!("SELECT count(*) FROM \"{}\"", info.table), [], |row| row.get(0))
            .map_err(sql_error)?;
        let total = u64::try_from(total).unwrap_or(0).saturating_sub(skip);
        return Ok(limit.map_or(total, |limit| total.min(limit)));
    }
    let enough = limit.map(|limit| usize::try_from(limit.saturating_add(skip)).unwrap_or(usize::MAX));
    let found = u64::try_from(select(&conn.sql, info, &filter, None, enough, Deadline::after(max_time))?.len())
        .unwrap_or(u64::MAX);
    let found = found.saturating_sub(skip);
    Ok(limit.map_or(found, |limit| found.min(limit)))
}

fn distinct(conn: &mut Conn, collection: &str, field: &str, filter: &Document) -> Result<Vec<Bson>> {
    let catalog = conn.catalog()?;
    let filter = Filter::parse(filter)?;
    let Some(info) = catalog.collections.get(collection) else { return Ok(Vec::new()) };
    let parts: Vec<&str> = field.split('.').collect();
    let mut values: Vec<Bson> = Vec::new();
    for item in select(&conn.sql, info, &filter, None, None, Deadline(None))? {
        let mut reached = Vec::new();
        am_docdb::path::walk(&item.document, &parts, am_docdb::path::Leaf::Expand, &mut reached);
        let count = reached.len();
        for (at, value) in reached.into_iter().enumerate() {
            let Some(value) = value else { continue };
            // A list at the end of the path gives its elements, then itself : the list itself is no value.
            if matches!(value, Bson::Array(_)) && at + 1 == count && count > 1 {
                continue;
            }
            if matches!(value, Bson::Array(items) if items.is_empty()) {
                continue;
            }
            if !values.iter().any(|known| am_docdb::equal(known, value)) {
                values.push(value.clone());
            }
        }
    }
    values.sort_by(am_docdb::compare);
    Ok(values)
}

/// Where a pipeline finds the documents of the other collections : the same connection, the same snapshot.
struct ConnSource<'a> {
    conn: RefCell<&'a mut Conn>,
}

impl am_docdb::Source for ConnSource<'_> {
    fn find(&self, collection: &str, filter: &Document) -> am_docdb::Result<Vec<Document>> {
        let mut conn = self.conn.borrow_mut();
        let spec = FindSpec { filter: filter.clone(), ..FindSpec::default() };
        find(&mut conn, collection, &spec)
            .map_err(|error| am_docdb::Error::refused(error.code().unwrap_or(1), "InternalError", error.message()))
    }
}

fn aggregate(
    conn: &mut Conn,
    collection: &str,
    stages: &[Document],
    max_time: Option<std::time::Duration>,
) -> Result<Vec<Document>> {
    let pipeline = Pipeline::parse(stages)?;
    let deadline = Deadline::after(max_time);
    let catalog = conn.catalog()?;
    let input = match catalog.collections.get(collection) {
        None => Vec::new(),
        Some(info) => {
            let filter = match pipeline.leading_match() {
                Some(filter) => Filter::parse(filter)?,
                None => Filter::everything(),
            };
            select(&conn.sql, info, &filter, None, None, deadline)?.into_iter().map(|item| item.document).collect()
        }
    };
    let rest = if pipeline.leading_match().is_some() { pipeline.without_first() } else { pipeline };
    let source = ConnSource { conn: RefCell::new(conn) };
    let out = rest.run(input, &source, &Variables::at(bson::DateTime::now()))?;
    deadline.check()?;
    Ok(out)
}

// ───────────────────────────────────────────── writes ─────────────────────────────────────────────

/// The keys of a document for an index, each with its values (for the text of a duplicate key).
fn keys_with_values(spec: &IndexSpec, document: &Document) -> Result<Vec<(Vec<u8>, Vec<Bson>)>> {
    let values = spec.key_values_of(document)?;
    let mut out: Vec<(Vec<u8>, Vec<Bson>)> = Vec::with_capacity(values.len());
    for key_values in values {
        let mut key = Vec::with_capacity(32);
        for (value, (_, descending)) in key_values.iter().zip(&spec.fields) {
            if *descending {
                encode_descending(value, &mut key);
            } else {
                encode(value, &mut key);
            }
        }
        if !out.iter().any(|(known, _)| *known == key) {
            out.push((key, key_values));
        }
    }
    Ok(out)
}

/// MongoDB's text of a duplicate key.
fn duplicate_key(database: &str, collection: &str, index: &IndexInfo, values: &[Bson]) -> Error {
    let fields: Vec<String> = index
        .spec
        .fields
        .iter()
        .zip(values)
        .map(|((path, _), value)| format!("{path}: {}", am_docdb::order::shell(value)))
        .collect();
    Error::write(
        11000,
        format!(
            "E11000 duplicate key error collection: {database}.{collection} index: {} dup key: {{ {} }}",
            index.name,
            fields.join(", ")
        ),
    )
}

fn is_unique_violation(error: &rusqlite::Error) -> bool {
    matches!(error, rusqlite::Error::SqliteFailure(failure, _) if failure.code == ErrorCode::ConstraintViolation)
}

/// The collection, made at its first write.
fn ensure_collection(conn: &mut Conn, collection: &str) -> Result<CollectionInfo> {
    let catalog = conn.catalog()?;
    if let Some(info) = catalog.collections.get(collection) {
        return Ok(info.clone());
    }
    if collection.is_empty()
        || collection.starts_with("system.")
        || collection.contains('\0')
        || collection.contains('$')
    {
        return Err(Error::command(73, "InvalidNamespace", format!("Invalid collection name: {collection}")));
    }
    let info = schema::create_collection(&conn.sql, collection)?;
    conn.forget_catalog();
    Ok(info)
}

/// Adds the keys of a document to an index ; a unique index refuses a key another document has.
fn add_keys(
    conn: &mut Conn,
    collection: &str,
    info: &CollectionInfo,
    index: &IndexInfo,
    seq: i64,
    keys: &[(Vec<u8>, Vec<Bson>)],
) -> Result<()> {
    let table = index.table(&info.table);
    let statement = if index.spec.unique {
        format!("INSERT INTO \"{table}\" (ix, key, seq) VALUES (?1, ?2, ?3)")
    } else {
        format!("INSERT OR IGNORE INTO \"{table}\" (ix, key, seq) VALUES (?1, ?2, ?3)")
    };
    let mut prepared = conn.sql.prepare_cached(&statement).map_err(sql_error)?;
    for (key, values) in keys {
        if let Err(error) = prepared.execute(params![index.ix, key, seq]) {
            if is_unique_violation(&error) {
                return Err(duplicate_key(&conn.database, collection, index, values));
            }
            return Err(sql_error(error));
        }
    }
    drop(prepared);
    if keys.len() > 1 && !index.multikey {
        conn.sql
            .execute(
                "UPDATE am_store_indexes SET multikey = 1 WHERE collection = ?1 AND ix = ?2",
                params![collection, index.ix],
            )
            .map_err(sql_error)?;
        schema::bump_catalog(&conn.sql)?;
        conn.forget_catalog();
    }
    Ok(())
}

fn remove_keys(
    conn: &Conn,
    info: &CollectionInfo,
    index: &IndexInfo,
    seq: i64,
    keys: &[(Vec<u8>, Vec<Bson>)],
) -> Result<()> {
    let table = index.table(&info.table);
    let mut prepared = conn
        .sql
        .prepare_cached(&format!("DELETE FROM \"{table}\" WHERE ix = ?1 AND key = ?2 AND seq = ?3"))
        .map_err(sql_error)?;
    for (key, _) in keys {
        prepared.execute(params![index.ix, key, seq]).map_err(sql_error)?;
    }
    Ok(())
}

/// A document ready to be inserted : `_id` first (made when it has none), checked as MongoDB checks it.
fn prepared_for_insert(document: Document) -> Result<Document> {
    let id = match document.get("_id") {
        Some(Bson::Array(_)) => return Err(Error::write(53, "The '_id' value cannot be of type array")),
        Some(Bson::RegularExpression(_)) => return Err(Error::write(2, "can't use a regex for _id")),
        Some(Bson::Undefined) => return Err(Error::write(2, "can't use a undefined for _id")),
        Some(id) => id.clone(),
        None => Bson::ObjectId(ObjectId::new()),
    };
    if document.keys().next().is_some_and(|first| first == "_id") {
        return Ok(document);
    }
    let mut out = Document::new();
    out.insert("_id", id);
    for (name, value) in document {
        if name != "_id" {
            out.insert(name, value);
        }
    }
    Ok(out)
}

fn check_size(bytes: &[u8]) -> Result<()> {
    if bytes.len() > am_docdb::MAX_DOCUMENT_SIZE {
        return Err(Error::write(
            10334,
            format!("object to insert too large. size in bytes: {}, max size: 16777216", bytes.len()),
        ));
    }
    Ok(())
}

/// Inserts one document (in a savepoint of the caller) : its `_id`.
fn insert_one(conn: &mut Conn, collection: &str, document: Document) -> Result<Bson> {
    let document = prepared_for_insert(document)?;
    let id = document.get("_id").cloned().unwrap_or(Bson::Null);
    let bytes = encode_document(&document)?;
    check_size(&bytes)?;
    let info = ensure_collection(conn, collection)?;
    let id_key = bytes_of(&id);
    let inserted = conn
        .sql
        .prepare_cached(&format!("INSERT INTO \"{}\" (id, doc, ver) VALUES (?1, ?2, 1)", info.table))
        .map_err(sql_error)?
        .execute(params![id_key, bytes]);
    if let Err(error) = inserted {
        if is_unique_violation(&error) {
            return Err(duplicate_key(&conn.database, collection, &info.indexes[0], std::slice::from_ref(&id)));
        }
        return Err(sql_error(error));
    }
    let seq = conn.sql.last_insert_rowid();
    for index in info.indexes.iter().filter(|index| !index.is_id()) {
        let keys = keys_with_values(&index.spec, &document)?;
        add_keys(conn, collection, &info, index, seq, &keys)?;
    }
    Ok(id)
}

/// Runs work in a savepoint : what it wrote is undone when it fails.
fn in_savepoint<T>(conn: &mut Conn, work: impl FnOnce(&mut Conn) -> Result<T>) -> Result<T> {
    conn.sql.execute_batch("SAVEPOINT am_one").map_err(sql_error)?;
    match work(conn) {
        Ok(value) => {
            conn.sql.execute_batch("RELEASE am_one").map_err(sql_error)?;
            Ok(value)
        }
        Err(error) => {
            let _ = conn.sql.execute_batch("ROLLBACK TO am_one; RELEASE am_one");
            // A catalog changed in the savepoint is read again.
            conn.forget_catalog();
            Err(error)
        }
    }
}

fn insert(conn: &mut Conn, collection: &str, documents: Vec<Document>, ordered: bool) -> Result<Vec<Bson>> {
    let mut ids = Vec::with_capacity(documents.len());
    let mut errors: Vec<(usize, i32, String)> = Vec::new();
    let mut inserted: Vec<(usize, Bson)> = Vec::new();
    for (at, document) in documents.into_iter().enumerate() {
        match in_savepoint(conn, |conn| insert_one(conn, collection, document)) {
            Ok(id) => {
                inserted.push((at, id.clone()));
                ids.push(id);
            }
            Err(error) => {
                if matches!(error.kind(), ErrorKind::Store(_)) {
                    return Err(error);
                }
                errors.push((at, error.code().unwrap_or(1), error.message()));
                if ordered {
                    break;
                }
            }
        }
    }
    if errors.is_empty() {
        return Ok(ids);
    }
    Err(Error::new(ErrorKind::InsertMany { errors, inserted }, &[]))
}

/// Writes a changed document and moves its keys.
fn rewrite(
    conn: &mut Conn,
    collection: &str,
    info: &CollectionInfo,
    seq: i64,
    old: &Document,
    new: &Document,
) -> Result<()> {
    let bytes = encode_document(new)?;
    if bytes.len() > am_docdb::MAX_DOCUMENT_SIZE {
        return Err(Error::write(17419, "Resulting document after update is larger than 16777216"));
    }
    conn.sql
        .prepare_cached(&format!("UPDATE \"{}\" SET doc = ?2, ver = ver + 1 WHERE seq = ?1", info.table))
        .map_err(sql_error)?
        .execute(params![seq, bytes])
        .map_err(sql_error)?;
    for index in info.indexes.iter().filter(|index| !index.is_id()) {
        let before = keys_with_values(&index.spec, old)?;
        let after = keys_with_values(&index.spec, new)?;
        let gone: Vec<_> =
            before.iter().filter(|(key, _)| !after.iter().any(|(other, _)| other == key)).cloned().collect();
        let added: Vec<_> =
            after.iter().filter(|(key, _)| !before.iter().any(|(other, _)| other == key)).cloned().collect();
        remove_keys(conn, info, index, seq, &gone)?;
        add_keys(conn, collection, info, index, seq, &added)?;
    }
    Ok(())
}

fn delete_document(conn: &Conn, info: &CollectionInfo, seq: i64, document: &Document) -> Result<()> {
    for index in info.indexes.iter().filter(|index| !index.is_id()) {
        let keys = keys_with_values(&index.spec, document)?;
        remove_keys(conn, info, index, seq, &keys)?;
    }
    conn.sql
        .prepare_cached(&format!("DELETE FROM \"{}\" WHERE seq = ?1", info.table))
        .map_err(sql_error)?
        .execute([seq])
        .map_err(sql_error)?;
    Ok(())
}

fn parse_update(update: &UpdateModifications) -> Result<Update> {
    Ok(match update {
        UpdateModifications::Document(document) => Update::parse(&Modifications::Document(document.clone()))?,
        UpdateModifications::Pipeline(stages) => Update::parse(&Modifications::Pipeline(stages.clone()))?,
    })
}

/// Updates (or replaces) the documents a filter matches ; an upsert inserts one when none matches.
fn update(
    conn: &mut Conn,
    collection: &str,
    filter: &Document,
    update: &Update,
    multi: bool,
    upsert: bool,
) -> Result<Reply> {
    let parsed = Filter::parse(filter)?;
    let context = Context { now: bson::DateTime::now(), positional: None };
    let positional = update.positional_path();
    let catalog = conn.catalog()?;
    let matched = match catalog.collections.get(collection) {
        None => Vec::new(),
        Some(info) => select(&conn.sql, info, &parsed, None, if multi { None } else { Some(1) }, Deadline(None))?,
    };
    if matched.is_empty() {
        if !upsert {
            return Ok(Reply::Updated { matched: 0, modified: 0, upserted: None });
        }
        let document = Upsert::document(filter, update, &context, || Bson::ObjectId(ObjectId::new()))?;
        let id = in_savepoint(conn, |conn| insert_one(conn, collection, document))?;
        return Ok(Reply::Updated { matched: 0, modified: 0, upserted: Some(id) });
    }
    let mut modified = 0_u64;
    let matched_count = u64::try_from(matched.len()).unwrap_or(u64::MAX);
    for item in matched {
        let new = update.apply(
            &item.document,
            &context_for(&context, &parsed, positional.as_deref(), &item.document)?,
            false,
        )?;
        if am_docdb::update::unchanged(&item.document, &new) {
            continue;
        }
        let info = ensure_collection(conn, collection)?;
        in_savepoint(conn, |conn| rewrite(conn, collection, &info, item.seq, &item.document, &new))?;
        modified += 1;
    }
    Ok(Reply::Updated { matched: matched_count, modified, upserted: None })
}

/// The context of an update of one document : with the place the positional operator stands for (`list.$.field`),
/// the first element of the list the query matched by itself.
fn context_for(context: &Context, filter: &Filter, positional: Option<&str>, document: &Document) -> Result<Context> {
    let Some(list) = positional else { return Ok(context.clone()) };
    Ok(Context { positional: filter.positional_index(document, list)?, ..context.clone() })
}

fn delete(conn: &mut Conn, collection: &str, filter: &Document, multi: bool) -> Result<u64> {
    let parsed = Filter::parse(filter)?;
    let catalog = conn.catalog()?;
    let Some(info) = catalog.collections.get(collection) else { return Ok(0) };
    let matched = select(&conn.sql, info, &parsed, None, if multi { None } else { Some(1) }, Deadline(None))?;
    let count = u64::try_from(matched.len()).unwrap_or(u64::MAX);
    for item in matched {
        delete_document(conn, info, item.seq, &item.document)?;
    }
    Ok(count)
}

#[allow(clippy::too_many_arguments)]
fn find_and_modify(
    conn: &mut Conn,
    collection: &str,
    filter: &Document,
    modify: &Modify,
    sort: Option<&Document>,
    projection: Option<&Document>,
    upsert: bool,
    return_new: bool,
) -> Result<Option<Document>> {
    let parsed = Filter::parse(filter)?;
    let sort = sort.map(Sort::parse).transpose()?;
    let projection = projection.map(|projection| Projection::parse(projection, ProjectionKind::Find)).transpose()?;
    let change = match modify {
        Modify::Update(modifications) => Some(parse_update(modifications)?),
        Modify::Replace(replacement) => Some(Update::replacement(replacement)?),
        Modify::Delete => None,
    };
    let context = Context { now: bson::DateTime::now(), positional: None };
    let variables = Variables::at(context.now);
    let project = |document: Document| -> Result<Document> {
        Ok(match &projection {
            Some(projection) => projection.apply(&document, &variables)?,
            None => document,
        })
    };
    let catalog = conn.catalog()?;
    let found = match catalog.collections.get(collection) {
        None => None,
        Some(info) => select(&conn.sql, info, &parsed, sort.as_ref(), Some(1), Deadline(None))?.into_iter().next(),
    };
    let Some(found) = found else {
        let Some(change) = change.filter(|_| upsert) else { return Ok(None) };
        let document = Upsert::document(filter, &change, &context, || Bson::ObjectId(ObjectId::new()))?;
        let stored = prepared_for_insert(document)?;
        in_savepoint(conn, |conn| insert_one(conn, collection, stored.clone()))?;
        return if return_new { Ok(Some(project(stored)?)) } else { Ok(None) };
    };
    let info = ensure_collection(conn, collection)?;
    match change {
        None => {
            in_savepoint(conn, |conn| delete_document(conn, &info, found.seq, &found.document))?;
            Ok(Some(project(found.document)?))
        }
        Some(change) => {
            let context = context_for(&context, &parsed, change.positional_path().as_deref(), &found.document)?;
            let new = change.apply(&found.document, &context, false)?;
            if !am_docdb::update::unchanged(&found.document, &new) {
                in_savepoint(conn, |conn| rewrite(conn, collection, &info, found.seq, &found.document, &new))?;
            }
            Ok(Some(project(if return_new { new } else { found.document })?))
        }
    }
}

// ───────────────────────────────────────────── indexes and collections ─────────────────────────────────────────────

/// The specification of an index as the store keeps it, as MongoDB 8.0 does : `v` first, then `key` and `name`, then
/// the options as given ; `unique` and `sparse` are `true` or absent.
fn normalized_spec(spec: &Document, name: &str) -> Document {
    let mut out = doc! { "v": spec.get("v").cloned().unwrap_or(Bson::Int32(2)) };
    out.insert("key", spec.get("key").cloned().unwrap_or_else(|| Bson::Document(Document::new())));
    out.insert("name", name);
    for (field, value) in spec {
        match field.as_str() {
            "v" | "key" | "name" => {}
            "unique" | "sparse" => {
                if am_docdb::order::truthy(Some(value)) {
                    out.insert(field, true);
                }
            }
            _ => {
                out.insert(field, value.clone());
            }
        }
    }
    out
}

/// A specification as MongoDB writes it in its messages : `v`, then `unique`, then the rest, in the shell's format.
fn spec_text(spec: &Document) -> String {
    let mut out = Document::new();
    for first in ["v", "unique"] {
        if let Some(value) = spec.get(first) {
            out.insert(first, value.clone());
        }
    }
    for (field, value) in spec {
        if field != "v" && field != "unique" {
            out.insert(field, value.clone());
        }
    }
    am_docdb::order::shell(&Bson::Document(out))
}

/// What makes two indexes the same index for MongoDB : their keys, `unique`, `sparse` and the filter of a partial
/// index. Two indexes which differ there may live side by side, under two names.
fn same_identity(left: &IndexSpec, right: &IndexSpec) -> bool {
    left.fields == right.fields
        && left.unique == right.unique
        && left.sparse == right.sparse
        && left.partial_document == right.partial_document
}

/// The same index with the same options (the seconds of a TTL index).
fn same_everything(left: &IndexSpec, right: &IndexSpec) -> bool {
    same_identity(left, right) && left.expire_after_seconds == right.expire_after_seconds
}

/// Makes indexes, all or none, with MongoDB 8.0's rules : an index which is there already is no error ; a name or
/// an index taken otherwise is refused with MongoDB's code (85, 86) and text.
fn create_indexes(conn: &mut Conn, collection: &str, specs: &[Document]) -> Result<()> {
    // Every specification is read before anything is made.
    let mut parsed = Vec::with_capacity(specs.len());
    for spec in specs {
        let index = IndexSpec::parse(spec)?;
        let document = normalized_spec(spec, &index.name);
        parsed.push((index, document));
    }
    in_savepoint(conn, |conn| {
        ensure_collection(conn, collection)?;
        for (index, document) in parsed {
            let catalog = conn.catalog()?;
            let Some(current) = catalog.collections.get(collection).cloned() else {
                return Err(Error::store(format!("the collection {collection} vanished while its index was made")));
            };
            if let Some(existing) = current.indexes.iter().find(|existing| existing.name == index.name) {
                if same_everything(&existing.spec, &index) {
                    continue;
                }
                if same_identity(&existing.spec, &index) {
                    return Err(Error::command(
                        85,
                        "IndexOptionsConflict",
                        format!(
                            "An equivalent index already exists with the same name but different options. Requested index: {}, existing index: {}",
                            spec_text(&document),
                            spec_text(&existing.document())
                        ),
                    ));
                }
                return Err(Error::command(
                    86,
                    "IndexKeySpecsConflict",
                    format!(
                        "An existing index has the same name as the requested index. When index names are not specified, they are auto generated and can cause conflicts. Please refer to our documentation. Requested index: {}, existing index: {}",
                        spec_text(&document),
                        spec_text(&existing.document())
                    ),
                ));
            }
            if let Some(existing) = current.indexes.iter().find(|existing| same_identity(&existing.spec, &index)) {
                if same_everything(&existing.spec, &index) {
                    return Err(Error::command(
                        85,
                        "IndexOptionsConflict",
                        format!("Index already exists with a different name: {}", existing.name),
                    ));
                }
                return Err(Error::command(
                    85,
                    "IndexOptionsConflict",
                    format!(
                        "An equivalent index already exists with a different name and options. Requested index: {}, existing index: {}",
                        spec_text(&document),
                        spec_text(&existing.document())
                    ),
                ));
            }
            build_index(conn, collection, &current, index, &document)?;
        }
        Ok(())
    })
}

/// Makes an index and gives it the keys of the documents there already, a batch at a time.
fn build_index(
    conn: &mut Conn,
    collection: &str,
    current: &CollectionInfo,
    index: IndexSpec,
    document: &Document,
) -> Result<()> {
    let ix = current.indexes.iter().map(|existing| existing.ix).max().unwrap_or(0) + 1;
    let bytes = encode_document(document)?;
    conn.sql
        .execute(
            "INSERT INTO am_store_indexes (collection, ix, name, spec, is_unique, multikey, state) VALUES (?1, ?2, ?3, ?4, ?5, 0, 'building')",
            params![collection, ix, index.name, bytes, i64::from(index.unique)],
        )
        .map_err(sql_error)?;
    let made = IndexInfo {
        ix,
        name: index.name.clone(),
        spec: Arc::new(IndexSpec { spec: raw_of(document)?, ..index }),
        multikey: false,
    };
    let mut multikey = false;
    let mut after = 0_i64;
    loop {
        let rows: Vec<(i64, Vec<u8>)> = conn
            .sql
            .prepare_cached(&format!(
                "SELECT seq, doc FROM \"{}\" WHERE seq > ?1 ORDER BY seq LIMIT 1000",
                current.table
            ))
            .map_err(sql_error)?
            .query_map([after], |row| Ok((row.get(0)?, row.get(1)?)))
            .map_err(sql_error)?
            .collect::<std::result::Result<_, _>>()
            .map_err(sql_error)?;
        let Some((last, _)) = rows.last() else { break };
        after = *last;
        for (seq, bytes) in rows {
            let document = decode(&bytes)?;
            let keys = keys_with_values(&made.spec, &document)?;
            multikey |= keys.len() > 1;
            add_keys(conn, collection, current, &made, seq, &keys)?;
        }
    }
    conn.sql
        .execute(
            "UPDATE am_store_indexes SET state = 'ready', multikey = ?3 WHERE collection = ?1 AND ix = ?2",
            params![collection, ix, i64::from(multikey)],
        )
        .map_err(sql_error)?;
    schema::bump_catalog(&conn.sql)?;
    conn.forget_catalog();
    Ok(())
}

fn namespace_missing(database: &str, collection: &str) -> Error {
    Error::command(26, "NamespaceNotFound", format!("ns does not exist: {database}.{collection}"))
}

fn list_indexes(conn: &mut Conn, collection: &str) -> Result<Vec<Document>> {
    let catalog = conn.catalog()?;
    let Some(info) = catalog.collections.get(collection) else {
        return Err(namespace_missing(&conn.database, collection));
    };
    Ok(info.indexes.iter().map(IndexInfo::document).collect())
}

fn drop_index(conn: &mut Conn, collection: &str, name: Option<&str>) -> Result<()> {
    let catalog = conn.catalog()?;
    let Some(info) = catalog.collections.get(collection) else {
        return Err(Error::command(26, "NamespaceNotFound", format!("ns not found {}.{collection}", conn.database)));
    };
    let dropped: Vec<&IndexInfo> = match name {
        Some("_id_") => return Err(Error::command(72, "InvalidOptions", "cannot drop _id index")),
        Some(name) => match info.indexes.iter().find(|index| index.name == name) {
            Some(index) => vec![index],
            None => return Err(Error::command(27, "IndexNotFound", format!("index not found with name [{name}]"))),
        },
        None => info.indexes.iter().filter(|index| !index.is_id()).collect(),
    };
    for index in dropped {
        conn.sql
            .execute(&format!("DELETE FROM \"{}\" WHERE ix = ?1", index.table(&info.table)), [index.ix])
            .map_err(sql_error)?;
        conn.sql
            .execute("DELETE FROM am_store_indexes WHERE collection = ?1 AND ix = ?2", params![collection, index.ix])
            .map_err(sql_error)?;
    }
    schema::bump_catalog(&conn.sql)?;
    conn.forget_catalog();
    Ok(())
}

fn drop_collection(conn: &mut Conn, collection: &str) -> Result<()> {
    let catalog = conn.catalog()?;
    if let Some(info) = catalog.collections.get(collection) {
        schema::drop_collection(&conn.sql, collection, &info.table)?;
        conn.forget_catalog();
    }
    Ok(())
}

fn info(conn: &mut Conn) -> Result<Document> {
    let catalog = conn.catalog()?;
    let mut names: Vec<&String> = catalog.collections.keys().collect();
    names.sort();
    let mut collections = Vec::with_capacity(names.len());
    let (mut data_size, mut index_size, mut indexes) = (0_i64, 0_i64, 0_i64);
    for name in names {
        let info = &catalog.collections[name];
        let keys: i64 = conn
            .sql
            .query_row(
                &format!(
                    "SELECT (SELECT coalesce(sum(length(key) + 8), 0) FROM \"{0}$ix\") + (SELECT coalesce(sum(length(key) + 8), 0) FROM \"{0}$ux\") + (SELECT count(*) * 24 FROM \"{0}\")",
                    info.table
                ),
                [],
                |row| row.get(0),
            )
            .map_err(sql_error)?;
        index_size += keys;
        indexes += i64::try_from(info.indexes.len()).unwrap_or(0);
        let count: i64 = conn
            .sql
            .query_row(&format!("SELECT count(*) FROM \"{}\"", info.table), [], |row| row.get(0))
            .map_err(sql_error)?;
        let bytes: i64 = conn
            .sql
            .query_row(&format!("SELECT coalesce(sum(length(doc)), 0) FROM \"{}\"", info.table), [], |row| row.get(0))
            .map_err(sql_error)?;
        data_size += bytes;
        collections.push(Bson::Document(doc! {
            "name": name.as_str(), "count": count, "dataSize": bytes,
            "indexes": info.indexes.iter().map(|index| Bson::String(index.name.clone())).collect::<Vec<_>>(),
        }));
    }
    let page_count: i64 = conn.sql.query_row("PRAGMA page_count", [], |row| row.get(0)).map_err(sql_error)?;
    let page_size: i64 = conn.sql.query_row("PRAGMA page_size", [], |row| row.get(0)).map_err(sql_error)?;
    let format = match schema::info_value(&conn.sql, "format")? {
        Some(rusqlite::types::Value::Integer(format)) => format,
        _ => 0,
    };
    let made_by = match schema::info_value(&conn.sql, "madeBy")? {
        Some(rusqlite::types::Value::Text(made_by)) => made_by,
        _ => String::new(),
    };
    Ok(doc! {
        "kind": "embedded",
        "database": conn.database.as_str(),
        "format": format,
        "madeBy": made_by,
        "fileSize": page_count * page_size,
        "dataSize": data_size,
        "storageSize": page_count * page_size,
        "indexes": indexes,
        "indexSize": index_size,
        "collections": collections,
    })
}

// ───────────────────────────────────────────── dispatch ─────────────────────────────────────────────

/// Runs an operation which only reads.
pub(crate) fn read(conn: &mut Conn, operation: &Operation) -> Result<Reply> {
    Ok(match operation {
        Operation::Ping => {
            conn.sql.query_row("SELECT 1", [], |_| Ok(())).map_err(sql_error)?;
            Reply::Unit
        }
        Operation::Info => Reply::One(Some(info(conn)?)),
        Operation::ListCollections => {
            let catalog = conn.catalog()?;
            let mut names: Vec<String> = catalog.collections.keys().cloned().collect();
            names.sort();
            Reply::Names(names)
        }
        Operation::Find { collection, spec } => Reply::Documents(find(conn, collection, spec)?),
        Operation::Count { collection, filter, skip, limit, max_time } => {
            Reply::Count(count(conn, collection, filter, *skip, *limit, *max_time)?)
        }
        Operation::EstimatedCount { collection } => {
            Reply::Count(count(conn, collection, &Document::new(), None, None, None)?)
        }
        Operation::Distinct { collection, field, filter } => Reply::Values(distinct(conn, collection, field, filter)?),
        Operation::Aggregate { collection, pipeline, max_time } => {
            Reply::Documents(aggregate(conn, collection, pipeline, *max_time)?)
        }
        Operation::ListIndexes { collection } => Reply::Documents(list_indexes(conn, collection)?),
        other => {
            return Err(Error::store(format!(
                "an operation which writes was sent to a reading connection : {other:?}"
            )));
        }
    })
}

/// Runs an operation (reads too, in a transaction).
pub(crate) fn write(conn: &mut Conn, operation: &Operation) -> Result<Reply> {
    if !operation.writes() {
        return read(conn, operation);
    }
    // A pipeline of an aggregation which writes ($out, $merge) is refused by am-docdb before this.
    Ok(match operation {
        Operation::CreateCollection { collection } => {
            // A collection which is there already is no error (MongoDB 7.0 and later, with the same options).
            ensure_collection(conn, collection)?;
            Reply::Unit
        }
        Operation::DropCollection { collection } => {
            drop_collection(conn, collection)?;
            Reply::Unit
        }
        Operation::DropDatabase => {
            let catalog = conn.catalog()?;
            for (name, info) in &catalog.collections {
                schema::drop_collection(&conn.sql, name, &info.table)?;
            }
            conn.forget_catalog();
            Reply::Unit
        }
        Operation::Insert { collection, documents, ordered } => {
            Reply::Inserted(insert(conn, collection, documents.clone(), *ordered)?)
        }
        Operation::Update { collection, filter, update: modifications, multi, upsert } => {
            let parsed = parse_update(modifications)?;
            update(conn, collection, filter, &parsed, *multi, *upsert)?
        }
        Operation::Replace { collection, filter, replacement, upsert } => {
            let parsed = Update::replacement(replacement)?;
            update(conn, collection, filter, &parsed, false, *upsert)?
        }
        Operation::Delete { collection, filter, multi } => Reply::Deleted(delete(conn, collection, filter, *multi)?),
        Operation::FindAndModify { collection, filter, modify, sort, projection, upsert, return_new } => {
            Reply::One(find_and_modify(
                conn,
                collection,
                filter,
                modify,
                sort.as_ref(),
                projection.as_ref(),
                *upsert,
                *return_new,
            )?)
        }
        Operation::CreateIndexes { collection, indexes } => {
            create_indexes(conn, collection, indexes)?;
            Reply::Unit
        }
        Operation::DropIndex { collection, name } => {
            drop_index(conn, collection, name.as_deref())?;
            Reply::Unit
        }
        other => return Err(Error::store(format!("an operation the store does not know how to write : {other:?}"))),
    })
}

// ───────────────────────────────────────────── expiry (TTL) ─────────────────────────────────────────────

/// Deletes at most `most` documents whose date of a TTL index is past (MongoDB's TTL monitor) : how many.
pub(crate) fn expire(conn: &mut Conn, now: bson::DateTime, most: usize) -> Result<usize> {
    let catalog = conn.catalog()?;
    let mut deleted = 0_usize;
    for (collection, info) in &catalog.collections {
        for index in &info.indexes {
            let Some(seconds) = index.spec.expire_after_seconds else { continue };
            if index.spec.fields.len() != 1 || deleted >= most {
                continue;
            }
            let (path, descending) = &index.spec.fields[0];
            let cutoff =
                bson::DateTime::from_millis(now.timestamp_millis().saturating_sub(seconds.saturating_mul(1000)));
            let date_byte = am_docdb::keys::type_byte(&Bson::DateTime(cutoff));
            let mut cutoff_key = Vec::new();
            let (low, high) = if *descending {
                encode_descending(&Bson::DateTime(cutoff), &mut cutoff_key);
                (cutoff_key, vec![!date_byte + 1])
            } else {
                encode(&Bson::DateTime(cutoff), &mut cutoff_key);
                cutoff_key.push(0xFF);
                (vec![date_byte], cutoff_key)
            };
            let query = format!(
                "SELECT DISTINCT i.seq, d.doc FROM \"{}\" i JOIN \"{}\" d ON d.seq = i.seq WHERE i.ix = ?1 AND i.key >= ?2 AND i.key < ?3 LIMIT ?4",
                index.table(&info.table),
                info.table
            );
            let rows: Vec<(i64, Vec<u8>)> = conn
                .sql
                .prepare_cached(&query)
                .map_err(sql_error)?
                .query_map(params![index.ix, low, high, i64::try_from(most - deleted).unwrap_or(1000)], |row| {
                    Ok((row.get(0)?, row.get(1)?))
                })
                .map_err(sql_error)?
                .collect::<std::result::Result<_, _>>()
                .map_err(sql_error)?;
            let past = Filter::parse(&doc! { path.as_str(): { "$lte": cutoff } })?;
            for (seq, bytes) in rows {
                let document = decode(&bytes)?;
                if past.matches(&document)? {
                    delete_document(conn, info, seq, &document)?;
                    deleted += 1;
                }
            }
            tracing::debug!(collection, index = index.name, deleted, "expired documents removed");
        }
    }
    Ok(deleted)
}

/// What `store check` counts and finds wrong in the documents and the keys of their indexes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Checked {
    /// The collections.
    pub collections: usize,
    /// The documents read.
    pub documents: u64,
    /// The keys of indexes read.
    pub keys: u64,
    /// What is wrong : nothing when the store is sound.
    pub problems: Vec<String>,
}

/// Checks every document against its `_id` and every key of an index against the documents : each document has
/// exactly the keys `am-docdb` gives it, no key belongs to no document.
pub(crate) fn check(conn: &mut Conn) -> Result<Checked> {
    let catalog = conn.catalog()?;
    let mut checked = Checked { collections: catalog.collections.len(), ..Checked::default() };
    let mut names: Vec<&String> = catalog.collections.keys().collect();
    names.sort();
    for name in names {
        let info = &catalog.collections[name];
        let indexes: Vec<&IndexInfo> = info.indexes.iter().filter(|index| !index.is_id()).collect();
        let mut expected = vec![0_u64; indexes.len()];
        let mut present = vec![0_u64; indexes.len()];
        let mut statement = conn
            .sql
            .prepare(&format!("SELECT seq, id, doc FROM \"{}\" ORDER BY seq", info.table))
            .map_err(sql_error)?;
        let mut rows = statement.query([]).map_err(sql_error)?;
        while let Some(row) = rows.next().map_err(sql_error)? {
            checked.documents += 1;
            let seq: i64 = row.get(0).map_err(sql_error)?;
            let id: Vec<u8> = row.get(1).map_err(sql_error)?;
            let document = match decode(&row.get::<_, Vec<u8>>(2).map_err(sql_error)?) {
                Ok(document) => document,
                Err(error) => {
                    checked.problems.push(format!("{name} : the document {seq} can not be read : {error}"));
                    continue;
                }
            };
            match document.get("_id") {
                Some(value) if bytes_of(value) == id => {}
                Some(value) => checked
                    .problems
                    .push(format!("{name} : the document {seq} is kept under another _id than its own ({value})")),
                None => checked.problems.push(format!("{name} : the document {seq} has no _id")),
            }
            for (at, index) in indexes.iter().enumerate() {
                let keys = match keys_with_values(&index.spec, &document) {
                    Ok(keys) => keys,
                    Err(error) => {
                        checked.problems.push(format!(
                            "{name} : the keys of the document {seq} for the index {} : {error}",
                            index.name
                        ));
                        continue;
                    }
                };
                if keys.len() > 1 && !index.multikey {
                    checked.problems.push(format!(
                        "{name} : the index {} is not marked multikey, and the document {seq} gives it {} keys",
                        index.name,
                        keys.len()
                    ));
                }
                expected[at] += u64::try_from(keys.len()).unwrap_or(0);
                let mut found = conn
                    .sql
                    .prepare_cached(&format!(
                        "SELECT count(*) FROM \"{}\" WHERE ix = ?1 AND key = ?2 AND seq = ?3",
                        index.table(&info.table)
                    ))
                    .map_err(sql_error)?;
                for (key, values) in &keys {
                    let count: i64 =
                        found.query_row(params![index.ix, key, seq], |row| row.get(0)).map_err(sql_error)?;
                    if count == 1 {
                        present[at] += 1;
                    } else {
                        checked.problems.push(format!(
                            "{name} : the index {} misses the key {values:?} of the document {seq}",
                            index.name
                        ));
                    }
                }
            }
        }
        for (at, index) in indexes.iter().enumerate() {
            let stored: i64 = conn
                .sql
                .query_row(
                    &format!("SELECT count(*) FROM \"{}\" WHERE ix = ?1", index.table(&info.table)),
                    [index.ix],
                    |row| row.get(0),
                )
                .map_err(sql_error)?;
            let stored = u64::try_from(stored).unwrap_or(0);
            checked.keys += stored;
            if stored > present[at] {
                checked.problems.push(format!(
                    "{name} : the index {} has {} keys of no document",
                    index.name,
                    stored - present[at]
                ));
            }
        }
    }
    Ok(checked)
}
