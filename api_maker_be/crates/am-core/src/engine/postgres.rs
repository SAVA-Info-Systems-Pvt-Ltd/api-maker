//! The PostgreSQL servers of the instances.
//!
//! The driver of the Node.js backend (`pg`) sends a statement with values through the extended protocol, each
//! value as a text of no declared type, and reads the rows as texts. A general driver for Rust sends and reads
//! binary values with declared types, which changes what the server makes of a value and what a column looks
//! like in an answer. So the few messages needed are written here, on `postgres-protocol` : the server sees the
//! same conversation as with the Node.js backend.
//!
//! A statement with values is one statement : the extended protocol takes no more. A statement without values
//! goes through the simple protocol, as `pg` sends it.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use bson::{Bson, Document, doc};
use bytes::BytesMut;
use fallible_iterator::FallibleIterator as _;
use parking_lot::Mutex;
use postgres_protocol::IsNull;
use postgres_protocol::authentication::md5_hash;
use postgres_protocol::authentication::sasl::{ChannelBinding, SCRAM_SHA_256, ScramSha256};
use postgres_protocol::message::backend::{DataRowBody, ErrorFields, Message, RowDescriptionBody};
use postgres_protocol::message::frontend;
use tokio::io::{AsyncRead, AsyncReadExt as _, AsyncWrite, AsyncWriteExt as _};
use tokio::runtime::Handle;
use tokio::sync::{Semaphore, SemaphorePermit};

use am_sql::{Built, Dialect};
use am_value::js::date::{local_to_utc, utc_to_local};
use am_value::js::value::{as_number, is_truthy, to_text};
use am_value::json::raw::Form;
use futures_util::future::BoxFuture;

use super::catalog::{self, Catalog, SqlField};
use super::columns;
use super::held::{self, Held, Inside, Keeps, OwnPlace, PlaceOf};
use super::index_condition::{Values, quoted_text};
use super::indexes::{self, Index, Wanted};
use super::mongo::encode_password;
use super::pg_functions::{self, Functions, Leaves};
use super::pg_settings::{ASKS, GIVES, Left, TAKES_BACK};
use super::pg_statements::{Stale, Statements, Way};
use super::pg_things::{self, TAKE_OFF};
use super::pg_tls::{Refused, Stream, Tls};
use super::places::{Place, Places, PlacesOf};
use super::script;
use super::sql::{self, FoundBy, Insert, Made, SqlDriver, Write, error_as_it_is};
use super::things::{self, CONTEXT, Carried, Cleaned, Found, Kept, KeptOf, Lends, STATEMENTS};
use super::{Engine, Family, Kind, Store, connection_string, max_connections, schema_and_table};
use crate::app::App;
use crate::error::{Exception, Outcome, ResponseError, Thrown};
use crate::instance::schema;
use crate::instance::statements::has_word;
use crate::links::sql::{ends_its_own, only_opens};
use crate::request::{AmData, Sender};
use crate::rows::{self, Arriving, Bunch, Bunches, Feed, Turn};
use crate::written::Written;

/// The schema a table is in when its name gives none.
const DEFAULT_SCHEMA: &str = "public";

/// What is known of PostgreSQL without its driver.
pub const KIND: Kind = Kind {
    name: "POSTGRE_SQL_DB",
    family: Family::Sql,
    default_schema: Some(DEFAULT_SCHEMA),
    longest_index_name: 63,
    tells_table_changes: false,
};

/// The columns of a table.
const COLUMNS: &str = "select * from information_schema.columns where table_schema = $1 and table_name = $2                        order by ordinal_position;";

/// The keys the columns of a table are part of.
const KEYS: &str = "SELECT kcu.*, tco.constraint_type, tco.is_deferrable, tco.initially_deferred, tco.enforced                     FROM information_schema.key_column_usage AS kcu                     LEFT JOIN information_schema.table_constraints tco                     ON kcu.CONSTRAINT_SCHEMA = tco.CONSTRAINT_SCHEMA AND kcu.CONSTRAINT_NAME = tco.CONSTRAINT_NAME                     WHERE kcu.CONSTRAINT_SCHEMA = $1 AND kcu.TABLE_NAME = $2;";

/// The keys of a table which refer to another table, with the column each of their columns refers to (the one at the
/// same place in the key it refers to) and the schema of that table : asked with the schema and the table.
const REFERENCES: &str = "select kcu.table_name as foreign_table, rel_kcu.table_name as primary_table,                           kcu.column_name as fk_column, rel_kcu.column_name as pk_column, kcu.constraint_name,                           rel_kcu.table_schema as primary_schema                           from information_schema.table_constraints tco                           join information_schema.key_column_usage kcu                           on tco.constraint_schema = kcu.constraint_schema                           and tco.constraint_name = kcu.constraint_name                           join information_schema.referential_constraints rco                           on tco.constraint_schema = rco.constraint_schema                           and tco.constraint_name = rco.constraint_name                           join information_schema.key_column_usage rel_kcu                           on rco.unique_constraint_schema = rel_kcu.constraint_schema                           and rco.unique_constraint_name = rel_kcu.constraint_name                           and kcu.position_in_unique_constraint = rel_kcu.ordinal_position                           where tco.constraint_type = 'FOREIGN KEY'                           and kcu.table_schema = $1 and kcu.table_name = $2                           order by kcu.table_schema, kcu.table_name, kcu.ordinal_position;";

/// The columns of a table which hold JSON values.
const COLUMNS_TO_KNOW: &str = "select column_name, data_type from information_schema.columns where table_schema = $1 and table_name = $2 and data_type in ('json', 'jsonb', 'smallint', 'integer', 'bigint', 'timestamp without time zone', 'timestamp with time zone');";

/// PostgreSQL.
#[derive(Debug, Default)]
pub struct PostgreSql {
    pools: Pools,
    /// What the catalogs said of the columns which hold JSON values, whole numbers and dates, by table.
    columns: columns::Remembered,
}

impl PostgreSql {
    /// `unused` : how long a connection which nothing uses stays open ([`Engine::sweep`]).
    #[must_use]
    pub fn new(unused: Duration) -> Self {
        Self { pools: Pools::new(unused), columns: columns::Remembered::default() }
    }

    async fn pool(&self, app: &App, am: &AmData) -> Outcome<Arc<Pool>> {
        self.pools.get(&connection_string(app, am).await?, am.common.base_param("dbUser"), max_connections(am))
    }

    /// The columns of the table of a request which hold JSON values, as its catalog says, kept for a while
    /// ([`columns::Remembered`]). The other values take their forms from the types of the parameters of their
    /// statements ([`rows_of_values`]).
    async fn columns_of(&self, app: &App, am: &AmData) -> Outcome<Arc<columns::Columns>> {
        let (database, name) = (am.common.base_param("dbUser"), am.common.base_param("collection"));
        let ask = || async {
            let (schema, table) = schema_and_table(name, DEFAULT_SCHEMA)?;
            let pool = self.pool(app, am).await?;
            let named = [Some(schema), Some(table)];
            let found = objects(rows_for(&pool, am, COLUMNS_TO_KNOW, &named, true).await?, local_to_utc)?;
            let holds = |row: &Bson| match catalog::text(row, "data_type") {
                "smallint" => columns::Holds::Whole(16),
                "integer" => columns::Holds::Whole(32),
                "bigint" => columns::Holds::Whole(64),
                kind if kind.starts_with("timestamp") => columns::Holds::Moment,
                _ => columns::Holds::Json,
            };
            Ok(found.iter().map(|row| (catalog::text(row, "column_name").to_owned(), holds(row))).collect())
        };
        // (In a transaction of its own a request can have changed the table, for nobody else yet.)
        if held::anybody() && self.is_in_a_transaction(app, am, database).await {
            return ask().await.map(Arc::new);
        }
        self.columns.of(columns::key_of(&connection_string(app, am).await?, database, name), ask).await
    }
}

impl Engine for PostgreSql {
    fn name(&self) -> &'static str {
        KIND.name
    }

    fn store(&self) -> Store<'_> {
        Store::Sql(self)
    }

    fn default_schema(&self) -> Option<&'static str> {
        KIND.default_schema
    }

    fn catalog(&self) -> &dyn Catalog {
        self
    }

    fn connections_stay(&self) -> bool {
        true
    }

    fn settings_tell_the_rows(&self) -> bool {
        true
    }

    fn is_in_a_transaction<'a>(&'a self, app: &'a App, am: &'a AmData, database: &'a str) -> BoxFuture<'a, bool> {
        Box::pin(async move {
            let Some(sender) = am.common.sender() else { return false };
            let Ok(text) = connection_string(app, am).await else { return false };
            let pool = self.pools.get(&text, database, max_connections(am));
            pool.is_ok_and(|pool| pool.held.has(&pool, sender))
        })
    }

    fn request_is_over(&self, request: u64) {
        self.pools.held.over(request);
        self.pools.kept.over(request);
    }

    fn request_can_be_over(&self, request: u64) -> bool {
        let is_open = self.pools.held.can_be_over(request);
        self.pools.kept.can_be_over(request) || is_open
    }

    fn run_plain<'a>(
        &'a self,
        app: &'a App,
        am: &'a AmData,
        database: &'a str,
        query: &'a Bson,
    ) -> BoxFuture<'a, Outcome<Bson>> {
        Box::pin(async move {
            // What is no statement is refused before anything is sent, in the words of `pg`.
            let (sql, values) = plain_statement(query)?;
            // A connection is one to a database : the one the caller names.
            let pool = self.pools.get(&connection_string(app, am).await?, database, max_connections(am))?;
            // As the role of the caller, like every API of an instance with row level security.
            let caller = Caller::of(am);
            let inside = Inside { sender: am.common.internals.sender, ..Inside::of(am) };
            let found = rows_of_a_text(pool, inside, caller.as_ref(), (sql, values), reads_only(query)).await?;
            Ok(Bson::Array(objects(found, local_to_utc)?))
        })
    }

    fn writes(&self, query: &Bson) -> bool {
        !reads_only(query)
    }

    fn try_connection<'a>(&'a self, app: &'a App, am: &'a AmData) -> BoxFuture<'a, Outcome<()>> {
        Box::pin(async move {
            let mut target = Target::parse(&connection_string(app, am).await?)?;
            // Without a database `pg` asks for the one of the user.
            if target.database.is_empty() {
                target.database.clone_from(&target.user);
            }
            Connection::connect(&target).await.map_err(exception)?.close();
            Ok(())
        })
    }

    fn retire(&self) {
        self.pools.retire();
    }

    fn sweep(&self, unused: Duration) {
        self.pools.sweep(unused);
    }

    fn error_of(&self, _am: &AmData, exception: &Exception) -> Option<ResponseError> {
        Some(error_as_it_is(exception))
    }
}

/// The fields of the indexes of a table, in the order of the indexes and of their fields, with whether the database
/// uses each index (`indisvalid` : an index a concurrent build left half made is not used). A partitioned table (`p`)
/// has its indexes too : they were not listed, and an index made on one was asked for again.
const INDEX_FIELDS: &str = "SELECT t.relname as table_name, i.relname as index_name, a.attname as column_name, \
                            ix.indisunique as is_unique, ix.indisvalid as is_valid, \
                            ix.indpred IS NOT NULL as is_partial, \
                            1 + array_position(ix.indkey, a.attnum) as column_position, \
                            CASE WHEN (ix.indoption[array_position(ix.indkey, a.attnum)]) = 1 THEN 'DESC' \
                            ELSE 'ASC' END AS sort_order \
                            FROM pg_class t, pg_class i, pg_index ix, pg_attribute a \
                            WHERE t.oid = ix.indrelid and i.oid = ix.indexrelid and a.attrelid = t.oid \
                            and a.attnum = ANY(ix.indkey) and t.relkind IN ('r', 'p') \
                            and t.relnamespace = (select oid from pg_namespace where nspname = $1) \
                            and t.relname = $2 ORDER BY table_name, index_name, column_position;";

/// How each index of the database is kept, the indexes of partitioned tables (`I`) with them.
const INDEX_METHODS: &str = "SELECT c.relname AS index_name, am.amname AS index_type FROM pg_class c \
                             JOIN pg_index i ON c.oid = i.indexrelid JOIN pg_am am ON c.relam = am.oid \
                             WHERE c.relkind IN ('i', 'I')";

/// The ways an index is kept (`EIndexTypePostgreSQL`).
const INDEX_KINDS: [&str; 6] = ["btree", "hash", "gist", "gin", "spgist", "brin"];

/// Where the rows without a value stand in an index (`EIndexNullOrderPostgreSQL`).
const NULL_ORDERS: [&str; 2] = ["NULLS LAST", "NULLS FIRST"];

/// What the catalog estimates of a table : asked with its schema and its name. `reltuples` is the estimate of the
/// last `ANALYZE` : -1 (PostgreSQL 14+) or 0 (older) without one.
const STATS: &str = "SELECT CASE WHEN c.reltuples < 0 THEN NULL ELSE c.reltuples::bigint END AS row_count, \
                     pg_table_size(c.oid) AS data_bytes, pg_indexes_size(c.oid) AS index_bytes, \
                     (SELECT COUNT(*) FROM pg_index i WHERE i.indrelid = c.oid) AS index_count \
                     FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace \
                     WHERE n.nspname = $1 AND c.relname = $2 AND c.relkind IN ('r', 'p')";

/// What the catalog says before an index is made, asked with the schema, the table and the name of the index : the kind
/// of the table (`p` for a partitioned one, which takes no concurrent build), and whether an index of that name was
/// left invalid by a concurrent build which ended half way (it holds the name until it goes).
const BEFORE_AN_INDEX: &str = "SELECT (SELECT c.relkind::text FROM pg_class c \
                               JOIN pg_namespace n ON n.oid = c.relnamespace \
                               WHERE n.nspname = $1 AND c.relname = $2) AS kind, \
                               EXISTS (SELECT 1 FROM pg_index i JOIN pg_class c ON c.oid = i.indexrelid \
                               JOIN pg_namespace n ON n.oid = c.relnamespace \
                               WHERE n.nspname = $1 AND c.relname = $3 AND NOT i.indisvalid) AS invalid";

/// What [`BEFORE_AN_INDEX`] says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Before {
    partitioned: bool,
    invalid: bool,
}

/// What the catalog says before the index `name` of a table is made ([`BEFORE_AN_INDEX`]).
async fn before_an_index(pool: &Arc<Pool>, am: &AmData, schema: &str, table: &str, name: &str) -> Outcome<Before> {
    let asked = [Some(schema.to_owned()), Some(table.to_owned()), Some(name.to_owned())];
    let found = objects(rows_for(pool, am, BEFORE_AN_INDEX, &asked, true).await?, local_to_utc)?;
    let row = found.first();
    let partitioned = row.is_some_and(|row| catalog::text(row, "kind") == "p");
    let invalid = row.is_some_and(|row| is_truthy(&catalog::value(row, "invalid")));
    Ok(Before { partitioned, invalid })
}

/// Removes an index which a concurrent build left invalid, without blocking the writes of its table either when it is removed
/// `concurrently`.
async fn drop_invalid(pool: &Arc<Pool>, am: &AmData, schema: &str, name: &str, concurrently: bool) -> Outcome<()> {
    let concurrently = if concurrently { "CONCURRENTLY " } else { "" };
    let statement = format!("DROP INDEX {concurrently}IF EXISTS {}.{}", quoted(schema), quoted(name));
    rows_for(pool, am, &statement, &[], false).await.map(|_| ())
}

/// The rows of a table, counted up to `limit` of them. Where SQL takes a name only, the name stands between
/// `"`, each of its own doubled ([`quoted`]).
fn rows_up_to_statement(schema: &str, name: &str, limit: u64) -> String {
    format!(
        "SELECT COUNT(*) AS row_count FROM (SELECT 1 FROM {}.{} LIMIT {}) AS am_bounded",
        quoted(schema),
        quoted(name),
        catalog::bounded_limit(limit)
    )
}

/// A name inside a statement, between `"` : every `"` twice.
fn quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

/// The schema and the table of a name as the statements about indexes read it : what is before its first dot
/// and what follows, `undefined` for a name without a dot.
fn parts_of(table: &str) -> (&str, &str) {
    let mut parts = table.split('.');
    (parts.next().unwrap_or_default(), parts.next().unwrap_or("undefined"))
}

impl Catalog for PostgreSql {
    fn fields<'a>(
        &'a self,
        app: &'a App,
        am: &'a AmData,
        database: &'a str,
        table: &'a str,
    ) -> BoxFuture<'a, Outcome<Vec<Document>>> {
        Box::pin(async move {
            let (schema, table) = schema_and_table(table, DEFAULT_SCHEMA).map_err(catalog::as_error)?;
            // A connection is one to a database : the catalog of the database is asked on one of its own.
            let pool = self.pools.get(&connection_string(app, am).await?, database, max_connections(am))?;
            let named = [Some(schema), Some(table)];
            let asked = async |sql: &str, values: &[Option<String>]| {
                objects(rows_for(&pool, am, sql, values, true).await?, local_to_utc)
            };
            let (columns, keys, references) =
                tokio::join!(asked(COLUMNS, &named), asked(KEYS, &named), asked(REFERENCES, &named));
            Ok(fields_of(&columns?, &keys?, &references?))
        })
    }

    fn indexes<'a>(
        &'a self,
        app: &'a App,
        am: &'a AmData,
        database: &'a str,
        table: &'a str,
    ) -> BoxFuture<'a, Outcome<Vec<Index>>> {
        Box::pin(async move {
            let pool = self.pools.get(&connection_string(app, am).await?, database, max_connections(am))?;
            let (schema, table) = parts_of(table);
            let named = [Some(schema.to_owned()), Some(table.to_owned())];
            let fields = objects(rows_for(&pool, am, INDEX_FIELDS, &named, true).await?, local_to_utc)?;
            let methods = objects(rows_for(&pool, am, INDEX_METHODS, &[], true).await?, local_to_utc)?;
            Ok(indexes_of(&fields, &methods))
        })
    }

    /// The index is built without blocking the writes of its table (`CONCURRENTLY`) : a plain `CREATE INDEX` holds
    /// every insert, update and delete of the table until its build ends, minutes on a big table, and the automatic
    /// mode builds indexes on the big tables of production by itself. A partitioned table takes no concurrent build :
    /// its index is built the plain way. A concurrent build which ends half way leaves an invalid index of its name,
    /// which is removed at once, and before a build when an earlier one left it.
    fn make_index<'a>(&'a self, app: &'a App, am: &'a AmData, request: &'a Document) -> BoxFuture<'a, Outcome<Bson>> {
        Box::pin(async move {
            let database = request.get_str("databaseNameEnv").unwrap_or_default();
            let pool = self.pools.get(&connection_string(app, am).await?, database, max_connections(am))?;
            // (No index is built or removed concurrently in a transaction, which the code of the request can have opened.)
            let is_outside = !(held::anybody() && self.is_in_a_transaction(app, am, database).await);
            let statement = create_statement(request, is_outside)?;
            let (schema, table) = parts_of(request.get_str("collectionName").unwrap_or_default());
            let name = request.get_str("name").unwrap_or_default();
            let before = before_an_index(&pool, am, schema, table, name).await?;
            if before.invalid {
                drop_invalid(&pool, am, schema, name, is_outside).await?;
            }
            let statement = if before.partitioned { create_statement(request, false)? } else { statement };
            let made = rows_for(&pool, am, &statement, &[], false).await;
            if made.is_err()
                && is_outside
                && !before.partitioned
                && before_an_index(&pool, am, schema, table, name).await.is_ok_and(|after| after.invalid)
            {
                let _ = drop_invalid(&pool, am, schema, name, true).await;
            }
            match made {
                // The rows of the statement, as `pg` gives them.
                Ok(found) => Ok(Bson::Array(objects(found, local_to_utc)?)),
                // The message, with what the server adds to it.
                Err(Thrown::Exception(mut exception)) => {
                    let more = ["detail", "hint"].iter().filter_map(|name| exception.fields.get_str(name).ok());
                    let said: Vec<&str> = std::iter::once(exception.message.as_str())
                        .chain(more)
                        .filter(|part| !part.is_empty())
                        .collect();
                    exception.message = said.join(" ");
                    Err(Thrown::Exception(exception))
                }
                Err(other) => Err(other),
            }
        })
    }

    fn remove_index<'a>(
        &'a self,
        app: &'a App,
        am: &'a AmData,
        database: &'a str,
        table: &'a str,
        name: &'a str,
    ) -> BoxFuture<'a, Outcome<Bson>> {
        Box::pin(async move {
            let pool = self.pools.get(&connection_string(app, am).await?, database, max_connections(am))?;
            // An index is in the schema of its table.
            let (schema, _) = parts_of(table);
            let statement = format!("DROP INDEX {}.{};", quoted(schema), quoted(name));
            let found = rows_for(&pool, am, &statement, &[], false).await?;
            Ok(Bson::Array(objects(found, local_to_utc)?))
        })
    }

    fn longest_index_name(&self) -> usize {
        KIND.longest_index_name
    }

    fn index_field(&self, order: &str, nulls_first: bool, field: &mut Document) {
        field.insert("indexOrderPostgreSQL", if order == "DESC" { "DESC" } else { "ASC" });
        field.insert("indexNullOrderPostgreSQL", if nulls_first { "NULLS FIRST" } else { "NULLS LAST" });
    }

    fn index_kind(&self, wanted: &Wanted, request: &mut Document) -> Result<(), String> {
        request.insert("isUniqueIndexPostgreSQL", wanted.unique);
        let kind =
            if wanted.kind.is_empty() { "btree" } else { indexes::one_of("type", &wanted.kind, &INDEX_KINDS, false)? };
        request.insert("indexTypePostgreSQL", kind);
        Ok(())
    }

    fn unindexable(&self, column: &indexes::Column) -> Option<String> {
        let kind = column.db_type.trim().to_lowercase();
        // A type of an extension is `USER-DEFINED` : its own name says what an index can do with it.
        if indexes::Column::base_type(&kind) == "user-defined"
            && let Some(udt) = column
                .udt_name
                .as_deref()
                .filter(|udt| ["geometry", "geography", "raster"].contains(&udt.to_lowercase().as_str()))
        {
            return Some(format!("{udt} needs a GiST index"));
        }
        let reason = match indexes::Column::base_type(&kind) {
            "json" => "json has no B-tree operator class (jsonb has one)",
            "xml" => "xml has no B-tree operator class",
            "point" | "line" | "lseg" | "box" | "path" | "polygon" | "circle" => {
                "a geometric type has no B-tree operator class"
            }
            "tsvector" => "tsvector needs a GIN or GiST index",
            "tsquery" => "tsquery has no B-tree operator class",
            "pg_node_tree" | "txid_snapshot" => "an internal type",
            _ => return None,
        };
        Some(reason.to_owned())
    }

    fn databases_with_stats<'a>(&'a self, app: &'a App, am: &'a AmData) -> BoxFuture<'a, Outcome<Vec<Document>>> {
        Box::pin(async move {
            // The ones this login may connect to, as the other kinds list theirs. The size of another one is refused, and with
            // it the whole list was ; and on a server several share, its name is nobody else's business. (By its number : one
            // which is removed at this moment has no size.)
            let sql = "SELECT
                        t1.datname AS database,
                        pg_size_pretty ( t1.size ) AS db_size
                     FROM (
                        SELECT
                            datname,
                            CASE WHEN has_database_privilege ( oid, 'CONNECT' ) THEN pg_database_size ( oid ) END AS size
                        FROM pg_database
                     ) t1
                     WHERE t1.size IS NOT NULL
                     ORDER BY t1.size DESC, t1.datname;";
            // The database of the connection string.
            let pool = self.pools.get(&connection_string(app, am).await?, "", max_connections(am))?;
            let listed = objects(rows_for(&pool, am, sql, &[], true).await?, local_to_utc)?;
            Ok(listed
                .iter()
                .filter_map(Bson::as_document)
                .map(|row| {
                    doc! {
                        "db": row.get("database").cloned().unwrap_or(Bson::Undefined),
                        "storageSize": row.get("db_size").cloned().unwrap_or(Bson::Undefined),
                    }
                })
                .collect())
        })
    }

    fn collections<'a>(
        &'a self,
        app: &'a App,
        am: &'a AmData,
        database: &'a str,
    ) -> BoxFuture<'a, Outcome<Vec<Document>>> {
        Box::pin(async move {
            let sql = "SELECT *
                       FROM information_schema.tables
                       WHERE table_type = 'BASE TABLE'
                         and table_schema not in ('pg_catalog', 'information_schema')
                       order by table_schema, table_name;";
            // A connection is one to a database : the one asked about.
            let pool = self.pools.get(&connection_string(app, am).await?, database, max_connections(am))?;
            let listed = objects(rows_for(&pool, am, sql, &[], true).await?, local_to_utc)?;
            Ok(listed
                .iter()
                .map(|row| doc! { "name": format!("{}.{}", catalog::text(row, "table_schema"), catalog::text(row, "table_name")) })
                .collect())
        })
    }

    fn remove_database<'a>(&'a self, app: &'a App, am: &'a AmData, database: &'a str) -> BoxFuture<'a, Outcome<Bson>> {
        Box::pin(async move {
            let pool = self.pools.get(&connection_string(app, am).await?, "", max_connections(am))?;
            let statement = format!("drop database if exists {}", catalog::plain_or(database, quoted));
            rows_for(&pool, am, &statement, &[], false).await?;
            Ok(Bson::Boolean(true))
        })
    }

    fn run_statements<'a>(
        &'a self,
        app: &'a App,
        am: &'a AmData,
        database: &'a str,
        statements: &'a [script::Statement],
        options: script::RunOptions,
        listener: &'a dyn script::Listener,
    ) -> BoxFuture<'a, Outcome<script::Report>> {
        Box::pin(async move {
            // A connection is one to a database : the one the script works in.
            let pool = self.pools.get(&connection_string(app, am).await?, database, max_connections(am))?;
            let _place = held::place_beside(&*pool, am.common.sender()).await?;
            // A connection of its own, closed after the script : what the script set on it goes with it.
            let connection = Connection::connect(&pool.target).await.map_err(exception)?;
            let mut session = Script { connection, pool: Arc::clone(&pool) };
            let report = script::run_statements(&mut session, statements, options, listener).await;
            session.connection.close();
            // A script changes tables, and functions : their columns are asked again, and what those leave.
            self.columns.forget();
            pool.functions.are_changed();
            report
        })
    }

    fn stats<'a>(
        &'a self,
        app: &'a App,
        am: &'a AmData,
        _database: &'a str,
        table: &'a str,
    ) -> BoxFuture<'a, Outcome<catalog::Stats>> {
        Box::pin(async move {
            // reltuples is the estimate of the last ANALYZE : -1 (PostgreSQL 14+) or 0 (older) without one.
            let (schema, name) = super::schema_and_table(table, "public")?;
            let pool = self.pool(app, am).await?;
            // The schema and the table are values of the statement, never a part of its text.
            let named = [Some(schema), Some(name)];
            let found = objects(rows_for(&pool, am, STATS, &named, true).await?, local_to_utc)?;
            let row = found.first().and_then(Bson::as_document);
            let number = |field: &str| catalog::stat_number(row.and_then(|row| row.get(field)));
            Ok(catalog::Stats {
                row_count_estimate: number("row_count"),
                data_bytes: number("data_bytes"),
                index_bytes: number("index_bytes"),
                index_count: number("index_count"),
            })
        })
    }

    fn rows_up_to<'a>(
        &'a self,
        app: &'a App,
        am: &'a AmData,
        _database: &'a str,
        table: &'a str,
        limit: u64,
    ) -> BoxFuture<'a, Outcome<f64>> {
        Box::pin(async move {
            let (schema, name) = super::schema_and_table(table, "public")?;
            let sql = rows_up_to_statement(&schema, &name, limit);
            let pool = self.pool(app, am).await?;
            let found = objects(rows_for(&pool, am, &sql, &[], true).await?, local_to_utc)?;
            let count = found.first().and_then(Bson::as_document).and_then(|row| row.get("row_count"));
            Ok(catalog::stat_number(count).filter(|count| *count != 0.0).unwrap_or(0.0))
        })
    }
}

/// Runs statements one after the other on one connection of the pool, and gives what each gave. A connection
/// on which one of them failed is not given back : what the ones before it set stays with it.
///
/// # Errors
///
/// What the server answers, or what went wrong on the way to it.
pub async fn on_one_connection(pool: &Arc<Pool>, steps: Vec<(String, Vec<Option<String>>)>) -> Outcome<Vec<Rows>> {
    let (_place, found) = things::place(&**pool, None, None).await?;
    let (mut connection, _) = pool.connection(None, On::Waited(found)).await.map_err(exception)?;
    let mut found = Vec::with_capacity(steps.len());
    for (sql, values) in &steps {
        found.push(connection.query(sql, values).await.map_err(exception)?);
    }
    pool.give_back(connection);
    Ok(found)
}

/// The indexes of a table, from the fields of its indexes and how each index of the database is kept
/// (`getDataForPostgreSQL`). An index the database does not use says so ([`Index::invalid`]).
fn indexes_of(fields: &[Bson], methods: &[Bson]) -> Vec<Index> {
    // An index is found by its name alone, whatever its schema : the later one counts.
    let method_of = catalog::keyed_by(methods, "index_name");
    let invalid: Vec<String> = fields
        .iter()
        .filter(|row| matches!(catalog::value(row, "is_valid"), Bson::Boolean(false)))
        .map(|row| to_text(&catalog::value(row, "index_name")))
        .collect();
    let partial = |name: &str| {
        let is_of = |row: &&Bson| catalog::text(row, "index_name") == name;
        fields.iter().find(is_of).is_some_and(|row| is_truthy(&catalog::value(row, "is_partial")))
    };
    let mut found = indexes::grouped(
        fields,
        "index_name",
        |row| to_text(&catalog::value(row, "column_name")),
        |row| match catalog::text(row, "sort_order") {
            "ASC" => Some(1),
            "DESC" => Some(-1),
            _ => None,
        },
        |row| is_truthy(&catalog::value(row, "is_unique")),
        |row| method_of.get(catalog::text(row, "index_name")).map(|method| catalog::value(method, "index_type")),
    );
    for index in &mut found {
        index.invalid = invalid.contains(&index.name);
        index.partial = partial(&index.name);
    }
    indexes::in_key_order(found)
}

/// The statement which makes the index of a request (`buildCreateIndexQuery`), `concurrently` without blocking the
/// writes of its table (see [`PostgreSql::create_index`]).
///
/// The names of the request stand between `"`. Its words of SQL (the order of a field, where its rows without a
/// value stand, the way the index is kept) are written when they are words there are, and refused otherwise :
/// they went into the statement as the request wrote them.
///
/// # Errors
///
/// A word of the request which is none of the words of an index.
fn create_statement(request: &Document, concurrently: bool) -> Outcome<String> {
    let text = |name: &str| request.get_str(name).unwrap_or_default();
    let (schema, table) = parts_of(text("collectionName"));
    let mut fields: Vec<String> = Vec::new();
    for field in request.get_array("fields").into_iter().flatten().filter_map(Bson::as_document) {
        fields.push(format!(
            "{} {} {}",
            quoted(field.get_str("fieldName").unwrap_or_default()),
            indexes::word(field, "indexOrderPostgreSQL", "order", &indexes::DIRECTIONS)?.unwrap_or("ASC"),
            indexes::word(field, "indexNullOrderPostgreSQL", "null order", &NULL_ORDERS)?.unwrap_or("NULLS LAST"),
        ));
    }
    let mut parts = vec!["CREATE".to_owned()];
    if request.get("isUniqueIndexPostgreSQL").is_some_and(is_truthy) {
        parts.push("UNIQUE".to_owned());
    }
    parts.push("INDEX".to_owned());
    if concurrently {
        parts.push("CONCURRENTLY".to_owned());
    }
    parts.push(quoted(text("name")));
    parts.push(format!("ON {}.{} USING", quoted(schema), quoted(table)));
    parts.push(indexes::word(request, "indexTypePostgreSQL", "type", &INDEX_KINDS)?.unwrap_or("btree").to_owned());
    parts.push("(".to_owned());
    parts.push(fields.join(","));
    parts.push(")".to_owned());
    if let Some(condition) = indexes::condition_of_request(request)? {
        let values = Values { text: quoted_text, flags: ["TRUE", "FALSE"] };
        parts.push(format!("WHERE ({})", condition.sql(quoted, values)));
    }
    Ok(parts.join(" "))
}

/// The fields of a table, from its columns, the keys they are part of and what those refer to, as
/// `information_schema` lists them (`makePgObj`).
fn fields_of(columns: &[Bson], keys: &[Bson], references: &[Bson]) -> Vec<Document> {
    let mut fields = Vec::with_capacity(columns.len());
    for column in columns {
        let name = catalog::text(column, "column_name");
        let mut field = SqlField::new(catalog::value(column, "column_name"), &catalog::value(column, "data_type"));
        // A type of an extension or an enum is `USER-DEFINED` : its own name tells what an index can do with it.
        if catalog::text(column, "data_type") == "USER-DEFINED" {
            let udt = catalog::text(column, "udt_name");
            if !udt.is_empty() {
                field.set("udtName", Bson::String(udt.to_owned()));
            }
            // A vector of pgvector is a list of numbers.
            if matches!(udt, "vector" | "halfvec") {
                field.vector();
            }
        }
        // A column can be part of several keys (the primary key and a foreign key of a table which links two others) :
        // each says its part, whatever order the catalog lists them in.
        let of_column: Vec<&Bson> = keys.iter().filter(|key| catalog::text(key, "column_name") == name).collect();
        let kind_of = |key: &Bson| catalog::text(key, "constraint_type").to_uppercase();
        if of_column.iter().any(|key| kind_of(key) == "PRIMARY KEY") {
            field.primary_key();
        }
        if let Some(key) = of_column.iter().find(|key| kind_of(key) == "FOREIGN KEY") {
            // What a column of the key refers to : the row of its key and its column ; a row which does not name its
            // column is the one of its key.
            let constraint = catalog::text(key, "constraint_name");
            let of_key = |reference: &&Bson| catalog::text(reference, "constraint_name") == constraint;
            let reference = references
                .iter()
                .filter(of_key)
                .find(|reference| catalog::text(reference, "fk_column") == name)
                .or_else(|| references.iter().rfind(of_key));
            let of = |name: &str| reference.map_or(Bson::Undefined, |reference| catalog::value(reference, name));
            let schema =
                Some(of("primary_schema")).filter(is_truthy).unwrap_or_else(|| catalog::value(key, "table_schema"));
            let table = format!("{}.{}", to_text(&schema), to_text(&of("primary_table")));
            field.refers_to(None, Bson::String(table), of("pk_column"));
        }
        let serial = || catalog::text(column, "column_default").contains("nextval");
        if catalog::text(column, "is_identity") == "YES" || serial() {
            field.auto_increment();
        }
        if catalog::text(column, "is_nullable") == "NO" && !(field.is_primary_key() && field.is_auto_increment()) {
            field.required();
        }
        let length = catalog::value(column, "character_maximum_length");
        if is_truthy(&length) && field.is_text() && as_number(&length) != Some(-1.0) {
            field.max_length(length);
        }
        fields.push(field.done());
    }
    fields
}

impl SqlDriver for PostgreSql {
    fn dialect(&self) -> Dialect {
        Dialect::POSTGRESQL
    }

    fn table(&self, _database: &str, name: &str) -> Outcome<String> {
        // A connection is one to a database : a statement names the schema and the table.
        let (schema, table) = schema_and_table(name, DEFAULT_SCHEMA)?;
        Ok(format!("{schema}.{table}"))
    }

    fn rows<'a>(&'a self, app: &'a App, am: &'a AmData, statement: &'a Built) -> BoxFuture<'a, Outcome<Vec<Bson>>> {
        Box::pin(async move {
            let pool = self.pool(app, am).await?;
            let theirs = Theirs { has_one_plan: statement.has_one_plan, ..Theirs::made_for(am) };
            let found = match Caller::of(am) {
                Some(caller) => as_caller(pool, &caller, &statement.sql, &statement.values, theirs).await?,
                None => rows_of_values(&pool, &statement.sql, &statement.values, true, theirs).await?,
            };
            objects(found, local_to_utc)
        })
    }

    fn rendered_rows<'a>(
        &'a self,
        app: &'a App,
        am: &'a AmData,
        statement: &'a Built,
        form: Form,
    ) -> BoxFuture<'a, Outcome<crate::response::Rendered>> {
        Box::pin(async move {
            // As the role of the caller : read in its transaction, as values.
            if Caller::of(am).is_some() {
                return Ok(super::sql::rendered(self.rows(app, am, statement).await?, form));
            }
            let pool = self.pool(app, am).await?;
            let has_one_plan = statement.has_one_plan;
            let theirs = Theirs { keeps_bytes: true, has_one_plan, ..Theirs::made_for(am) };
            let found = rows_of_values(&pool, &statement.sql, &statement.values, true, theirs).await?;
            written_out(found, form, local_to_utc)
        })
    }

    fn stream<'a>(&'a self, app: &'a App, am: &'a AmData, statement: Built) -> BoxFuture<'a, Outcome<Bunches>> {
        Box::pin(async move {
            Ok(match self.stream_as(app, am, statement, None).await? {
                Arriving::Values(rows) => rows,
                // (Nobody asked for them.)
                Arriving::Written(..) => Bunches::of(Vec::new()),
            })
        })
    }

    fn stream_as<'a>(
        &'a self,
        app: &'a App,
        am: &'a AmData,
        statement: Built,
        form: Option<Form>,
    ) -> BoxFuture<'a, Outcome<Arriving>> {
        Box::pin(async move {
            let pool = self.pool(app, am).await?;
            let theirs = Theirs { has_one_plan: statement.has_one_plan, ..Theirs::made_for(am) };
            // As the role of the caller : read in its transaction, then handed over a bunch at a time.
            if let Some(caller) = Caller::of(am) {
                let found = as_caller(pool, &caller, &statement.sql, &statement.values, theirs).await?;
                let rows = objects(found, local_to_utc)?;
                let mut bunches: Vec<Outcome<Vec<Bson>>> =
                    rows.chunks(crate::rows::BUNCH).map(|bunch| Ok(bunch.to_vec())).collect();
                if bunches.last().is_none_or(|last| last.as_ref().is_ok_and(|last| last.len() == crate::rows::BUNCH)) {
                    bunches.push(Ok(Vec::new()));
                }
                return Ok(Arriving::Values(Bunches::of(bunches)));
            }
            let values = values_as_texts(&statement)?;
            // Values whose texts depend on the types of their parameters are made on the connection of the rows.
            let typed = statement.values.iter().any(am_sql::postgres::wants_type).then_some(statement.values);
            stream(pool, statement.sql, values, typed, theirs, (local_to_utc, form)).await
        })
    }

    fn write<'a>(
        &'a self,
        app: &'a App,
        am: &'a mut AmData,
        statement: &'a Built,
        with_rows: bool,
    ) -> BoxFuture<'a, Outcome<Written>> {
        Box::pin(async move {
            let pool = self.pool(app, am).await?;
            // What is not sent is said before anything is.
            values_as_texts(statement)?;
            am.common.wrote = true;
            let theirs = Theirs::made_for(am);
            let found = match Caller::of(am) {
                Some(caller) => as_caller(pool, &caller, &statement.sql, &statement.values, theirs).await?,
                None => rows_of_values(&pool, &statement.sql, &statement.values, false, theirs).await?,
            };
            let affected = found.affected;
            let rows = if with_rows { objects(found, local_to_utc)? } else { Vec::new() };
            Ok(Written { rows, affected, ..Written::default() })
        })
    }

    fn finish(&self, kind: Write, statement: &mut Built, key: Option<&str>) {
        // The rows a statement wrote are told, and counted, by what it gives back. (An insert gives every column of the key
        // back : [`Self::insert_statement`].)
        match (kind, key) {
            (Write::Insert { .. }, Some(_)) => {}
            (_, Some(key)) => statement.sql.push_str(&format!(" RETURNING \"{key}\"")),
            (Write::Insert { .. } | Write::DeleteMany, None) => statement.sql.push_str(" RETURNING *"),
            (Write::UpdateOne | Write::UpdateMany | Write::DeleteOne, None) => {}
        }
    }

    fn reads_what_it_wrote(&self) -> bool {
        true
    }

    fn json_columns<'a>(&'a self, app: &'a App, am: &'a AmData) -> BoxFuture<'a, Outcome<Vec<String>>> {
        Box::pin(async move { Ok(columns::json_of(&*self.columns_of(app, am).await?)) })
    }

    fn fit_values<'a>(&'a self, app: &'a App, am: &'a AmData, find: &'a mut Document) -> BoxFuture<'a, Outcome<()>> {
        Box::pin(async move {
            columns::fit_values(find, &*self.columns_of(app, am).await?);
            Ok(())
        })
    }

    fn adapt<'a>(&'a self, _app: &'a App, _am: &'a AmData, rows: Vec<&'a mut Document>) -> BoxFuture<'a, Outcome<()>> {
        Box::pin(async move {
            // A list, an object and bytes go as they are : their texts are made for the types the server gives
            // their parameters when the statement is sent ([`rows_of_values`]).
            for row in rows {
                for (_, value) in row.iter_mut() {
                    if columns::is_list_or_object(value) || matches!(value, Bson::Binary(_)) {
                        *value = columns::bound(std::mem::take(value));
                    }
                }
            }
            Ok(())
        })
    }

    fn answer_of_write(&self, kind: Write, written: Written) -> Bson {
        match kind {
            Write::Insert { .. } | Write::UpdateOne => Bson::Array(written.rows),
            Write::UpdateMany | Write::DeleteOne | Write::DeleteMany => Bson::Undefined,
        }
    }

    /// The key of each row comes back as its text : a number JavaScript does not hold, or a moment of less than a millisecond, would
    /// be the one of another row.
    fn insert_statement(&self, am: &AmData, rows: &Bson, of_insert_api: bool) -> Outcome<Insert> {
        let mut insert = sql::insert_statement(self, am, rows, of_insert_api)?;
        let key = am.schema.as_deref().map(schema::key_columns).unwrap_or_default();
        if !key.is_empty() {
            let given = |name: &String| format!("{0}::text AS {0}", quoted(name));
            let columns: Vec<String> = key.iter().map(given).collect();
            insert.statement.sql.push_str(&format!(" RETURNING {}", columns.join(", ")));
        }
        Ok(insert)
    }

    fn found_by(&self, written: &Written, made: &Made<'_>) -> FoundBy {
        let of = |row: &Bson| {
            let row = row.as_document()?;
            // (The server reads a text as the type of the column beside it.)
            let value = |column: &String| {
                let text = row.get(column)?.as_str()?.to_owned();
                Some((column.clone(), if made.is_number(column) { sql::number_of(text) } else { Bson::String(text) }))
            };
            made.key.iter().map(value).collect::<Option<Document>>()
        };
        FoundBy::in_order(written.rows.iter().map(of).collect())
    }
}

/// The statement of a plain query, with the values of its parameters : a text, or `{ text, values }` as `pg` takes it
/// (`{ text: 'SELECT … WHERE team = $1', values: [7] }`). A value sent this way is never read as SQL.
fn plain_statement(query: &Bson) -> Outcome<(&str, &[Bson])> {
    let neither =
        || super::refused("Error", "A query must have either text or a name. Supplying neither is unsupported.");
    match query {
        Bson::String(sql) => Ok((sql, &[])),
        Bson::Null | Bson::Undefined => Err(super::refused("TypeError", "Client was passed a null or undefined query")),
        Bson::Document(statement) => {
            let sql = statement.get_str("text").ok().filter(|sql| !sql.is_empty()).ok_or_else(neither)?;
            match statement.get("values") {
                None | Some(Bson::Null | Bson::Undefined) => Ok((sql, &[])),
                Some(Bson::Array(values)) => Ok((sql, values)),
                Some(_) => Err(super::refused("TypeError", "Query values must be an array")),
            }
        }
        _ => Err(neither()),
    }
}

/// Whether a plain query only reads ([`super::reads_only`]), in either of its forms.
fn reads_only(query: &Bson) -> bool {
    match query {
        Bson::Document(statement) => statement.get("text").is_some_and(super::reads_only),
        other => super::reads_only(other),
    }
}

/// Who a statement runs as, when the instance asks for the row level security of PostgreSQL : the role of the claims of
/// the request's token (`role`), with the claims themselves in `request.jwt.claims`, as PostgREST runs a request. The
/// policies of the tables then decide which rows the API reads and writes, for every API of the instance.
///
/// The instance says it with `rowLevelSecurity : { enabled: true, claimsFrom: 'authSupabase' }` (the user of a provider
/// of `g.req.auth` the claims are taken from ; the users of a project moved from Supabase by default). A request
/// without such claims (an API user's token, the admin panel, API Maker itself) runs as the role of the connection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Caller {
    /// The role : `anon`, `authenticated`, `service_role`…
    pub role: String,
    /// The claims, as JSON.
    pub claims: String,
}

impl Caller {
    /// The caller a request runs as, when its instance asks for it and the request has the claims.
    #[must_use]
    pub fn of(am: &AmData) -> Option<Self> {
        let settings = am.instance.get_document("rowLevelSecurity").ok()?;
        if !settings.get("enabled").is_some_and(am_value::js::value::is_truthy) {
            return None;
        }
        let from = settings.get_str("claimsFrom").ok().filter(|from| !from.is_empty()).unwrap_or("authSupabase");
        let claims = am.common.auth.get_document(from).ok()?;
        let role = claims.get_str("role").ok().filter(|role| !role.is_empty()).unwrap_or("anon").to_owned();
        Some(Self { role, claims: am_value::json::document_to_string(claims) })
    }
}

/// Whose statement it is, for its connection ([`super::pg_settings`], [`held`]). By default it is one of API Maker itself.
#[derive(Debug, Clone, Copy, Default)]
struct Theirs<'a> {
    inside: Inside<'a>,
    /// The settings an earlier statement of this one left are there.
    sender: Option<Sender>,
    /// The text of one somebody wrote, or of one which calls what somebody wrote.
    written: Option<Text<'a>>,
    /// Its rows are kept as the bytes the server sent ([`Rows::sent`]) : they are written out from them ([`written_out`]).
    keeps_bytes: bool,
    /// Its rows are found the same way whatever its values are ([`Built::has_one_plan`]) : its connection keeps it.
    has_one_plan: bool,
}

/// A text, and what it can leave on its connection.
#[derive(Debug, Clone, Copy)]
struct Text<'a> {
    text: &'a str,
    leaves: &'a Leaves,
}

impl<'a> From<Text<'a>> for things::Written<'a> {
    fn from(Text { text, leaves }: Text<'a>) -> Self {
        Self { text, does: leaves.does.as_ref(), needs: leaves.needs }
    }
}

impl<'a> Theirs<'a> {
    /// One API Maker makes for a request : the code of the request can have left settings which its rows depend on (the policies
    /// of a table which ask for `current_setting('app.tenant')`).
    fn made_for(am: &'a AmData) -> Self {
        let inside = Inside::of(am);
        Self { sender: inside.sender, inside, ..Self::default() }
    }

    /// One which asks the catalog something for a request, or changes a table for it : what the request did in its transaction
    /// is there for nobody else, and nobody else waits for the tables it holds. The settings of its code are nothing to it.
    fn asked_for(am: &'a AmData) -> Self {
        Self { inside: Inside::of(am), ..Self::default() }
    }

    /// The settings it can leave itself.
    fn sets(&self) -> Option<&'a BTreeSet<String>> {
        self.written.and_then(|written| written.leaves.sets.as_ref())
    }

    /// The text, for the things on its connection.
    fn things(&self) -> Option<things::Written<'a>> {
        self.written.map(Into::into)
    }
}

/// Runs a statement somebody wrote, as the role of its caller when there is one, and follows what it leaves on its connection.
async fn rows_of_a_text(
    pool: Arc<Pool>,
    inside: Inside<'_>,
    caller: Option<&Caller>,
    (sql, values): (&str, &[Bson]),
    repeatable: bool,
) -> Outcome<Rows> {
    let sender = inside.sender;
    let is_inside = held::anybody() && sender.is_some_and(|sender| pool.held.has(&pool, sender));
    let leaves = pg_functions::left_by(&pool, sql, values, is_inside).await?;
    let theirs = Theirs { inside, sender, written: Some(Text { text: sql, leaves: &leaves }), ..Theirs::default() };
    match caller {
        Some(caller) => as_caller(pool, caller, sql, values, theirs).await,
        None => rows_of_values(&pool, sql, values, repeatable, theirs).await,
    }
}

/// Runs a statement as the role of its caller with its claims, in a transaction of its own (one round trip : `BEGIN`,
/// the settings, the statement, `COMMIT`), and gives its rows.
///
/// # Errors
///
/// What the server answers (a row a policy refuses : `42501`), or what went wrong on the way to it.
async fn as_caller(pool: Arc<Pool>, caller: &Caller, sql: &str, values: &[Bson], theirs: Theirs<'_>) -> Outcome<Rows> {
    let mut transaction = Transaction::open_for(pool, "BEGIN", theirs).await?;
    let texts = if values.iter().any(am_sql::postgres::wants_type) {
        transaction.typed(sql, values).await?
    } else {
        texts_of(values)?
    };
    let settings = [Some(caller.role.clone()), Some(caller.claims.clone())];
    let steps: [(&str, &[Option<String>]); 2] =
        [("SELECT set_config('role', $1, true), set_config('request.jwt.claims', $2, true)", &settings), (sql, &texts)];
    match transaction.run(&steps, true).await {
        Ok(mut found) => Ok(found.pop().unwrap_or_default()),
        Err(Failed::Statement(_, error)) => {
            let mut fields = vec![(b'S', "ERROR".to_owned()), (b'C', error.code), (b'M', error.message)];
            fields.extend(error.detail.map(|detail| (b'D', detail)));
            fields.extend(error.hint.map(|hint| (b'H', hint)));
            Err(exception(Failure::Server(fields, 0)))
        }
        Err(Failed::Other(thrown)) => Err(thrown),
    }
}

/// The values of a statement as the texts PostgreSQL is sent.
fn values_as_texts(statement: &Built) -> Outcome<Vec<Option<String>>> {
    statement
        .values
        .iter()
        .map(|value| {
            am_sql::postgres::prepare(value, utc_to_local)
                .map_err(|_| Thrown::NotDone("PostgreSQL value which is no text"))
        })
        .collect()
}

/// The connection a script runs on, and the pool whose names of types its rows are read by.
struct Script {
    connection: Connection,
    pool: Arc<Pool>,
}

impl script::Session for Script {
    fn run<'a>(&'a mut self, statement: &'a script::Statement) -> BoxFuture<'a, Outcome<script::Answer>> {
        Box::pin(async move {
            let script::Statement::Sql(sql) = statement else {
                return Err(Thrown::bad_request("A script of PostgreSQL holds statements of SQL."));
            };
            let mut found = self.connection.query(sql, &[]).await.map_err(exception)?;
            // The names of the types of extensions its columns have : a name which can not be learnt leaves the
            // column a text.
            let unknown = self.pool.unknown(found.columns.iter().map(|column| column.type_oid));
            let _ = self.pool.learn(&mut self.connection, &unknown).await;
            found.names = self.pool.names_of(found.columns.iter().map(|column| column.type_oid));
            let notices = std::mem::take(&mut found.notices);
            let affected = found.affected;
            let gave_rows = !found.columns.is_empty();
            let mut answer = script::Answer::of_rows(objects_or_texts(found));
            if !gave_rows {
                answer.affected = Some(affected);
            }
            answer.notices = notices;
            Ok(answer)
        })
    }

    fn transaction(&mut self, step: script::Step) -> BoxFuture<'_, Outcome<()>> {
        Box::pin(async move {
            let sql = match step {
                script::Step::Begin => "BEGIN",
                script::Step::Commit => "COMMIT",
                script::Step::Rollback => "ROLLBACK",
            };
            self.connection.query(sql, &[]).await.map(|_| ()).map_err(exception)
        })
    }
}

/// The rows as objects, as [`objects`] reads them; a value of a type which is not read here is its text.
fn objects_or_texts(found: Rows) -> Vec<Bson> {
    found
        .rows
        .into_iter()
        .take(script::MOST_ROWS)
        .map(|values| {
            let mut object = Document::new();
            for (column, value) in found.columns.iter().zip(values) {
                let value = match value {
                    None => Bson::Null,
                    Some(text) => {
                        column_value(column.type_oid, &text, &found.names, local_to_utc).unwrap_or(Bson::String(text))
                    }
                };
                object.insert(column.name.clone(), value);
            }
            Bson::Document(object)
        })
        .collect()
}

/// The pools of connections, by connection string and database.
#[derive(Debug, Default)]
pub struct Pools {
    /// Looked at by every request, written once per pool : the requests never wait for each other.
    pools: parking_lot::RwLock<HashMap<String, Arc<Pool>>>,
    /// The connections somebody is in a transaction on, of all the pools.
    held: Arc<Held<Pool>>,
    /// The settings the statements of the requests left.
    places: PlacesOf<String>,
    /// The connections on which they left something else.
    kept: KeptOf<String, Pool>,
}

/// The key of the pool of a connection string and a database.
fn pool_key(connection_string: &str, database: &str) -> String {
    let mut key = String::with_capacity(connection_string.len() + database.len() + 1);
    key.push_str(connection_string);
    key.push('\u{0}');
    key.push_str(database);
    key
}

impl Pools {
    /// No pools yet. How long a connection which nothing uses stays open ([`Self::sweep`]) : as long the settings of a request are
    /// known.
    #[must_use]
    pub fn new(unused: Duration) -> Self {
        Self { held: Arc::new(Held::new(unused)), places: PlacesOf::new(unused), ..Self::default() }
    }

    /// The pool for a connection string (`postgres://user:password@host:port/database`) and the database which is asked for. The
    /// one the connection string names is for who asks for none.
    ///
    /// # Errors
    ///
    /// When the connection string is not one, or asks for what is not done here yet (TLS).
    pub fn get(&self, connection_string: &str, database: &str, max: usize) -> Outcome<Arc<Pool>> {
        let key = pool_key(connection_string, database);
        if let Some(pool) = self.pools.read().get(&key) {
            pool.used.now();
            return Ok(Arc::clone(pool));
        }
        let mut target = Target::parse(connection_string)?;
        if !database.is_empty() {
            database.clone_into(&mut target.database);
        }
        let most = max.clamp(1, 200);
        let pool = Arc::new(Pool {
            key: key.clone(),
            target,
            idle: Mutex::new(Vec::new()),
            most,
            permits: Arc::new(Semaphore::new(most)),
            types: Mutex::default(),
            used: crate::engine::Used::now_used(),
            generation: AtomicU64::new(0),
            lost: AtomicBool::new(false),
            refused: AtomicU32::new(0),
            places: self.places.of(key.clone()),
            kept: self.kept.of(key.clone()),
            gives_back: AtomicBool::new(false),
            held: Arc::clone(&self.held),
            functions: Functions::default(),
        });
        Ok(Arc::clone(self.pools.write().entry(key).or_insert(pool)))
    }

    /// Forgets every pool and closes the connections which wait in them : the next request makes a new pool.
    /// A connection a statement still runs on is closed when the last statement of its pool is done.
    pub fn retire(&self) {
        let retired: Vec<Arc<Pool>> = self.pools.write().drain().map(|(_, pool)| pool).collect();
        for pool in retired {
            for (_, connection) in std::mem::take(&mut *pool.idle.lock()) {
                connection.close();
            }
        }
        self.kept.retire();
    }

    /// Closes the connections nothing used for `unused` (`removeIfNotUsedTillS` of the pools of the Node.js
    /// backend) : a database can not be dropped or renamed while clients are connected to it. A pool nothing asked
    /// for since then, which has no connection left and which no statement holds, goes too.
    pub fn sweep(&self, unused: Duration) {
        self.places.sweep();
        self.kept.sweep(unused);
        let pools: Vec<Arc<Pool>> = self.pools.read().values().cloned().collect();
        for pool in pools {
            let mut idle = pool.idle.lock();
            let (kept, old) = std::mem::take(&mut *idle).into_iter().partition(|(since, _)| since.elapsed() < unused);
            *idle = kept;
            drop(idle);
            let old: Vec<(Instant, Connection)> = old;
            for (_, connection) in old {
                connection.close();
            }
        }
        // Nobody else holds a pool which is let go here : who asks for one holds the lock of the map meanwhile.
        self.pools.write().retain(|_, pool| {
            !(pool.used.unused_for(unused) && Arc::strong_count(pool) == 1 && pool.idle.lock().is_empty())
        });
    }

    /// Number of pools kept.
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.pools.read().len()
    }
}

/// The connections to one database of one server.
#[derive(Debug)]
pub struct Pool {
    /// What it is found by ([`pool_key`]).
    key: String,
    target: Target,
    /// The connections no statement runs on, each with the moment it was last used. The last one is taken first. None of them
    /// is in a transaction ([`Pool::give_back`]).
    idle: Mutex<Vec<(Instant, Connection)>>,
    /// So many statements run at the same time at the most, each with one of the permits.
    most: usize,
    permits: Arc<Semaphore>,
    /// The names of the types of extensions (a vector of pgvector), by their ids : those ids differ from one
    /// database to the other. A type asked for once is known for as long as the pool lives, also when it is
    /// none of the types read here.
    types: Mutex<HashMap<u32, Named>>,
    /// When the pool was last asked for.
    used: crate::engine::Used,
    /// Counts the times the pool forgot the statements its connections keep prepared ([`Pool::forget_prepared`]) : a
    /// connection whose statements are of an older count forgets them at its next statement.
    generation: AtomicU64,
    /// The server was found without a statement a connection had prepared : said once in the log.
    lost: AtomicBool,
    /// How often it refused a statement of the generated APIs a connection kept, which it ran when it was sent whole
    /// ([`Pool::keeps_statements`]).
    refused: AtomicU32,
    /// The settings the statements of the requests left ([`super::pg_settings`]).
    places: Arc<Places>,
    /// The connections on which they left something else ([`things`]).
    kept: Arc<Kept<Pool>>,
    /// Whether the server gave the settings of a connection back before : it knows how.
    gives_back: AtomicBool,
    /// The connections somebody is in a transaction on ([`Pools::held`]).
    held: Arc<Held<Pool>>,
    /// The functions of the database which leave something on the connection they are called on.
    functions: Functions,
}

impl Drop for Pool {
    /// The connections a retired pool still had once its last statement was done say goodbye : without it the
    /// server logs a client which went away.
    fn drop(&mut self) {
        for (_, connection) in std::mem::take(self.idle.get_mut()) {
            connection.close();
        }
    }
}

/// The name of a type in `pg_type`, with the name of the type of its items for an array.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Named {
    /// `vector`, `_vector`.
    pub name: String,
    /// The type of the items of an array (`vector` for `_vector`).
    pub items: Option<String>,
}

/// The names of types the server is asked for : the type of the items of an array only for an array.
const TYPE_NAMES: &str = "SELECT t.oid::int8::text AS oid, t.typname::text AS name, \
     CASE WHEN t.typcategory = 'A' THEN e.typname::text END AS items \
     FROM pg_type t LEFT JOIN pg_type e ON e.oid = t.typelem WHERE t.oid = ANY($1::oid[])";

impl Pool {
    /// The names of the types of extensions among these ids which the pool knows.
    fn names_of(&self, ids: impl Iterator<Item = u32>) -> HashMap<u32, Named> {
        let known = self.types.lock();
        ids.filter_map(|id| known.get(&id).map(|named| (id, named.clone()))).collect()
    }

    /// The ids among these which are of types of extensions the pool does not know yet.
    fn unknown(&self, ids: impl Iterator<Item = u32>) -> Vec<u32> {
        let known = self.types.lock();
        let mut unknown: Vec<u32> =
            ids.filter(|id| *id >= am_sql::postgres::FIRST_USER_OID && !known.contains_key(id)).collect();
        unknown.sort_unstable();
        unknown.dedup();
        unknown
    }

    /// Asks the server on `connection` for the names of the types of these ids, and keeps them.
    async fn learn(&self, connection: &mut Connection, ids: &[u32]) -> Result<(), Failure> {
        if ids.is_empty() {
            return Ok(());
        }
        let list = format!("{{{}}}", ids.iter().map(u32::to_string).collect::<Vec<_>>().join(","));
        let found = connection.query(TYPE_NAMES, &[Some(list)]).await?;
        let mut known = self.types.lock();
        for id in ids {
            // An id the server does not know (a type dropped meanwhile) is read as its text.
            known.entry(*id).or_insert_with(|| Named { name: String::new(), items: None });
        }
        for row in found.rows {
            let mut values = row.into_iter();
            let (Some(Some(id)), Some(Some(name)), items) = (values.next(), values.next(), values.next().flatten())
            else {
                continue;
            };
            if let Ok(id) = id.parse::<u32>() {
                known.insert(id, Named { name, items });
            }
        }
        Ok(())
    }
}

impl Pool {
    /// A connection which waited in the pool and can still take a statement. The ones the server closed
    /// meanwhile are dropped on the way.
    fn usable(&self) -> Option<Connection> {
        loop {
            let (_, connection) = self.idle.lock().pop()?;
            if connection.is_usable() {
                return Some(connection);
            }
        }
    }

    /// A connection for a statement of `sender` (nobody : one of API Maker itself), with the settings it runs with, and
    /// whether it waited in the pool.
    async fn connection(self: &Arc<Self>, sender: Option<Sender>, mut on: On) -> Result<(Connection, bool), Failure> {
        loop {
            let waited = match &mut on {
                On::Waited(found) => match found.take() {
                    Some(found) => Some(*found),
                    None => self.usable().map(Found::One),
                },
                On::New => None,
            };
            let was_idle = waited.is_some();
            let mut connection = match waited {
                Some(Found::One(connection)) => connection,
                Some(Found::ToClean(mut connection)) => {
                    if !Box::pin(connection.is_cleaned()).await {
                        connection.close();
                        continue;
                    }
                    connection
                }
                None => Connection::connect(&self.target).await?,
            };
            if connection.left.is_none() && sender.is_none() {
                return Ok((connection, was_idle));
            }
            let of_caller = connection.left.as_deref().and_then(|left| left.of_caller.as_ref());
            let place = self.places.belongs(of_caller, sender);
            if Left::is_at(connection.left.as_deref(), &place, sender) {
                return Ok((connection, was_idle));
            }
            match Box::pin(connection.go(&place, &self.gives_back)).await {
                Ok(()) => return Ok((connection, was_idle)),
                // What the sender set can not be set any more (a role which is gone). The connection has its own settings.
                Err(refused @ (Failure::Server(..) | Failure::Exception(_))) => {
                    self.give_back(connection);
                    return Err(refused);
                }
                Err(failure) if !was_idle => return Err(failure),
                // It was lost meanwhile : the next one.
                Err(_) => connection.close(),
            }
        }
    }

    /// The connection waits for the next statement of anybody, or for the one of whoever left something on it. One somebody left
    /// in a transaction is closed : whoever gets it next would write into that one.
    fn give_back(self: &Arc<Self>, connection: Connection) {
        if connection.is_in_transaction() {
            connection.close();
        } else if !connection.carried.is_nothing() {
            self.kept.give(self, connection);
        } else {
            let mut idle = self.idle.lock();
            // (There can be more connections than the pool is to have, once what others left was in the way for too long.)
            if idle.len() < self.most {
                return idle.push((Instant::now(), connection));
            }
            drop(idle);
            connection.close();
        }
    }

    /// A statement `sender` wrote left a transaction open on a connection, which has this place in the pool. It is theirs from
    /// now on, for their next statements ([`Held`]), or it is rolled back.
    async fn left_open(
        self: &Arc<Self>,
        (place, mut connection): (SemaphorePermit<'_>, Connection),
        sql: &str,
        ran: Result<Rows, Failure>,
        sender: Option<Sender>,
    ) -> Outcome<Rows> {
        let has_failed = connection.status == b'E';
        // (All the people who use an application can be one outside caller here : a transaction is theirs when their text says
        // that more comes, and nothing which is written is ever left to the next one of them.)
        let is_theirs = |sender: &Sender| match sender.caller {
            None => !has_failed || !ends_its_own(am_ddl::Kind::PostgreSql, sql),
            Some(_) => !has_failed && only_opens(am_ddl::Kind::PostgreSql, sql),
        };
        if let Some(sender) = sender.filter(is_theirs) {
            self.held.keep(self, sender, connection, place);
            return ran.map_err(exception);
        }
        let is_lost = !has_failed && connection.has_written().await;
        if connection.rolls_back(&self.places, sender).await {
            self.give_back(connection);
        } else {
            connection.close();
        }
        if is_lost { Err(held::not_ended()) } else { ran.map_err(exception) }
    }

    /// Every connection of the pool forgets the statements it keeps prepared, at its next statement, and closes them on
    /// the server : what the database holds changed, and they were parsed for what it held (the types of their values and
    /// of their columns). PostgREST empties its pool then.
    pub fn forget_prepared(&self) {
        self.generation.fetch_add(1, Ordering::Relaxed);
    }

    /// The count of [`Pool::forget_prepared`] the statements of a connection are checked against.
    fn generation(&self) -> u64 {
        self.generation.load(Ordering::Relaxed)
    }

    /// Whether its connections keep the statements of the generated APIs they send often. Not once the server refused them a few
    /// times : there is a pooler before it which hands each transaction to another session.
    fn keeps_statements(&self) -> bool {
        self.refused.load(Ordering::Relaxed) < MOST_REFUSED
    }

    /// The server refused a statement a connection kept, and ran it when it was sent whole.
    fn refuses_a_kept_one(&self) {
        if self.refused.fetch_add(1, Ordering::Relaxed) + 1 == MOST_REFUSED {
            tracing::info!(
                "PostgreSQL refuses the statements which are kept prepared for the generated APIs (a pooler of transactions \
                 does) : each is parsed again from now on"
            );
        }
    }

    /// See [`pg_functions`].
    pub(super) fn functions(&self) -> &Functions {
        &self.functions
    }
}

/// Makes sure that it is known what the functions of a database leave, before the statements of a [`Transaction`] call some.
///
/// # Errors
///
/// The server is not reached.
pub(crate) async fn knows_functions(pool: &Arc<Pool>) -> Outcome<()> {
    pg_functions::are_known(pool).await
}

/// Statements of API Maker which only read, one after the other on a connection of their own : an idle one of the pool, else a
/// new one. (Never one somebody left something on : who left it can be the one who waits for what they say.)
pub(super) struct Beside {
    pool: Arc<Pool>,
    _place: Option<OwnPlace<Pool>>,
    /// `None` : none is there yet, or the last statement on it did not end.
    connection: Option<Connection>,
}

impl Beside {
    /// `with_a_place` : it has a place in the pool, as any statement, for a server can take no more connections than the pool may
    /// have. (Statements would wait for one which takes long.)
    ///
    /// # Errors
    ///
    /// The pool is closed.
    pub(super) async fn of(pool: &Arc<Pool>, with_a_place: bool) -> Outcome<Self> {
        let place = if with_a_place {
            let place = pool.permits.acquire().await.map_err(|_| things::is_closed())?;
            Some(OwnPlace::of(pool, place))
        } else {
            None
        };
        Ok(Self { pool: Arc::clone(pool), _place: place, connection: None })
    }

    /// Runs one, once more when its connection was gone. Gives how long the server took as well.
    pub(super) async fn run(&mut self, sql: &str, values: &[Option<String>]) -> Outcome<(Rows, Duration)> {
        let mut on = On::Waited(None);
        loop {
            let (mut connection, was_idle) = match self.connection.take() {
                Some(connection) => (connection, false),
                None => self.pool.connection(None, std::mem::replace(&mut on, On::New)).await.map_err(exception)?,
            };
            let began = Instant::now();
            let ran = connection.query(sql, values).await;
            match ran {
                Err(Failure::Io(_)) if was_idle => {}
                Err(Failure::Io(_)) => return ran.map(|rows| (rows, Duration::ZERO)).map_err(exception),
                _ => {
                    self.connection = Some(connection);
                    return ran.map(|rows| (rows, began.elapsed())).map_err(exception);
                }
            }
        }
    }
}

impl Drop for Beside {
    fn drop(&mut self) {
        if let Some(connection) = self.connection.take() {
            self.pool.give_back(connection);
        }
    }
}

/// The server is asked which functions leave something once this is dropped, when what is known of them is old.
struct AsksAfter<'a>(Option<&'a Arc<Pool>>);

impl Drop for AsksAfter<'_> {
    fn drop(&mut self) {
        if let Some(pool) = self.0 {
            pg_functions::asks_beside(pool);
        }
    }
}

/// The connection a statement runs on.
enum On {
    /// One which waited in the pool : this one, or any on which nobody left anything. A new one when there is none.
    Waited(Option<Box<Found<Connection>>>),
    /// A new one : the one it was sent on was gone.
    New,
}

impl Lends for Pool {
    type Connection = Connection;
    const KIND: am_ddl::Kind = am_ddl::Kind::PostgreSql;

    fn kept(&self) -> &Arc<Kept<Self>> {
        &self.kept
    }

    fn permits(&self) -> &Semaphore {
        &self.permits
    }

    fn takes_idle(&self) -> Option<Connection> {
        self.usable()
    }

    fn is_usable(connection: &Connection) -> bool {
        connection.is_usable()
    }

    fn carried(connection: &mut Connection) -> &mut Carried {
        &mut connection.carried
    }

    fn needed_by(text: &str) -> u8 {
        pg_things::needed_by(text)
    }

    fn cleans(self: Arc<Self>, mut connection: Connection, runtime: Option<Handle>, done: Cleaned<Self>) {
        let Some(runtime) = runtime else { return connection.close() };
        runtime.spawn(async move {
            if connection.is_cleaned().await {
                self.give_back(connection);
            } else {
                connection.close();
            }
            drop(done);
        });
    }

    fn closes(connection: Connection) {
        connection.close();
    }
}

impl Keeps for Pool {
    fn held(&self) -> &Arc<Held<Self>> {
        &self.held
    }

    fn is_like(&self, other: &Self) -> bool {
        self.key == other.key
    }

    fn takes_back(self: Arc<Self>, mut connection: Connection, sender: Sender) -> BoxFuture<'static, ()> {
        Box::pin(async move {
            if connection.status == b'T' {
                held::say_rolled_back("PostgreSQL");
            }
            if connection.rolls_back(&self.places, Some(sender)).await {
                self.give_back(connection);
            } else {
                connection.close();
            }
        })
    }
}

/// The database a connection string names : the one its connections are to when none is asked for.
pub(crate) fn database_named_by(connection_string: &str) -> Option<String> {
    Target::parse(connection_string).ok().map(|target| target.database).filter(|database| !database.is_empty())
}

/// What a connection string names.
#[derive(Debug, Clone, PartialEq)]
struct Target {
    host: String,
    port: u16,
    user: String,
    password: String,
    database: String,
    /// Whether and how the connection is made over TLS.
    tls: Tls,
}

impl Target {
    fn parse(connection_string: &str) -> Outcome<Self> {
        let invalid = || Thrown::exception(format!("Invalid URL : {connection_string}"));
        let encoded = encode_password(connection_string);
        let (_, rest) = encoded.split_once("://").ok_or_else(invalid)?;
        let (rest, options) = rest.split_once('?').unwrap_or((rest, ""));
        let tls = Tls::parse(options.split('#').next().unwrap_or_default());
        let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
        let (credentials, host) = authority.rsplit_once('@').unwrap_or(("", authority));
        let (user, password) = credentials.split_once(':').unwrap_or((credentials, ""));
        let (host, port) = match host.rsplit_once(':') {
            Some((host, port)) => (host, port.parse().map_err(|_| invalid())?),
            None => (host, 5432),
        };
        Ok(Self {
            host: decode(host),
            port,
            user: decode(user),
            password: decode(password),
            database: decode(path),
            tls,
        })
    }
}

/// JavaScript's `decodeURIComponent`, lenient : what is no escape stays as it is.
fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let escaped = (bytes[at] == b'%')
            .then(|| text.get(at + 1..at + 3))
            .flatten()
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match escaped {
            Some(byte) => {
                out.push(byte);
                at += 3;
            }
            None => {
                out.push(bytes[at]);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A column of a result : its name, and the type its texts are read by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Column {
    /// The name.
    pub name: String,
    /// The OID of the type.
    pub type_oid: u32,
}

/// The columns of a result. They are the same each time for a statement a connection keeps ([`Statements::columns`]).
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Columns {
    list: Vec<Column>,
    /// Their names as the keys of JSON objects ([`super::sql::json_names`]), once rows of them were written.
    keys: std::sync::OnceLock<Option<Vec<Vec<u8>>>>,
}

impl FromIterator<Column> for Columns {
    fn from_iter<Listed: IntoIterator<Item = Column>>(columns: Listed) -> Self {
        Self { list: columns.into_iter().collect(), keys: std::sync::OnceLock::new() }
    }
}

impl Columns {
    /// The columns the server says.
    fn said(body: &RowDescriptionBody) -> std::io::Result<Arc<Self>> {
        let fields =
            body.fields().map(|field| Ok(Column { name: field.name().to_owned(), type_oid: field.type_oid() }));
        let list: Vec<Column> = fields.collect()?;
        Ok(Arc::new(list.into_iter().collect()))
    }

    fn keys(&self) -> Option<&[Vec<u8>]> {
        let names = || super::sql::json_names(self.list.iter().map(|column| column.name.as_str()));
        self.keys.get_or_init(names).as_deref()
    }
}

impl std::ops::Deref for Columns {
    type Target = [Column];

    fn deref(&self) -> &[Column] {
        &self.list
    }
}

/// The rows of a statement, as the texts the server sent.
#[derive(Debug, Default)]
pub struct Rows {
    /// The columns.
    pub columns: Arc<Columns>,
    /// The values of each row, `None` for `NULL`.
    pub rows: Vec<Vec<Option<String>>>,
    /// How many rows the statement wrote or gave (`rowCount`).
    pub affected: u64,
    /// What the server said of the statement besides its rows (`NOTICE : relation "t" already exists, skipping`).
    pub notices: Vec<String>,
    /// The names of the types of its columns which are types of extensions ([`Named`]).
    pub names: HashMap<u32, Named>,
    /// The rows as the server sent them, in the place of `rows`, for who asked for them so (`Theirs::keeps_bytes`).
    pub(crate) sent: Vec<DataRowBody>,
}

/// How often a server refuses the statements the connections of a pool keep, before none is kept any more.
const MOST_REFUSED: u32 = 8;

/// How many bytes are written at once with nothing read meanwhile : what always lies between two programs.
const FITS_BETWEEN: usize = 32 * 1024;

/// The server closed the connection.
fn ended() -> Failure {
    std::io::Error::new(std::io::ErrorKind::UnexpectedEof, "Connection terminated unexpectedly").into()
}

/// Writes many bytes (the statements of a long script), and reads what the server answers to the first ones meanwhile : else each
/// of the two would wait for the other to read, once what lies between them is full.
async fn write_long<S: AsyncRead + AsyncWrite + Unpin>(
    stream: &mut S,
    mut bytes: &[u8],
    read: &mut BytesMut,
) -> Result<(), Failure> {
    let (mut reader, mut writer) = tokio::io::split(stream);
    loop {
        // (Over TLS the last records may still wait for their place : they are flushed.)
        let writes = async {
            if bytes.is_empty() { writer.flush().await.map(|()| None) } else { writer.write(bytes).await.map(Some) }
        };
        tokio::select! {
            biased;
            written = writes => match written? {
                None => return Ok(()),
                Some(0) => return Err(std::io::Error::from(std::io::ErrorKind::WriteZero).into()),
                Some(written) => bytes = &bytes[written..],
            },
            got = reader.read_buf(read) => if got? == 0 {
                return Err(ended());
            },
        }
    }
}

/// What went wrong with a statement.
#[derive(Debug)]
enum Failure {
    /// The server refused it : the fields of its error.
    Server(Vec<(u8, String)>, usize),
    /// The connection failed.
    Io(std::io::Error),
    /// What `pg` or Node.js throws on the way to a connection over TLS.
    Exception(Box<Exception>),
    /// A value of a statement which is not sent here yet.
    NotDone(&'static str),
}

impl From<std::io::Error> for Failure {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

/// One connection.
#[derive(Debug)]
pub(super) struct Connection {
    stream: Stream,
    read: BytesMut,
    /// The statements it keeps prepared, for the transactions which ask for it ([`Transaction::prepare_statements`]).
    statements: Statements,
    /// Whether it is in a transaction, as the server said last : `I`, `T`, or `E` in one which failed.
    status: u8,
    /// The settings a statement somebody wrote left on it. `None` : it has the ones it began with.
    left: Option<Box<Left>>,
    /// What else they left on it.
    carried: Carried,
    /// Its settings are given back before what is sent next, in the same round trip.
    gives_back: bool,
    /// The server answers first that it gave them back.
    gave_back: bool,
    /// Functions were changed in the transaction it is in.
    changed_functions: bool,
}

impl Connection {
    async fn connect(target: &Target) -> Result<Self, Failure> {
        // What TLS needs is read, and what `pg` throws for the connection string thrown, before the server is
        // called.
        let prepared = target.tls.prepare().map_err(Failure::Exception)?;
        let tcp = super::pg_tls::connect_tcp(&target.host, target.port).await.map_err(Failure::Exception)?;
        tcp.set_nodelay(true)?;
        let stream = match prepared {
            None => Stream::Plain(tcp),
            Some(prepared) => prepared.secure(tcp, &target.host).await.map_err(|refused| match refused {
                Refused::Io(error) => Failure::Io(error),
                Refused::Exception(exception) => Failure::Exception(exception),
            })?,
        };
        let mut connection = Self {
            stream,
            read: BytesMut::with_capacity(8192),
            statements: Statements::default(),
            status: b'I',
            left: None,
            carried: Carried::default(),
            gives_back: false,
            gave_back: false,
            changed_functions: false,
        };

        let mut out = BytesMut::new();
        let parameters =
            [("user", target.user.as_str()), ("database", target.database.as_str()), ("client_encoding", "UTF8")];
        frontend::startup_message(parameters, &mut out)?;
        connection.stream.write_all(&out).await?;

        let mut scram: Option<ScramSha256> = None;
        loop {
            let mut out = BytesMut::new();
            match connection.next_message().await? {
                Message::AuthenticationOk
                | Message::ParameterStatus(_)
                | Message::BackendKeyData(_)
                | Message::NoticeResponse(_) => {}
                Message::AuthenticationCleartextPassword => {
                    frontend::password_message(target.password.as_bytes(), &mut out)?;
                }
                Message::AuthenticationMd5Password(body) => {
                    let hash = md5_hash(target.user.as_bytes(), target.password.as_bytes(), body.salt());
                    frontend::password_message(hash.as_bytes(), &mut out)?;
                }
                Message::AuthenticationSasl(body) => {
                    let mut offered = body.mechanisms();
                    let mut has_scram = false;
                    while let Some(mechanism) = offered.next()? {
                        has_scram |= mechanism == SCRAM_SHA_256;
                    }
                    if !has_scram {
                        return Err(
                            std::io::Error::other("the server offers no authentication this client knows").into()
                        );
                    }
                    let exchange = ScramSha256::new(target.password.as_bytes(), ChannelBinding::unsupported());
                    frontend::sasl_initial_response(SCRAM_SHA_256, exchange.message(), &mut out)?;
                    scram = Some(exchange);
                }
                Message::AuthenticationSaslContinue(body) => {
                    let exchange = scram.as_mut().ok_or_else(|| std::io::Error::other("unexpected SASL message"))?;
                    exchange.update(body.data())?;
                    frontend::sasl_response(exchange.message(), &mut out)?;
                }
                Message::AuthenticationSaslFinal(body) => {
                    let exchange = scram.as_mut().ok_or_else(|| std::io::Error::other("unexpected SASL message"))?;
                    exchange.finish(body.data())?;
                }
                Message::ErrorResponse(body) => return Err(server_error(body.fields())),
                Message::ReadyForQuery(_) => return Ok(connection),
                _ => return Err(std::io::Error::other("unexpected message while connecting").into()),
            }
            if !out.is_empty() {
                connection.stream.write_all(&out).await?;
            }
        }
    }

    /// Says goodbye and closes the connection. Without the goodbye the server logs a lost client.
    fn close(self) {
        let mut out = BytesMut::new();
        frontend::terminate(&mut out);
        self.stream.close_with(out.to_vec());
    }

    /// Gives it the settings the next statement runs with. `gives_back` : whether the server is known to give settings back.
    async fn go(&mut self, place: &Place, gives_back: &AtomicBool) -> Result<(), Failure> {
        if *place == Place::Nowhere {
            let what =
                "The settings an earlier statement of this request left are not known : the server did not say them.";
            return Err(Failure::Exception(Box::new(Exception::new(what))));
        }
        if let Some(left) = self.left.take_if(|left| !left.is_home()) {
            // In the round trip of the next statement, which would run all the same should the server refuse this : never with
            // the rights of somebody else, and only on a server which did it before.
            if left.is_somebody_else() || !gives_back.load(Ordering::Relaxed) {
                self.query(TAKES_BACK, &[]).await.map_err(not_given_back)?;
                gives_back.store(true, Ordering::Relaxed);
            } else {
                self.gives_back = true;
            }
            self.left = left.taken_back();
        }
        if let Place::In(settings) = place {
            self.query(GIVES, &[Some(settings.to_string())]).await?;
            let of_caller = self.left.take().and_then(|left| left.of_caller);
            self.left = Some(Left::given(of_caller, settings));
        }
        Ok(())
    }

    /// Takes off what somebody left on it. Gives whether it is still of use.
    async fn is_cleaned(&mut self) -> bool {
        let kinds = std::mem::take(&mut self.carried).kinds();
        if kinds & STATEMENTS != 0 {
            self.statements.forget();
        }
        if kinds & CONTEXT != 0 {
            self.left = None;
        }
        let texts: Vec<&str> = TAKE_OFF.iter().filter(|(kind, _)| kinds & kind != 0).map(|(_, text)| *text).collect();
        self.query(&texts.join("; "), &[]).await.is_ok()
    }

    /// Statements left this on it for which nobody comes back : it is taken off before anybody gets the connection.
    fn goes_with(&mut self, pool: &Pool, leaves: &Leaves) {
        if let Some(does) = &leaves.does {
            pool.kept.left(&mut self.carried, None, does, true);
        }
        if let Some(names) = &leaves.sets {
            let names = Left::asked(self.left.as_deref(), names);
            self.left = Some(Left::unknown(names, &pool.places, None));
        }
    }

    /// Whether somebody left it in a transaction.
    fn is_in_transaction(&self) -> bool {
        self.status != b'I'
    }

    /// Whether anything was written in the transaction it is in, or a row held. (One which can not be asked can have written.)
    async fn has_written(&mut self) -> bool {
        const ASKS: &str = "SELECT pg_catalog.txid_current_if_assigned() IS NOT NULL";
        let is = |rows: Rows| matches!(&rows.rows[..], [row] if row[..] == [Some("f".to_owned())]);
        !self.query(ASKS, &[]).await.is_ok_and(is)
    }

    /// Rolls back the transaction it is in, if any, which `sender` opened. Gives whether it can be used again.
    async fn rolls_back(&mut self, places: &Places, sender: Option<Sender>) -> bool {
        (!self.is_in_transaction() || rollback_on(self).await) && self.is_sure(places, sender).await
    }

    /// The transaction of `sender` it was in is over : the settings which were changed in it can be the ones from before again.
    /// Gives whether it is still of use.
    async fn is_sure(&mut self, places: &Places, sender: Option<Sender>) -> bool {
        self.left.as_ref().is_none_or(|left| left.is_sure()) || self.asks(places, sender, &BTreeSet::new()).await
    }

    /// Sends bytes to the server.
    async fn write(&mut self, bytes: &[u8]) -> Result<(), Failure> {
        if !std::mem::take(&mut self.gives_back) {
            return self.write_all(bytes).await;
        }
        let mut out = BytesMut::with_capacity(bytes.len() + 80);
        frontend::query(TAKES_BACK, &mut out)?;
        out.extend_from_slice(bytes);
        self.gave_back = true;
        self.write_all(&out).await
    }

    async fn write_all(&mut self, bytes: &[u8]) -> Result<(), Failure> {
        if bytes.len() <= FITS_BETWEEN {
            return Ok(self.stream.write_all(bytes).await?);
        }
        write_long(&mut self.stream, bytes, &mut self.read).await
    }

    /// Reads that the server gave the settings back.
    async fn given_back(&mut self) -> Result<(), Failure> {
        self.gave_back = false;
        self.answer().await.map(|_| ()).map_err(not_given_back)
    }

    /// The next message of the server.
    async fn next_message(&mut self) -> Result<Message, Failure> {
        if self.gave_back {
            Box::pin(self.given_back()).await?;
        }
        loop {
            if let Some(message) = Message::parse(&mut self.read)? {
                if let Message::ReadyForQuery(ready) = &message {
                    self.status = ready.status();
                }
                return Ok(message);
            }
            if self.stream.read_buf(&mut self.read).await? == 0 {
                return Err(ended());
            }
        }
    }

    /// Sends a statement. With values it is sent as `pg` sends one with values : parsed, bound to the texts of
    /// the values, executed. Without values it is a simple query, unless it is `prepared` : a statement whose
    /// rows are read as they arrive is always parsed and bound (`pg-cursor`), and such a statement is one
    /// statement only.
    async fn send(&mut self, sql: &str, values: &[Option<String>], prepared: bool) -> Result<(), Failure> {
        if !values.is_empty() || prepared {
            return self.send_bound(sql, values, "", 0).await;
        }
        let mut out = BytesMut::with_capacity(sql.len() + 64);
        frontend::query(sql, &mut out)?;
        self.write(&out).await
    }

    /// Sends a statement with its values, and asks for so many of its rows at the most (0 : all of them) by the portal with this
    /// name.
    async fn send_bound(
        &mut self,
        sql: &str,
        values: &[Option<String>],
        portal: &str,
        most: i32,
    ) -> Result<(), Failure> {
        let mut out = BytesMut::with_capacity(sql.len() + 64);
        frontend::parse("", sql, std::iter::empty(), &mut out)?;
        let bound = frontend::bind(
            portal,
            "",
            std::iter::empty::<i16>(),
            values.iter(),
            |value, buffer| {
                Ok(match value {
                    Some(text) => {
                        buffer.extend_from_slice(text.as_bytes());
                        IsNull::No
                    }
                    None => IsNull::Yes,
                })
            },
            std::iter::once(0_i16),
            &mut out,
        );
        if let Err(error) = bound {
            return Err(match error {
                frontend::BindError::Conversion(error) => std::io::Error::other(error).into(),
                frontend::BindError::Serialization(error) => error.into(),
            });
        }
        frontend::describe(b'P', portal, &mut out)?;
        frontend::execute(portal, most, &mut out)?;
        frontend::sync(&mut out);
        self.write(&out).await
    }

    /// Asks a portal for its next bunch of rows.
    async fn asks_for_more(&mut self, portal: &str) -> Result<(), Failure> {
        let mut out = BytesMut::new();
        frontend::execute(portal, MOST_ROWS, &mut out)?;
        frontend::sync(&mut out);
        self.write(&out).await
    }

    /// Closes a portal. Gives whether the connection is still there.
    async fn closes(&mut self, portal: &str) -> bool {
        let mut out = BytesMut::new();
        let is_said = frontend::close(b'P', portal, &mut out).is_ok();
        frontend::sync(&mut out);
        is_said && self.write(&out).await.is_ok() && matches!(self.answer().await, Ok(_) | Err(Failure::Server(..)))
    }

    /// Runs a statement and reads everything it gives.
    async fn query(&mut self, sql: &str, values: &[Option<String>]) -> Result<Rows, Failure> {
        self.query_as(sql, values, false).await
    }

    /// [`Connection::query`]. `keeps_bytes` : its rows stay as the server sent them ([`Rows::sent`]).
    async fn query_as(&mut self, sql: &str, values: &[Option<String>], keeps_bytes: bool) -> Result<Rows, Failure> {
        self.send(sql, values, false).await?;
        self.answer_as(keeps_bytes).await
    }

    /// [`Connection::query_as`] for a statement whose rows are found the same way whatever its values are
    /// ([`Built::has_one_plan`]), in no transaction : once it was sent often, its values are bound to the one the server keeps
    /// ([`Statements::way_alone`]). When the server refuses that before it took the values, nothing ran, and the statement is sent
    /// whole : what the database holds changed, or a pooler handed the connection to another session.
    async fn query_kept(
        &mut self,
        pool: &Pool,
        sql: &str,
        values: &[Option<String>],
        keeps_bytes: bool,
    ) -> Result<Rows, Failure> {
        let way = self.statements.way_alone(sql, pool.generation());
        if way == Way::Unnamed {
            return self.query_as(sql, values, keeps_bytes).await;
        }
        let columns = self.sends_kept(sql, values, &way).await?;
        let mut got = Got::default();
        let ran = self.answer_of(keeps_bytes, columns, &mut got).await;
        self.statements.settle(std::iter::once(sql), std::slice::from_ref(&way), usize::from(got.is_parsed));
        let code = match &ran {
            Ok(found) => {
                self.statements.has_columns(sql, &found.columns);
                return ran;
            }
            Err(Failure::Server(fields, _)) if !got.is_bound => code_of(fields).to_owned(),
            Err(_) => return ran,
        };
        self.statements.close(sql);
        let ran = Box::pin(self.query_as(sql, values, keeps_bytes)).await;
        if Stale::of(&way, true, &code) == Some(Stale::Pool) {
            pool.forget_prepared();
        } else if ran.is_ok() {
            pool.refuses_a_kept_one();
        }
        ran
    }

    /// Sends a statement which is kept, or is to be from now on (`way`). Gives the columns of its rows when they are known : the
    /// server is not asked for them then.
    async fn sends_kept(
        &mut self,
        sql: &str,
        values: &[Option<String>],
        way: &Way,
    ) -> Result<Option<Arc<Columns>>, Failure> {
        let columns = if way.parses() { None } else { self.statements.columns(sql) };
        let mut out = BytesMut::with_capacity(sql.len() + 96);
        // Before the statement : an error of it makes the server skip what follows.
        for name in self.statements.take_closing() {
            frontend::close(b'S', &name, &mut out)?;
        }
        pipelined(&mut out, sql, values, way, columns.is_none())?;
        frontend::sync(&mut out);
        self.write(&out).await?;
        Ok(columns)
    }

    /// [`Connection::query_kept`] for a statement whose rows are read as they arrive : what comes next are its rows, or its
    /// refusal. Gives their columns when the server was not asked for them.
    async fn begins_kept(
        &mut self,
        pool: &Pool,
        sql: &str,
        values: &[Option<String>],
    ) -> Result<Option<Arc<Columns>>, Failure> {
        let way = self.statements.way_alone(sql, pool.generation());
        if way != Way::Unnamed {
            let columns = self.sends_kept(sql, values, &way).await?;
            let mut is_parsed = false;
            let refused = loop {
                match self.next_message().await? {
                    Message::ParseComplete => is_parsed = true,
                    Message::BindComplete => break None,
                    Message::ErrorResponse(body) => break Some(server_error(body.fields())),
                    _ => {}
                }
            };
            self.statements.settle(std::iter::once(sql), std::slice::from_ref(&way), usize::from(is_parsed));
            let Some(refused) = refused else { return Ok(columns) };
            // Nothing ran : the rest of the refusal is read, and the statement sent whole.
            let _ = self.answer().await?;
            self.statements.close(sql);
            if let Failure::Server(fields, _) = &refused {
                match Stale::of(&way, true, code_of(fields)) {
                    Some(Stale::Pool) => pool.forget_prepared(),
                    Some(Stale::Connection) => pool.refuses_a_kept_one(),
                    None => {}
                }
            }
        }
        self.send_bound(sql, values, "", 0).await?;
        Ok(None)
    }

    /// Runs a text of `theirs`, and notes which settings it left : the server is asked for them in the same round trip. Gives
    /// what it answered to the text, and whether the connection is still there.
    async fn query_of(
        &mut self,
        places: &Places,
        sql: &str,
        values: &[Option<String>],
        theirs: Theirs<'_>,
    ) -> (Result<Rows, Failure>, bool) {
        let names = theirs.sets().map(|names| Left::asked(self.left.as_deref(), names)).unwrap_or_default();
        if names.is_empty() {
            return (self.query_as(sql, values, theirs.keeps_bytes).await, true);
        }
        // (While a transaction is open, only the statements of the one who opened it run on the connection : it is asked once that
        // is over, by a statement which fails for nobody.)
        if self.is_in_transaction() || can_open(sql) {
            let ran = self.query_as(sql, values, theirs.keeps_bytes).await;
            self.left = Some(Left::not_sure(names, self.left.take()));
            let is_there = matches!(ran, Ok(_) | Err(Failure::Server(..)));
            let is_there = is_there && (self.is_in_transaction() || self.is_sure(places, theirs.sender).await);
            return (ran, is_there);
        }
        if let Err(failure) = self.send(sql, values, false).await {
            return (Err(failure), false);
        }
        let asked = self.send(ASKS, &[Some(json_of(&names))], false).await;
        let ran = self.answer_as(theirs.keeps_bytes).await;
        let goes_on = asked.is_ok() && matches!(ran, Ok(_) | Err(Failure::Server(..)));
        let is_there = goes_on && self.note(names, places, theirs.sender).await;
        (ran, is_there)
    }

    /// Asks which settings a text of `sender` left which can change `names`, and notes them. Gives whether the connection is
    /// still there.
    async fn asks(&mut self, places: &Places, sender: Option<Sender>, names: &BTreeSet<String>) -> bool {
        let names = Left::asked(self.left.as_deref(), names);
        names.is_empty()
            || self.send(ASKS, &[Some(json_of(&names))], false).await.is_ok() && self.note(names, places, sender).await
    }

    /// Notes the settings with `names` a text of `sender` left, which the server was asked for. Gives whether the connection is
    /// still of use.
    async fn note(&mut self, names: BTreeSet<String>, places: &Places, sender: Option<Sender>) -> bool {
        self.left = match self.answer().await {
            Ok(said) => Left::of(said.rows, self.left.take(), places, sender),
            // (A server which speaks like PostgreSQL and has no such functions : nobody knows its settings.)
            Err(Failure::Server(fields, _)) if CAN_NOT_SAY.iter().any(|code| *code == code_of(&fields)) => None,
            Err(Failure::Server(..)) => Some(Left::unknown(names, places, sender)),
            Err(_) => return false,
        };
        true
    }

    /// Reads everything a statement gives.
    async fn answer(&mut self) -> Result<Rows, Failure> {
        self.answer_as(false).await
    }

    /// [`Connection::answer`]. `keeps_bytes` : its rows stay as the server sent them ([`Rows::sent`]).
    async fn answer_as(&mut self, keeps_bytes: bool) -> Result<Rows, Failure> {
        self.answer_of(keeps_bytes, None, &mut Got::default()).await
    }

    /// [`Connection::answer_as`]. `columns` : the ones of the rows, when the server was not asked for them. Notes how far it
    /// `got` with the statement.
    async fn answer_of(
        &mut self,
        keeps_bytes: bool,
        columns: Option<Arc<Columns>>,
        got: &mut Got,
    ) -> Result<Rows, Failure> {
        let mut found = Rows { columns: columns.unwrap_or_default(), ..Rows::default() };
        let mut failure: Option<Failure> = None;
        loop {
            match self.next_message().await? {
                Message::ParseComplete => got.is_parsed = true,
                Message::BindComplete => got.is_bound = true,
                Message::RowDescription(body) => found.columns = Columns::said(&body)?,
                Message::DataRow(body) if keeps_bytes => found.sent.push(body),
                Message::DataRow(body) => found.rows.push(texts_of_row(&body, found.columns.len())?),
                Message::CommandComplete(body) => found.affected = row_count(body.tag()?),
                Message::NoticeResponse(body) => {
                    let mut fields = body.fields();
                    while let Ok(Some(field)) = fields.next() {
                        if field.type_() == b'M' {
                            found.notices.push(String::from_utf8_lossy(field.value_bytes()).into_owned());
                        }
                    }
                }
                Message::ErrorResponse(body) => failure = Some(server_error(body.fields())),
                Message::ReadyForQuery(_) => break,
                _ => {}
            }
        }
        match failure {
            Some(failure) => Err(failure),
            None => Ok(found),
        }
    }

    /// The types the server gives the parameters of a statement, by their ids : the statement is parsed and
    /// described, not run.
    async fn parameter_types(&mut self, sql: &str) -> Result<Vec<u32>, Failure> {
        let mut out = BytesMut::with_capacity(sql.len() + 32);
        frontend::parse("", sql, std::iter::empty(), &mut out)?;
        frontend::describe(b'S', "", &mut out)?;
        frontend::sync(&mut out);
        self.write(&out).await?;
        let mut types = Vec::new();
        let mut failure: Option<Failure> = None;
        loop {
            match self.next_message().await? {
                Message::ParameterDescription(body) => {
                    let mut parameters = body.parameters();
                    while let Some(id) = parameters.next()? {
                        types.push(id);
                    }
                }
                Message::ErrorResponse(body) => failure = Some(server_error(body.fields())),
                Message::ReadyForQuery(_) => break,
                _ => {}
            }
        }
        match failure {
            Some(failure) => Err(failure),
            None => Ok(types),
        }
    }

    /// Whether the connection, which waited in the pool, can take a statement : the server did not close it
    /// and sent nothing meanwhile. A statement which writes is sent once only, so it is never sent on a
    /// connection which is known to be gone.
    fn is_usable(&self) -> bool {
        !self.stream.has_news()
    }
}

/// How far a server got with a statement.
#[derive(Debug, Default)]
struct Got {
    is_parsed: bool,
    /// It took the values. What it refuses before did not run.
    is_bound: bool,
}

/// How many rows a portal is asked for at a time : a bunch ([`rows::BUNCH`]).
#[expect(clippy::cast_possible_truncation, clippy::cast_possible_wrap, reason = "a thousand")]
const MOST_ROWS: i32 = rows::BUNCH as i32;

/// The codes with which a server refuses [`ASKS`] which does not know what it says : no such syntax, function or type.
const CAN_NOT_SAY: [&str; 4] = ["42601", "42883", "42704", "0A000"];

/// Whether a text can open a transaction.
fn can_open(sql: &str) -> bool {
    has_word(sql.as_bytes(), b"begin") || has_word(sql.as_bytes(), b"start")
}

fn json_of(names: &BTreeSet<String>) -> String {
    serde_json::to_string(names).unwrap_or_default()
}

/// The code of an error of the server.
fn code_of(fields: &[(u8, String)]) -> &str {
    fields.iter().find(|(kind, _)| *kind == b'C').map_or("", |(_, code)| code)
}

/// The settings somebody left on a connection could not be given back : nobody uses it again.
fn not_given_back(failure: Failure) -> Failure {
    match failure {
        Failure::Server(fields, _) => {
            let why =
                fields.into_iter().find(|(kind, _)| *kind == b'M').map(|(_, message)| message).unwrap_or_default();
            std::io::Error::other(format!("The settings of the connection could not be given back : {why}")).into()
        }
        other => other,
    }
}

/// The number of rows the tag of a finished command names (`INSERT 0 5`, `DELETE 3`, `SELECT 2`) : its last
/// word, as `pg` reads it.
fn row_count(tag: &str) -> u64 {
    tag.rsplit(' ').next().and_then(|count| count.parse().ok()).unwrap_or(0)
}

/// The fields of an error of the server, with the length its message had.
fn server_error(mut fields: ErrorFields<'_>) -> Failure {
    let mut found: Vec<(u8, String)> = Vec::new();
    // The length the message says it has : 4 bytes for itself, every field with its type and its end, one end more.
    let mut length = 5;
    while let Ok(Some(field)) = fields.next() {
        let value = String::from_utf8_lossy(field.value_bytes()).into_owned();
        length += value.len() + 2;
        found.push((field.type_(), value));
    }
    Failure::Server(found, length)
}

/// Runs a statement on a connection of the pool and gives its rows. A statement which only reads is
/// `repeatable` : when the connection it was sent on turns out to be gone, it is sent once more on a new one.
///
/// # Errors
///
/// What the server answers, or what went wrong on the way to it.
pub async fn rows(pool: &Arc<Pool>, sql: &str, values: &[Option<String>], repeatable: bool) -> Outcome<Rows> {
    run(pool, sql, Sent::Texts(values), repeatable, Theirs::default()).await
}

/// [`rows`] for what is asked of the catalog for a request, and for what changes a table for it ([`Theirs::asked_for`]).
async fn rows_for(
    pool: &Arc<Pool>,
    am: &AmData,
    sql: &str,
    values: &[Option<String>],
    repeatable: bool,
) -> Outcome<Rows> {
    run(pool, sql, Sent::Texts(values), repeatable, Theirs::asked_for(am)).await
}

/// [`rows`] for the values of a statement as they are : sent as `pg` sends them, or, when the text of one depends
/// on the column it is for (a list for a JSON column, a vector or an array, bytes : [`am_sql::postgres::wants_type`]),
/// as the types the server gives the parameters of the statement take them.
///
/// # Errors
///
/// What the server answers, or what went wrong on the way to it. [`Thrown::NotDone`] for a value which is not sent
/// here yet, before anything is sent.
async fn rows_of_values(
    pool: &Arc<Pool>,
    sql: &str,
    values: &[Bson],
    repeatable: bool,
    theirs: Theirs<'_>,
) -> Outcome<Rows> {
    let texts = texts_of(values)?;
    if values.iter().any(am_sql::postgres::wants_type) {
        run(pool, sql, Sent::Typed(values), repeatable, theirs).await
    } else {
        run(pool, sql, Sent::Texts(&texts), repeatable, theirs).await
    }
}

/// The values of a statement as they are sent.
#[derive(Debug, Clone, Copy)]
enum Sent<'a> {
    /// The texts `pg` sends.
    Texts(&'a [Option<String>]),
    /// Values whose texts depend on the types of their parameters ([`typed_texts`]).
    Typed(&'a [Bson]),
}

/// The values of a statement as the texts `pg` sends for them.
fn texts_of(values: &[Bson]) -> Outcome<Vec<Option<String>>> {
    values
        .iter()
        .map(|value| {
            am_sql::postgres::prepare(value, utc_to_local)
                .map_err(|_| Thrown::NotDone("PostgreSQL value which is no text"))
        })
        .collect()
}

async fn run(pool: &Arc<Pool>, sql: &str, sent: Sent<'_>, repeatable: bool, mut theirs: Theirs<'_>) -> Outcome<Rows> {
    // (A trigger, a policy or a view of somebody can leave something as well.)
    let (called, are_old) = if theirs.written.is_none() { pool.functions.called_by(sql) } else { (None, false) };
    let _asks = AsksAfter(are_old.then_some(pool));
    if let Some(leaves) = &called {
        theirs.written = Some(Text { text: sql, leaves });
    }
    let looks = held::Statement { sender: theirs.inside.sender, sql, written: theirs.things(), is_long: false };
    let (place, found) = match held::place_of(&**pool, looks).await? {
        PlaceOf::Any(place, found) => (place, found),
        PlaceOf::Theirs(own) => {
            theirs.inside.is_noted();
            return Box::pin(run_inside(own, sql, sent, theirs)).await;
        }
    };
    let mut on = On::Waited(found);
    loop {
        let waited = std::mem::replace(&mut on, On::New);
        let (mut connection, was_idle) = pool.connection(theirs.sender, waited).await.map_err(exception)?;
        let typed;
        let texts = match sent {
            Sent::Texts(texts) => texts,
            Sent::Typed(values) => match typed_texts(pool, &mut connection, sql, values).await {
                Ok(texts) => {
                    typed = texts;
                    &typed
                }
                // The server answered all it was asked : the connection is ready for the next statement. So it is
                // after the types were read, when a value can not be sent as its type takes it.
                Err(failure @ (Failure::Server(..) | Failure::NotDone(_))) => {
                    pool.give_back(connection);
                    return Err(exception(failure));
                }
                // Nothing ran yet : a connection which waited in the pool can have been closed meanwhile.
                Err(Failure::Io(_)) if was_idle => continue,
                Err(failure) => return Err(exception(failure)),
            },
        };
        let (ran, keeps) = statement(pool, &mut connection, sql, texts, theirs).await;
        match ran {
            // After an error of the server the connection is ready again.
            Ok(_) | Err(Failure::Server(..)) => {
                if !keeps {
                    connection.close();
                } else if connection.is_in_transaction() {
                    return Box::pin(pool.left_open((place, connection), sql, ran, theirs.sender)).await;
                } else {
                    pool.give_back(connection);
                }
                return ran.map_err(exception);
            }
            // A connection which waited in the pool can have been closed meanwhile : one more try on a new one.
            Err(Failure::Io(_)) if was_idle && repeatable => {}
            Err(failure) => return Err(exception(failure)),
        }
    }
}

/// [`run`] in the transaction the sender of the statement is in. (It is sent once, whatever becomes of the connection : on
/// another one nothing of the transaction is there.)
async fn run_inside(own: Box<Own>, sql: &str, sent: Sent<'_>, theirs: Theirs<'_>) -> Outcome<Rows> {
    let (turn, mut connection) = *own;
    let pool = Arc::clone(turn.pool());
    let typed = match sent {
        Sent::Texts(texts) => Ok(texts.to_vec()),
        Sent::Typed(values) => typed_texts(&pool, &mut connection, sql, values).await,
    };
    let (ran, keeps) = match typed {
        Ok(texts) => statement(&pool, &mut connection, sql, &texts, theirs).await,
        Err(failure) => (Err(failure), true),
    };
    let is_there = keeps && matches!(ran, Ok(_) | Err(Failure::Server(..) | Failure::NotDone(_)));
    goes_on(turn, connection, is_there).await;
    ran.map_err(exception)
}

/// A turn on the connection of somebody, and that connection.
type Own = (held::Turn<Pool>, Connection);

/// A statement ran in the transaction of somebody : its connection waits for the next one, unless it ended the transaction, or
/// is lost (`is_there` false).
async fn goes_on(mut turn: held::Turn<Pool>, mut connection: Connection, is_there: bool) {
    let sender = turn.sender();
    // (An outside caller can be many people : nobody waits for the one to say `ROLLBACK` whose statement failed.)
    let stays = match connection.status {
        b'T' => true,
        b'E' => sender.caller.is_none(),
        _ => false,
    };
    if is_there && stays {
        return turn.stays(connection);
    }
    turn.is_over();
    let pool = Arc::clone(turn.pool());
    if is_there && connection.rolls_back(&pool.places, Some(sender)).await {
        pool.give_back(connection);
    } else {
        connection.close();
    }
}

/// Runs a statement on a connection, and learns the names of the types of extensions its columns have (a vector of
/// pgvector), which its rows are read by. Gives whether the connection is still good : the statement ran, so what
/// fails while the names are asked for is no error of it, and its columns are read as their texts then.
async fn statement(
    pool: &Pool,
    connection: &mut Connection,
    sql: &str,
    texts: &[Option<String>],
    theirs: Theirs<'_>,
) -> (Result<Rows, Failure>, bool) {
    let is_kept = theirs.has_one_plan
        && theirs.written.is_none()
        && !texts.is_empty()
        && !connection.is_in_transaction()
        && pool.keeps_statements();
    let (ran, is_there) = match theirs.sets() {
        None if is_kept => (connection.query_kept(pool, sql, texts, theirs.keeps_bytes).await, true),
        None => (connection.query_as(sql, texts, theirs.keeps_bytes).await, true),
        Some(_) => Box::pin(connection.query_of(&pool.places, sql, texts, theirs)).await,
    };
    if let Some(Text { leaves, .. }) = theirs.written {
        // (Nobody knows yet what a function leaves which was made in this transaction.)
        let anything = connection.changed_functions.then(|| things::Does::some(things::ANYTHING));
        if let Some(does) = anything.as_ref().or(leaves.does.as_ref()) {
            pool.kept.left(&mut connection.carried, theirs.sender, does, ran.is_ok());
        }
        connection.changed_functions |= leaves.changes_functions;
        // (Nobody else sees what a transaction changed before it is committed.)
        if connection.changed_functions && !connection.is_in_transaction() {
            connection.changed_functions = false;
            pool.functions.are_changed();
        }
    }
    let mut found = match ran {
        Ok(found) => found,
        Err(failure) => return (Err(failure), is_there),
    };
    let unknown = pool.unknown(found.columns.iter().map(|column| column.type_oid));
    let keeps = is_there
        && match pool.learn(connection, &unknown).await {
            Ok(()) => true,
            Err(failure) => matches!(failure, Failure::Server(..)),
        };
    found.names = pool.names_of(found.columns.iter().map(|column| column.type_oid));
    (Ok(found), keeps)
}

/// The texts of the values of a statement as the types the server gives its parameters take them : the statement is
/// parsed and described first, on the connection it then runs on.
async fn typed_texts(
    pool: &Pool,
    connection: &mut Connection,
    sql: &str,
    values: &[Bson],
) -> Result<Vec<Option<String>>, Failure> {
    use am_sql::postgres::Typed;
    let types = connection.parameter_types(sql).await?;
    let unknown = pool.unknown(types.iter().copied());
    pool.learn(connection, &unknown).await?;
    let names = pool.names_of(types.iter().copied());
    let typed_of = |id: u32| {
        Typed::of_builtin(id).unwrap_or_else(|| {
            names.get(&id).map_or(Typed::Other, |named| Typed::named(&named.name, named.items.as_deref()))
        })
    };
    values
        .iter()
        .enumerate()
        .map(|(index, value)| {
            let typed = types.get(index).map_or(Typed::Other, |id| typed_of(*id));
            am_sql::postgres::prepare_typed(value, &typed, utc_to_local)
                .map_err(|_| Failure::NotDone("PostgreSQL value which is no text"))
        })
        .collect()
}

/// Runs a statement and hands its rows over a bunch at a time, as they arrive. The connection is the one of
/// the statement until its last row was read. The statement is sent the way `pg-query-stream` sends one :
/// parsed and bound, also without values. With a `form` the rows are written as JSON straight from their bytes, unless the
/// connection is somebody's : then they are read ahead as values, or a bunch at a time.
///
/// # Errors
///
/// When no connection can be made. What the server answers the statement with comes with the rows.
async fn stream(
    pool: Arc<Pool>,
    sql: String,
    values: Vec<Option<String>>,
    typed: Option<Vec<Bson>>,
    theirs: Theirs<'_>,
    (to_utc, form): (fn(i64) -> i64, Option<Form>),
) -> Outcome<Arriving> {
    let looks = held::Statement { sender: theirs.inside.sender, sql: &sql, written: None, is_long: true };
    let (place, found) = match held::place_of(&*pool, looks).await? {
        PlaceOf::Any(place, found) => (OwnPlace::of(&pool, place), found),
        PlaceOf::Theirs(own) => {
            theirs.inside.is_noted();
            return Ok(Arriving::Values(stream_inside(own, sql, values, typed, to_utc)));
        }
    };
    let sender = theirs.sender;
    let (connection, was_idle) = pool.connection(sender, On::Waited(found)).await.map_err(exception)?;
    let wanted = connection.carried.wanted(sender);
    let reading = Reading { has_one_plan: theirs.has_one_plan, ..Reading::of(&pool, to_utc) };
    let source = Source { reading, sql, values, typed, sender, place, connection, was_idle };
    Ok(match (form, wanted) {
        (Some(form), None) => {
            Arriving::Written(source.hands_over(AsJson { written: rows::Written::default(), form }), form)
        }
        (None, None) => Arriving::Values(source.hands_over(Bunch::new())),
        (_, Some(wanted)) => Arriving::Values(things::hurried(source.hands_over(Bunch::new()), wanted)),
    })
}

/// A statement whose rows are to be read as they arrive, and the connection it runs on.
struct Source {
    reading: Reading,
    sql: String,
    values: Vec<Option<String>>,
    typed: Option<Vec<Bson>>,
    sender: Option<Sender>,
    /// The place of the statement in its pool, until its last row was read.
    place: OwnPlace<Pool>,
    connection: Connection,
    was_idle: bool,
}

impl Source {
    /// Runs the statement in a task of its own, which hands its rows over as `collects` makes them.
    fn hands_over<C: Collects>(self, collects: C) -> Bunches<C::Rows> {
        let (feed, bunches) = rows::channel();
        tokio::spawn(async move {
            // (All of it is the task's : a field nothing names here would stay behind, and the place in the pool be given back
            // while the statement runs.)
            let Self { mut reading, sql, values, typed, sender, place: _place, mut connection, was_idle } = self;
            let pool = Arc::clone(&reading.pool);
            let Some(turn) = feed.turn().await else {
                pool.give_back(connection);
                return;
            };
            // A connection which waited in the pool can have been closed meanwhile : one more try on a new one,
            // as long as nothing came back.
            let mut first = reading.begin(&mut connection, &sql, &values, typed.as_deref()).await;
            if was_idle && matches!(first, Err(Failure::Io(_))) {
                match pool.connection(sender, On::New).await {
                    Ok((fresh, _)) => {
                        connection = fresh;
                        first = reading.begin(&mut connection, &sql, &values, typed.as_deref()).await;
                    }
                    Err(failure) => return turn.fail(exception(failure)),
                }
            }
            match reading.rows(&mut connection, &sql, first, (&feed, turn), collects).await {
                // The answer was read to its end : the connection is ready for the next statement.
                Ended::Ready => {
                    if let (Some(leaves), _) = pool.functions.called_by(&sql) {
                        connection.goes_with(&pool, &leaves);
                    }
                    pool.give_back(connection);
                }
                // The server still sends rows, or the connection is broken.
                Ended::Unread => connection.close(),
            }
        });
        bunches
    }
}

/// What collects the rows of a statement as they arrive, a bunch at a time.
trait Collects: Send + 'static {
    type Rows: rows::Counted + Send + 'static;

    /// Adds a row. `true` once the bunch is complete.
    fn adds(&mut self, reading: &Reading, row: &DataRowBody) -> Outcome<bool>;

    /// The rows collected so far, leaving the bunch empty.
    fn taken(&mut self) -> Self::Rows;
}

impl Collects for Bunch {
    type Rows = Vec<Bson>;

    fn adds(&mut self, reading: &Reading, row: &DataRowBody) -> Outcome<bool> {
        Ok(self.add(reading.object(row)?))
    }

    fn taken(&mut self) -> Vec<Bson> {
        self.take()
    }
}

/// Rows written as JSON of a form, straight from the bytes of each.
struct AsJson {
    written: rows::Written,
    form: Form,
}

impl Collects for AsJson {
    type Rows = rows::Written;

    fn adds(&mut self, reading: &Reading, row: &DataRowBody) -> Outcome<bool> {
        let json = &mut self.written.json;
        match reading.columns.keys() {
            Some(keys) => write_row(json, row, (&reading.columns, keys), &reading.names, self.form, reading.to_utc)?,
            // (Two columns with the same name, or one named as an index of a list : the object says how that is written.)
            None => write_as(json, &reading.object(row)?, self.form),
        }
        Ok(self.written.ended_row())
    }

    fn taken(&mut self) -> rows::Written {
        std::mem::take(&mut self.written)
    }
}

/// [`stream`] in the transaction its sender is in. The server is asked for a bunch at a time : whoever takes the rows can send
/// statements for each of them, which run in the same transaction, on the same connection.
fn stream_inside(
    own: Box<Own>,
    sql: String,
    values: Vec<Option<String>>,
    typed: Option<Vec<Bson>>,
    to_utc: fn(i64) -> i64,
) -> Bunches {
    static PORTALS: AtomicU64 = AtomicU64::new(0);
    let portal = format!("am_rows_{}", PORTALS.fetch_add(1, Ordering::Relaxed));
    let (feed, bunches) = rows::channel();
    tokio::spawn(async move {
        let (mut turn, mut connection) = *own;
        let (later, pool) = (turn.later(), Arc::clone(turn.pool()));
        let mut reading = Reading::of(&pool, to_utc);
        let mut asked = reading.opens(&mut connection, &sql, &values, typed.as_deref(), &portal).await;
        loop {
            let read = match asked {
                Ok(()) => reading.bunch(&mut connection).await,
                Err(failure) => Err(failure),
            };
            let is_there = matches!(read, Ok(_) | Err(Failure::Server(..) | Failure::NotDone(_)));
            let is_more = matches!(read, Ok((_, true)));
            // (The tables it reads are free then for a statement which changes them.)
            let is_closed = is_more || !is_there || connection.closes(&portal).await;
            goes_on(turn, connection, is_there && is_closed).await;
            let Some(place) = feed.turn().await else { break };
            match read {
                Ok((rows, _)) => place.give(rows),
                Err(failure) => place.fail(exception(failure)),
            }
            if !is_more {
                return;
            }
            // Until the rows are taken, the connection is there for other statements.
            let Some(place) = feed.turn().await else { break };
            (turn, connection) = match later.turn().await {
                Ok(Some(own)) => own,
                Ok(None) => return place.fail(held::ended_meanwhile()),
                Err(why) => return place.fail(why.into()),
            };
            drop(place);
            asked = connection.asks_for_more(&portal).await;
        }
        // Nobody reads the rows any more.
        if let Ok(Some((turn, mut connection))) = later.turn().await {
            let is_there = connection.closes(&portal).await;
            goes_on(turn, connection, is_there).await;
        }
    });
    bunches
}

/// How the reading of the rows of a statement ended, for its connection.
enum Ended {
    /// The whole answer of the server was read.
    Ready,
    /// Not all of it.
    Unread,
}

/// A statement whose rows are being read.
struct Reading {
    columns: Arc<Columns>,
    /// The names of the types of extensions of the columns ([`Named`]).
    names: HashMap<u32, Named>,
    pool: Arc<Pool>,
    to_utc: fn(i64) -> i64,
    /// See [`Theirs`].
    has_one_plan: bool,
}

impl Reading {
    fn of(pool: &Arc<Pool>, to_utc: fn(i64) -> i64) -> Self {
        let (pool, names) = (Arc::clone(pool), HashMap::new());
        Self { columns: Arc::default(), names, pool, to_utc, has_one_plan: false }
    }

    /// Sends the statement and gives the first message of its answer. With `typed` values, the texts of the
    /// values are made for the types of their parameters first ([`typed_texts`]).
    async fn begin(
        &mut self,
        connection: &mut Connection,
        sql: &str,
        values: &[Option<String>],
        typed: Option<&[Bson]>,
    ) -> Result<Message, Failure> {
        let is_kept = self.has_one_plan
            && typed.is_none()
            && !values.is_empty()
            && self.pool.keeps_statements()
            && self.pool.functions.called_by(sql).0.is_none();
        if !is_kept {
            self.sends(connection, sql, values, typed, ("", 0)).await?;
            return connection.next_message().await;
        }
        let pool = Arc::clone(&self.pool);
        if let Some(columns) = connection.begins_kept(&pool, sql, values).await? {
            self.columns = columns;
            self.learn_names().await;
        }
        connection.next_message().await
    }

    async fn sends(
        &self,
        connection: &mut Connection,
        sql: &str,
        values: &[Option<String>],
        typed: Option<&[Bson]>,
        (portal, most): (&str, i32),
    ) -> Result<(), Failure> {
        match typed {
            Some(typed) => {
                let texts = typed_texts(&self.pool, connection, sql, typed).await?;
                connection.send_bound(sql, &texts, portal, most).await
            }
            None => connection.send_bound(sql, values, portal, most).await,
        }
    }

    /// Sends the statement and asks for its first bunch of rows ([`Reading::bunch`]). The others wait in the portal with this
    /// name, for as long as the transaction is open.
    async fn opens(
        &self,
        connection: &mut Connection,
        sql: &str,
        values: &[Option<String>],
        typed: Option<&[Bson]>,
        portal: &str,
    ) -> Result<(), Failure> {
        self.sends(connection, sql, values, typed, (portal, MOST_ROWS)).await
    }

    /// Reads the bunch of rows a portal was asked for. Gives whether there can be more after it.
    async fn bunch(&mut self, connection: &mut Connection) -> Result<(Vec<Bson>, bool), Failure> {
        let mut found = Vec::new();
        let mut is_more = false;
        let mut failure = None;
        loop {
            match connection.next_message().await? {
                Message::RowDescription(body) => self.columns = Columns::said(&body)?,
                Message::DataRow(body) => found.push(body),
                Message::PortalSuspended => is_more = true,
                Message::ErrorResponse(body) => failure = Some(server_error(body.fields())),
                Message::ReadyForQuery(_) => break,
                _ => {}
            }
        }
        if let Some(failure) = failure {
            return Err(failure);
        }
        // (On the same connection : a type which was made in the transaction is there for nobody else.)
        let unknown = self.pool.unknown(self.columns.iter().map(|column| column.type_oid));
        self.pool.learn(connection, &unknown).await?;
        self.names = self.pool.names_of(self.columns.iter().map(|column| column.type_oid));
        let rows: Outcome<Vec<Bson>> = found.iter().map(|body| self.object(body)).collect();
        let is_special = |_| Failure::NotDone("PostgreSQL column of a special type");
        Ok((rows.map_err(is_special)?, is_more))
    }

    /// Learns the names of the types of extensions the columns have, on a connection of its own : the one of the
    /// rows is busy with them. A name which can not be learnt leaves the column a text.
    async fn learn_names(&mut self) {
        let unknown = self.pool.unknown(self.columns.iter().map(|column| column.type_oid));
        if !unknown.is_empty()
            && let Ok(mut connection) = Connection::connect(&self.pool.target).await
        {
            let _ = self.pool.learn(&mut connection, &unknown).await;
            connection.close();
        }
        self.names = self.pool.names_of(self.columns.iter().map(|column| column.type_oid));
    }

    /// Reads the answer to a statement, starting with its `first` message, and hands the rows over as `collects` makes them.
    async fn rows<'a, C: Collects>(
        &mut self,
        connection: &mut Connection,
        sql: &str,
        first: Result<Message, Failure>,
        (feed, mut turn): (&'a Feed<C::Rows>, Turn<'a, C::Rows>),
        mut collects: C,
    ) -> Ended {
        let mut failure: Option<Thrown> = None;
        let mut message = first;
        loop {
            match message {
                Ok(Message::RowDescription(body)) => {
                    match Columns::said(&body) {
                        Ok(columns) => self.columns = columns,
                        Err(broken) => {
                            turn.fail(exception(broken.into()));
                            return Ended::Unread;
                        }
                    }
                    // (Of a statement the connection keeps.)
                    connection.statements.has_columns(sql, &self.columns);
                    self.learn_names().await;
                }
                Ok(Message::DataRow(body)) if failure.is_none() => match collects.adds(self, &body) {
                    Ok(is_complete) => {
                        if is_complete {
                            turn.give(collects.taken());
                            let Some(next) = feed.turn().await else { return Ended::Unread };
                            turn = next;
                        }
                    }
                    Err(thrown) => {
                        turn.fail(thrown);
                        return Ended::Unread;
                    }
                },
                Ok(Message::ErrorResponse(body)) => failure = Some(exception(server_error(body.fields()))),
                Ok(Message::ReadyForQuery(_)) => break,
                Ok(_) => {}
                Err(failure) => {
                    turn.fail(exception(failure));
                    return Ended::Unread;
                }
            }
            message = connection.next_message().await;
        }
        match failure {
            Some(thrown) => turn.fail(thrown),
            None => turn.give(collects.taken()),
        }
        Ended::Ready
    }

    /// A row as an object, each column read by its type.
    fn object(&self, body: &DataRowBody) -> Outcome<Bson> {
        let broken = || Thrown::exception("The answer of the server could not be read.");
        let buffer = body.buffer();
        let mut ranges = body.ranges();
        let mut object = Document::new();
        for column in self.columns.iter() {
            let Some(range) = ranges.next().map_err(|_| broken())? else { break };
            let value = match range {
                None => Bson::Null,
                Some(range) => {
                    let text = String::from_utf8_lossy(buffer.get(range).ok_or_else(broken)?);
                    column_value(column.type_oid, &text, &self.names, self.to_utc)
                        .map_err(|_| Thrown::NotDone("PostgreSQL column of a special type"))?
                }
            };
            object.insert(column.name.clone(), value);
        }
        Ok(Bson::Document(object))
    }
}

/// The rows as objects, each column read by its type.
///
/// # Errors
///
/// [`Thrown::NotDone`] for a column of a type which is not read here yet.
pub fn objects(found: Rows, to_utc: impl Fn(i64) -> i64 + Copy) -> Outcome<Vec<Bson>> {
    let mut rows = Vec::with_capacity(found.rows.len());
    for values in found.rows {
        let mut object = Document::new();
        for (column, value) in found.columns.iter().zip(values) {
            let value = match value {
                None => Bson::Null,
                Some(text) => column_value(column.type_oid, &text, &found.names, to_utc)
                    .map_err(|_| Thrown::NotDone("PostgreSQL column of a special type"))?,
            };
            object.insert(column.name.clone(), value);
        }
        rows.push(Bson::Document(object));
    }
    Ok(rows)
}

/// The values of a row as the texts the server sent, `None` for `NULL`.
fn texts_of_row(body: &DataRowBody, columns: usize) -> std::io::Result<Vec<Option<String>>> {
    let buffer = body.buffer();
    let mut ranges = body.ranges();
    let mut row = Vec::with_capacity(columns);
    while let Some(range) = ranges.next()? {
        row.push(range.map(|range| String::from_utf8_lossy(&buffer[range]).into_owned()));
    }
    Ok(row)
}

/// The rows the server sent ([`Rows::sent`]) as a JSON list of this form : what [`objects`] and [`super::sql::rendered`] make
/// of them, written straight from the bytes of each row. Columns with the same name, or a name which is an index of an
/// array, make an object as before (the last value wins, JavaScript lists such names first).
///
/// # Errors
///
/// [`Thrown::NotDone`] for a column of a type which is not read here yet, and a row which can not be read.
fn written_out(mut found: Rows, form: Form, to_utc: impl Fn(i64) -> i64 + Copy) -> Outcome<crate::response::Rendered> {
    let broken = || Thrown::exception("The answer of the server could not be read.");
    let sent = std::mem::take(&mut found.sent);
    let columns = Arc::clone(&found.columns);
    let Some(names) = columns.keys() else {
        let many = columns.len();
        found.rows = sent.iter().map(|row| texts_of_row(row, many)).collect::<Result<_, _>>().map_err(|_| broken())?;
        return Ok(super::sql::rendered(objects(found, to_utc)?, form));
    };
    let bytes: usize = sent.iter().map(|row| row.buffer().len()).sum();
    let of_names: usize = names.iter().map(|name| name.len() + 3).sum();
    let mut json = Vec::with_capacity(bytes + sent.len() * (of_names + 2) + 2);
    json.push(b'[');
    for (count, row) in sent.iter().enumerate() {
        if count > 0 {
            json.push(b',');
        }
        write_row(&mut json, row, (&columns, names), &found.names, form, to_utc)?;
    }
    json.push(b']');
    Ok(crate::response::Rendered { json, rows: sent.len(), tagged: None })
}

/// Writes a row the server sent as a JSON object of this form, straight from its bytes. `keys` : the names of its columns
/// ([`Columns::keys`]).
///
/// # Errors
///
/// See [`written_out`].
fn write_row(
    json: &mut Vec<u8>,
    row: &DataRowBody,
    (columns, keys): (&Columns, &[Vec<u8>]),
    names: &HashMap<u32, Named>,
    form: Form,
    to_utc: impl Fn(i64) -> i64 + Copy,
) -> Outcome<()> {
    let broken = || Thrown::exception("The answer of the server could not be read.");
    let buffer = row.buffer();
    let mut ranges = row.ranges();
    json.push(b'{');
    for (index, (column, key)) in columns.iter().zip(keys).enumerate() {
        let Some(range) = ranges.next().map_err(|_| broken())? else { break };
        if index > 0 {
            json.push(b',');
        }
        json.extend_from_slice(key);
        let Some(range) = range else {
            json.extend_from_slice(b"null");
            continue;
        };
        let value = buffer.get(range).ok_or_else(broken)?;
        write_value(json, column.type_oid, value, names, form, to_utc)
            .map_err(|_| Thrown::NotDone("PostgreSQL column of a special type"))?;
    }
    json.push(b'}');
    Ok(())
}

/// Writes a value as JSON of this form.
fn write_as(json: &mut Vec<u8>, value: &Bson, form: Form) {
    match form {
        Form::Json => am_value::json::write_bson(json, value),
        Form::Tagged => am_sandbox::value::write(json, value),
    }
}

/// Writes the value of a column as JSON of this form : as [`column_value`] reads it, and the common kinds without a value made
/// of them.
fn write_value(
    json: &mut Vec<u8>,
    type_oid: u32,
    value: &[u8],
    names: &HashMap<u32, Named>,
    form: Form,
    to_utc: impl Fn(i64) -> i64 + Copy,
) -> Result<(), am_sql::postgres::Unsupported> {
    if am_sql::postgres::is_integer(type_oid) && super::sql::is_plain_integer(value) {
        json.extend_from_slice(value);
        return Ok(());
    }
    let text = String::from_utf8_lossy(value);
    if am_sql::postgres::is_text(type_oid) {
        am_value::json::write_string(json, &text);
        return Ok(());
    }
    write_as(json, &column_value(type_oid, &text, names, to_utc)?, form);
    Ok(())
}

/// The value of a column from its text : by the type of the column, the type of an extension by its name
/// ([`Named`] : a vector of pgvector is a list of numbers), and the text itself for a type nobody here reads, as
/// `pg-types` gives it.
fn column_value(
    type_oid: u32,
    text: &str,
    names: &HashMap<u32, Named>,
    to_utc: impl Fn(i64) -> i64 + Copy,
) -> Result<Bson, am_sql::postgres::Unsupported> {
    if type_oid >= am_sql::postgres::FIRST_USER_OID {
        let named = names.get(&type_oid);
        let read = named.and_then(|named| am_sql::postgres::parse_named(&named.name, named.items.as_deref(), text));
        return Ok(read.unwrap_or_else(|| Bson::String(text.to_owned())));
    }
    am_sql::postgres::parse(type_oid, text, to_utc)
}

/// A failure as the error `pg` throws : for an error of the server its message, and what else the server said
/// about it under the names `pg` gives those.
fn exception(failure: Failure) -> Thrown {
    const NAMES: [(u8, &str); 17] = [
        (b'S', "severity"),
        (b'C', "code"),
        (b'D', "detail"),
        (b'H', "hint"),
        (b'P', "position"),
        (b'p', "internalPosition"),
        (b'q', "internalQuery"),
        (b'W', "where"),
        (b's', "schema"),
        (b't', "table"),
        (b'c', "column"),
        (b'd', "dataType"),
        (b'n', "constraint"),
        (b'F', "file"),
        (b'L', "line"),
        (b'R', "routine"),
        (b'V', ""),
    ];
    match failure {
        Failure::Exception(exception) => Thrown::from(*exception),
        Failure::NotDone(what) => Thrown::NotDone(what),
        Failure::Io(error) => {
            let mut exception = Exception::new(error.to_string());
            exception.stack = Some(format!("Error: {error}"));
            Thrown::from(exception)
        }
        Failure::Server(fields, length) => {
            let of = |kind: u8| fields.iter().find(|(found, _)| *found == kind).map(|(_, value)| value.clone());
            let message = of(b'M').unwrap_or_default();
            let mut exception = Exception::new(message.clone());
            exception.stack = Some(format!("error: {message}"));
            exception.fields.insert("length", i32::try_from(length).unwrap_or(i32::MAX));
            exception.fields.insert("name", "error");
            for (kind, name) in NAMES.iter().filter(|(_, name)| !name.is_empty()) {
                if let Some(value) = of(*kind) {
                    exception.fields.insert(*name, value);
                }
            }
            Thrown::from(exception)
        }
    }
}

/// An error the server answered a statement of a [`Transaction`] with : its fields, by their names.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ServerError {
    /// The SQLSTATE (`C`).
    pub code: String,
    /// The message (`M`).
    pub message: String,
    /// `D`.
    pub detail: Option<String>,
    /// `H`.
    pub hint: Option<String>,
}

/// Why the statements of a [`Transaction`] did not all run.
#[derive(Debug)]
pub enum Failed {
    /// The server refused the statement at this place among the ones sent.
    Statement(usize, ServerError),
    /// Something else : the connection, or what the driver throws.
    Other(Thrown),
}

/// A transaction on one connection of a pool : `BEGIN` goes with the first statements sent, the rows of each statement
/// come back together (one round trip for all of them), and it ends with [`Transaction::commit`] or
/// [`Transaction::rollback`]. A transaction which is dropped before it ended closes its connection : the server rolls
/// it back.
#[derive(Debug)]
pub struct Transaction {
    pool: Arc<Pool>,
    connection: Option<Connection>,
    _place: OwnPlace<Pool>,
    /// `BEGIN` was sent already.
    begun: bool,
    /// The `BEGIN` of this transaction : `BEGIN`, `BEGIN READ ONLY`…
    begin: String,
    /// Its statements are kept prepared on the connection ([`Transaction::prepare_statements`]).
    prepared: bool,
    /// Its statements are texts of somebody ([`Transaction::runs_texts_of_others`]).
    is_of_others: bool,
    /// Its connection stays with it after its `COMMIT`, and when a statement failed ([`Transaction::is_a_script`]).
    stays: bool,
    /// What its statements can leave on the connection, and who finds it again.
    leaves: Leaves,
    sender: Option<Sender>,
}

impl Transaction {
    /// A transaction on a connection of the pool, nothing sent yet. `begin` is the statement which starts it
    /// (`BEGIN ISOLATION LEVEL READ COMMITTED READ ONLY`).
    ///
    /// # Errors
    ///
    /// When no connection can be made.
    pub async fn open(pool: Arc<Pool>, begin: &str) -> Outcome<Self> {
        Self::open_for(pool, begin, Theirs::default()).await
    }

    async fn open_for(pool: Arc<Pool>, begin: &str, theirs: Theirs<'_>) -> Outcome<Self> {
        let (place, found) = things::place(&*pool, theirs.sender, theirs.things()).await?;
        let place = OwnPlace::of(&pool, place);
        let (connection, _) = pool.connection(theirs.sender, On::Waited(found)).await.map_err(exception)?;
        Ok(Self {
            pool,
            connection: Some(connection),
            _place: place,
            begun: false,
            begin: begin.to_owned(),
            prepared: false,
            is_of_others: false,
            stays: false,
            leaves: theirs.written.map(|written| written.leaves.clone()).unwrap_or_default(),
            sender: theirs.sender,
        })
    }

    /// Its statements are the ones of a script somebody wrote (a migration, a dump) : what they leave on the connection is
    /// nobody's (`SELECT set_config('search_path', '', false)`), and goes before anybody else gets it.
    pub fn runs_texts_of_others(&mut self) {
        self.is_of_others = true;
    }

    /// It runs a whole script, in more than one transaction when a statement of it can stand in none ([`Self::run_alone`]) : its
    /// connection, with what the script set on it, stays after a `COMMIT`, and after a statement which failed (what was not
    /// committed is taken back). The next [`Self::run`] begins the next transaction ; [`Self::commit`] ends the script.
    pub fn is_a_script(&mut self) {
        self.runs_texts_of_others();
        self.stays = true;
    }

    /// Runs a statement of a script between its transactions : one PostgreSQL takes in none (`create index concurrently`, `vacuum`).
    ///
    /// # Errors
    ///
    /// As [`Self::run`].
    pub async fn run_alone(&mut self, sql: &str) -> Result<(), Failed> {
        let begin = std::mem::take(&mut self.begin);
        let ran = self.run(&[(sql, &[])], false).await;
        (self.begin, self.begun) = (begin, false);
        ran.map(|_| ())
    }

    /// Keeps the statements of the transaction prepared on its connection, and binds the ones the connection kept before
    /// instead of parsing them again ([`super::pg_statements`]) : PostgreSQL plans a statement once, as for PostgREST
    /// (`db-prepared-statements`). Off unless asked : each statement is parsed and planned again, as `pg` sends it.
    pub fn prepare_statements(&mut self, on: bool) {
        self.prepared = on;
    }

    /// Runs statements, each with its values as texts of no declared type, in one round trip, and gives the rows of
    /// each. `then_commit` : `COMMIT` goes with them, and the transaction is over when they all ran. A statement which
    /// fails ends the transaction : what ran before it is rolled back.
    ///
    /// A statement the connection kept prepared which the server finds stale ([`Stale`]) is forgotten, and a transaction
    /// which began with these statements runs once more, its statements parsed again.
    ///
    /// # Errors
    ///
    /// [`Failed::Statement`] with the place of the statement the server refused, [`Failed::Other`] when the connection
    /// failed.
    pub async fn run(
        &mut self,
        statements: &[(&str, &[Option<String>])],
        then_commit: bool,
    ) -> Result<Vec<Rows>, Failed> {
        let Some(mut connection) = self.connection.take() else {
            return Err(Failed::Other(Thrown::exception("The transaction is over.")));
        };
        let mut sent: Vec<(&str, &[Option<String>])> = Vec::with_capacity(statements.len() + 2);
        let began_here = !self.begun && !self.begin.is_empty();
        if began_here {
            sent.push((self.begin.as_str(), &[]));
        }
        sent.extend_from_slice(statements);
        if then_commit {
            sent.push(("COMMIT", &[]));
        }
        for (sql, _) in statements {
            let functions = &self.pool.functions;
            let called = if self.is_of_others {
                let mut leaves = Leaves::of_a_text(functions, sql, &[]);
                if self.leaves.changes_functions {
                    leaves.add(&Leaves::some(things::ANYTHING));
                }
                Some(leaves)
            } else {
                functions.called_by(sql).0
            };
            if let Some(called) = called {
                self.leaves.add(&called);
            }
        }
        let mut once_more = began_here;
        loop {
            let prepared = self.prepared.then(|| self.pool.generation());
            let exchanged = exchange(&mut connection, &sent, prepared).await;
            let Exchanged { mut found, failed, status, stale } = match exchanged {
                Ok(exchanged) => exchanged,
                Err(failure) => {
                    connection.close();
                    return Err(Failed::Other(exception(failure)));
                }
            };
            self.begun = true;
            if let Some(does) = &self.leaves.does {
                self.pool.kept.left(&mut connection.carried, self.sender, does, failed.is_none());
            }
            if let Some((place, error)) = failed {
                if let Some(stale) = stale {
                    forget_stale(&self.pool, &mut connection, stale, &error);
                }
                // The server skipped what followed the failed statement : the transaction is aborted, and ends here.
                let ready = status == b'I' || rollback_on(&mut connection).await;
                if ready && stale.is_some() && once_more {
                    once_more = false;
                    continue;
                }
                if ready && self.stays {
                    self.begun = false;
                    self.connection = Some(connection);
                } else if ready {
                    self.pool.give_back(connection);
                } else {
                    connection.close();
                }
                let place = if began_here { place.saturating_sub(1) } else { place };
                return Err(Failed::Statement(place, error));
            }
            if !then_commit || self.stays {
                self.begun = !then_commit;
                self.connection = Some(connection);
            } else if self.is_committed(&mut connection).await {
                self.pool.give_back(connection);
            } else {
                connection.close();
            }
            if began_here && !found.is_empty() {
                found.remove(0);
            }
            if then_commit {
                found.pop();
            }
            return Ok(found);
        }
    }

    /// Runs one statement of the engine which only reads, alone : the server makes the transaction of a statement which comes
    /// alone, so no `BEGIN` and no `COMMIT` are sent, parsed and run for it. Kept prepared on its connection when `prepared`
    /// says so ([`Self::prepare_statements`]). It is asked once more when its connection was closed while it waited in the
    /// pool, or when the server finds the statement it kept stale.
    ///
    /// # Errors
    ///
    /// As [`Self::run`].
    pub async fn read(pool: Arc<Pool>, sql: &str, values: &[Option<String>], prepared: bool) -> Result<Rows, Failed> {
        let mut once_more = true;
        loop {
            // (Its place in the pool is held until the connection is given back.)
            let mut place = Self::open(Arc::clone(&pool), "").await.map_err(Failed::Other)?;
            let Some(mut connection) = place.connection.take() else {
                return Err(Failed::Other(Thrown::exception("The transaction is over.")));
            };
            let generation = prepared.then(|| pool.generation());
            let again = std::mem::take(&mut once_more);
            let Exchanged { mut found, failed, status, stale } =
                match exchange(&mut connection, &[(sql, values)], generation).await {
                    Ok(exchanged) => exchanged,
                    Err(failure) => {
                        connection.close();
                        if again && matches!(failure, Failure::Io(_)) {
                            continue;
                        }
                        return Err(Failed::Other(exception(failure)));
                    }
                };
            if let (Some((_, error)), Some(stale)) = (&failed, stale) {
                forget_stale(&pool, &mut connection, stale, error);
            }
            if status == b'I' {
                pool.give_back(connection);
            } else {
                connection.close();
            }
            return match failed {
                Some(_) if again && stale.is_some() => continue,
                Some((_, error)) => Err(Failed::Statement(0, error)),
                None => Ok(found.pop().unwrap_or_default()),
            };
        }
    }

    /// The texts of values as the types the server gives the parameters of a statement take them, asked on the
    /// connection of the transaction.
    ///
    /// # Errors
    ///
    /// What the server answers when the statement is described, or a value which can not be sent.
    pub async fn typed(&mut self, sql: &str, values: &[Bson]) -> Outcome<Vec<Option<String>>> {
        let Some(connection) = self.connection.as_mut() else {
            return Err(Thrown::exception("The transaction is over."));
        };
        typed_texts(&self.pool, connection, sql, values).await.map_err(exception)
    }

    /// Ends the transaction, keeping what it did.
    ///
    /// # Errors
    ///
    /// When the server refused the commit (a deferred constraint), or the connection failed.
    pub async fn commit(mut self) -> Result<(), Failed> {
        let Some(mut connection) = self.connection.take() else { return Ok(()) };
        if self.stays && !self.begun {
            // A script whose last transaction is over.
            if self.is_committed(&mut connection).await {
                self.pool.give_back(connection);
            } else {
                connection.close();
            }
            return Ok(());
        }
        match connection.query("COMMIT", &[]).await {
            Ok(_) => {
                if self.is_committed(&mut connection).await {
                    self.pool.give_back(connection);
                } else {
                    connection.close();
                }
                Ok(())
            }
            Err(Failure::Server(fields, _)) => {
                let of = |kind: u8| fields.iter().find(|(found, _)| *found == kind).map(|(_, value)| value.clone());
                let error = ServerError {
                    code: of(b'C').unwrap_or_default(),
                    message: of(b'M').unwrap_or_default(),
                    detail: of(b'D'),
                    hint: of(b'H'),
                };
                self.pool.give_back(connection);
                Err(Failed::Statement(0, error))
            }
            Err(failure) => {
                connection.close();
                Err(Failed::Other(exception(failure)))
            }
        }
    }

    /// The transaction is over, and what it did stays : the settings its statements left on the connection are noted. Gives
    /// whether that one is still of use.
    async fn is_committed(&self, connection: &mut Connection) -> bool {
        if self.leaves.changes_functions {
            self.pool.functions.are_changed();
        }
        let Some(names) = &self.leaves.sets else { return true };
        if self.sender.is_some() {
            return Box::pin(connection.asks(&self.pool.places, self.sender, names)).await;
        }
        connection.goes_with(&self.pool, &self.leaves);
        true
    }

    /// Ends the transaction, undoing what it did.
    pub async fn rollback(mut self) {
        let Some(mut connection) = self.connection.take() else { return };
        if rollback_on(&mut connection).await {
            self.pool.give_back(connection);
        } else {
            connection.close();
        }
    }
}

impl Drop for Transaction {
    fn drop(&mut self) {
        // A transaction which did not end : its connection goes, and the server rolls it back.
        if let Some(connection) = self.connection.take() {
            connection.close();
        }
    }
}

/// What the server answered to statements sent in one round trip : the rows of each that ran, the first that failed
/// (its place among them), the state the connection was left in (`I` idle, `T` in a transaction, `E` failed in one), and
/// whether that failure says the statements the connection kept prepared are stale.
struct Exchanged {
    found: Vec<Rows>,
    failed: Option<(usize, ServerError)>,
    status: u8,
    stale: Option<Stale>,
}

/// The connection forgets the statements it kept prepared, which the server found stale (every connection of the pool
/// when what the database holds changed) : they are prepared again at the next statements.
fn forget_stale(pool: &Pool, connection: &mut Connection, stale: Stale, error: &ServerError) {
    connection.statements.forget();
    match stale {
        Stale::Pool => pool.forget_prepared(),
        Stale::Connection => {
            if !pool.lost.swap(true, Ordering::Relaxed) {
                tracing::warn!(
                    code = %error.code,
                    message = %error.message,
                    "PostgreSQL did not have a statement a connection had prepared : prepared again. Behind a pooler of \
                     transactions, which hands each transaction to another session, turn the prepared statements off"
                );
            }
        }
    }
}

/// Sends statements in one round trip (one `Sync`) and reads what the server answers, until it is ready again. With
/// `prepared` (the generation of the statements of the pool, [`Pool::forget_prepared`]), a statement the connection
/// kept prepared is bound instead of parsed, and the others are kept ([`Statements`]).
async fn exchange(
    connection: &mut Connection,
    sent: &[(&str, &[Option<String>])],
    prepared: Option<u64>,
) -> Result<Exchanged, Failure> {
    let mut out = BytesMut::new();
    let mut ways: Vec<Way> = Vec::new();
    if let Some(generation) = prepared {
        let start = connection.statements.begin(generation);
        ways = sent.iter().map(|(sql, _)| connection.statements.way(sql, start)).collect();
        // Before the statements : an error of theirs makes the server skip what follows it.
        for name in connection.statements.take_closing() {
            frontend::close(b'S', &name, &mut out)?;
        }
    }
    for (at, (sql, values)) in sent.iter().enumerate() {
        pipelined(&mut out, sql, values, ways.get(at).unwrap_or(&Way::Unnamed), true)?;
    }
    frontend::sync(&mut out);
    connection.write(&out).await?;
    let mut found: Vec<Rows> = Vec::with_capacity(sent.len());
    let mut current = Rows::default();
    let mut failed: Option<(usize, ServerError)> = None;
    // The statements the server parsed, and the ones it bound : a failure before the bind of its statement is one of
    // its parse or of its bind.
    let (mut parsed, mut bound) = (0, 0);
    let status = loop {
        match connection.next_message().await? {
            Message::ParseComplete => parsed += 1,
            Message::BindComplete => bound += 1,
            Message::RowDescription(body) => current.columns = Columns::said(&body)?,
            Message::DataRow(body) => {
                let buffer = body.buffer();
                let mut ranges = body.ranges();
                let mut row = Vec::with_capacity(current.columns.len());
                while let Ok(Some(range)) = ranges.next() {
                    row.push(range.map(|range| String::from_utf8_lossy(&buffer[range]).into_owned()));
                }
                current.rows.push(row);
            }
            Message::CommandComplete(body) => {
                current.affected = body.tag().map(row_count).unwrap_or(0);
                found.push(std::mem::take(&mut current));
            }
            Message::EmptyQueryResponse => found.push(std::mem::take(&mut current)),
            Message::NoticeResponse(body) => {
                let mut fields = body.fields();
                while let Ok(Some(field)) = fields.next() {
                    if field.type_() == b'M' {
                        current.notices.push(String::from_utf8_lossy(field.value_bytes()).into_owned());
                    }
                }
            }
            Message::ErrorResponse(body) => {
                let mut error = ServerError::default();
                let mut fields = body.fields();
                while let Ok(Some(field)) = fields.next() {
                    let value = String::from_utf8_lossy(field.value_bytes()).into_owned();
                    match field.type_() {
                        b'C' => error.code = value,
                        b'M' => error.message = value,
                        b'D' => error.detail = Some(value),
                        b'H' => error.hint = Some(value),
                        _ => {}
                    }
                }
                failed = Some((found.len(), error));
            }
            Message::ReadyForQuery(body) => break body.status(),
            _ => {}
        }
    };
    let mut stale = None;
    if prepared.is_some() {
        connection.statements.settle(sent.iter().map(|(sql, _)| *sql), &ways, parsed);
        if let Some((place, error)) = &failed {
            stale = ways.get(*place).and_then(|way| Stale::of(way, bound == *place, &error.code));
        }
    }
    Ok(Exchanged { found, failed, status, stale })
}

/// A connection of its own, outside the permits of its pool, kept for as long as it is held : what a state of the
/// session needs (a temporary replication slot lives as long as the session which made it). Each call is one
/// transaction of its own, in one round trip. It goes when it is dropped, or when a call breaks it.
pub struct Dedicated {
    connection: Option<Connection>,
}

impl Dedicated {
    /// A new connection to the database of `pool`.
    ///
    /// # Errors
    ///
    /// When no connection can be made.
    pub async fn connect(pool: &Pool) -> Outcome<Self> {
        let connection = Connection::connect(&pool.target).await.map_err(exception)?;
        Ok(Self { connection: Some(connection) })
    }

    /// Whether the connection is still there : a call which broke it ends it.
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.connection.is_some()
    }

    /// Runs statements in one transaction (`BEGIN`, them, `COMMIT`), each with its values as texts of no declared
    /// type, and gives the rows of each. `in_transaction` false : they run alone, each in a transaction of its own
    /// (what `pg_create_logical_replication_slot` needs).
    ///
    /// # Errors
    ///
    /// The statement which failed (what ran before it is rolled back), or the connection which broke (it is gone).
    pub async fn run(
        &mut self,
        statements: &[(&str, &[Option<String>])],
        in_transaction: bool,
    ) -> Result<Vec<Rows>, Failed> {
        let Some(connection) = self.connection.as_mut() else {
            return Err(Failed::Other(Thrown::exception("The connection is closed.")));
        };
        let mut sent: Vec<(&str, &[Option<String>])> = Vec::with_capacity(statements.len() + 2);
        if in_transaction {
            sent.push(("BEGIN", &[]));
        }
        sent.extend_from_slice(statements);
        if in_transaction {
            sent.push(("COMMIT", &[]));
        }
        let exchanged = match exchange(connection, &sent, None).await {
            Ok(exchanged) => exchanged,
            Err(failure) => {
                if let Some(connection) = self.connection.take() {
                    connection.close();
                }
                return Err(Failed::Other(exception(failure)));
            }
        };
        let Exchanged { mut found, failed, status, .. } = exchanged;
        if let Some((place, error)) = failed {
            if status != b'I'
                && !rollback_on(connection).await
                && let Some(connection) = self.connection.take()
            {
                connection.close();
            }
            let place = if in_transaction { place.saturating_sub(1) } else { place };
            return Err(Failed::Statement(place, error));
        }
        if in_transaction {
            if !found.is_empty() {
                found.remove(0);
            }
            found.pop();
        }
        Ok(found)
    }
}

impl Dedicated {
    /// Waits for what the database says on the channels the connection listens on (`LISTEN`) : the channel, and what
    /// was sent with it.
    ///
    /// # Errors
    ///
    /// The connection broke : it is gone.
    pub async fn notified(&mut self) -> Outcome<(String, String)> {
        let Some(connection) = self.connection.as_mut() else {
            return Err(Thrown::exception("The connection is closed."));
        };
        loop {
            match connection.next_message().await {
                Ok(Message::NotificationResponse(body)) => {
                    let channel = body.channel().unwrap_or_default().to_owned();
                    return Ok((channel, body.message().unwrap_or_default().to_owned()));
                }
                Ok(_) => {}
                Err(failure) => {
                    if let Some(connection) = self.connection.take() {
                        connection.close();
                    }
                    return Err(exception(failure));
                }
            }
        }
    }
}

impl Drop for Dedicated {
    fn drop(&mut self) {
        if let Some(connection) = self.connection.take() {
            connection.close();
        }
    }
}

/// Sends `ROLLBACK` : whether the connection is ready for the next statement.
async fn rollback_on(connection: &mut Connection) -> bool {
    connection.query("ROLLBACK", &[]).await.is_ok()
}

/// One statement of a pipeline : parsed (unless it is bound to a statement the connection kept prepared, `way`), bound to
/// its values as texts, described (`describes` : the columns of its rows are not known), executed (no `Sync`).
fn pipelined(
    out: &mut BytesMut,
    sql: &str,
    values: &[Option<String>],
    way: &Way,
    describes: bool,
) -> Result<(), Failure> {
    if way.parses() {
        frontend::parse(way.name(), sql, std::iter::empty(), out)?;
    }
    let bound = frontend::bind(
        "",
        way.name(),
        std::iter::empty::<i16>(),
        values.iter(),
        |value, buffer| {
            Ok(match value {
                Some(text) => {
                    buffer.extend_from_slice(text.as_bytes());
                    IsNull::No
                }
                None => IsNull::Yes,
            })
        },
        std::iter::once(0_i16),
        out,
    );
    if let Err(error) = bound {
        return Err(match error {
            frontend::BindError::Conversion(error) => std::io::Error::other(error).into(),
            frontend::BindError::Serialization(error) => error.into(),
        });
    }
    if describes {
        frontend::describe(b'P', "", out)?;
    }
    frontend::execute("", 0, out)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use bson::{bson, doc};

    use super::*;

    /// A request of the admin panel for an index, as `create-indexes` hands it over : what its sender wrote.
    fn index_request(names: [&str; 4], order: &str, nulls: &str, kind: &str) -> Document {
        let [schema, table, name, field] = names;
        let mut request = doc! {
            "name": name, "databaseNameEnv": "inventory", "collectionName": format!("{schema}.{table}"),
            "fields": [
                { "fieldName": field, "indexOrderPostgreSQL": order, "indexNullOrderPostgreSQL": nulls },
                { "fieldName": "plain_other" },
            ],
        };
        if !kind.is_empty() {
            request.insert("indexTypePostgreSQL", kind);
        }
        request
    }

    /// A row as the server sends it.
    fn sent_row(values: &[Option<&[u8]>]) -> DataRowBody {
        let mut out = vec![b'D', 0, 0, 0, 0];
        out.extend(u16::try_from(values.len()).unwrap().to_be_bytes());
        for value in values {
            match value {
                None => out.extend((-1_i32).to_be_bytes()),
                Some(value) => {
                    out.extend(i32::try_from(value.len()).unwrap().to_be_bytes());
                    out.extend(*value);
                }
            }
        }
        let length = u32::try_from(out.len() - 1).unwrap().to_be_bytes();
        out[1..5].copy_from_slice(&length);
        match Message::parse(&mut BytesMut::from(out.as_slice())).unwrap() {
            Some(Message::DataRow(row)) => row,
            _ => panic!("no row"),
        }
    }

    /// The rows of a column of each type, written both ways : from their bytes, and from the values made of them.
    #[test]
    fn rows_are_written_from_their_bytes_as_from_their_values() {
        let kolkata = |millis: i64| millis - 19_800_000;
        let both = |columns: &[(&str, u32)], rows: &[Vec<Option<&[u8]>>], form: Form| {
            let names = HashMap::from([
                (16_400, Named { name: "vector".to_owned(), items: None }),
                (16_401, Named { name: "citext".to_owned(), items: None }),
            ]);
            let columns: Vec<Column> = columns
                .iter()
                .map(|(name, type_oid)| Column { name: (*name).to_owned(), type_oid: *type_oid })
                .collect();
            let sent: Vec<DataRowBody> = rows.iter().map(|row| sent_row(row)).collect();
            let texts = sent.iter().map(|row| texts_of_row(row, columns.len()).unwrap()).collect();
            let of = |columns: &Vec<Column>| Arc::new(columns.iter().cloned().collect::<Columns>());
            let as_values = Rows { columns: of(&columns), rows: texts, names: names.clone(), ..Rows::default() };
            let as_bytes = Rows { columns: of(&columns), sent, names, ..Rows::default() };
            let expected = objects(as_values, kolkata).map(|rows| super::super::sql::rendered(rows, form));
            let written = written_out(as_bytes, form, kolkata);
            match (expected, written) {
                (Ok(expected), Ok(written)) => {
                    let (expected_json, json) =
                        (String::from_utf8(expected.json).unwrap(), String::from_utf8(written.json).unwrap());
                    assert_eq!(json, expected_json);
                    assert_eq!(written.rows, expected.rows);
                    Some(json)
                }
                (Err(Thrown::NotDone(expected)), Err(Thrown::NotDone(written))) => {
                    assert_eq!(written, expected);
                    None
                }
                (expected, written) => panic!("{expected:?} but {written:?}"),
            }
        };
        let texts: [&[u8]; 24] = [
            b"",
            b"0",
            b"-0",
            b"7",
            b"-12",
            b"007",
            b"9007199254740993",
            b"123456789012345",
            b"1234567890123456",
            b"1.50",
            b"NaN",
            b"Infinity",
            b"t",
            b"f",
            "h\u{e9}llo \"w\\ \n \u{1f600}".as_bytes(),
            b"\xff\xfe",
            b"2006-02-15 04:34:00.33",
            b"2022-10-30",
            b"infinity",
            b"{\"a\": [1, 2.0, null]}",
            b"{1,2,NULL}",
            b"{t,f}",
            b"\\x00ff",
            b"(1.5,2)",
        ];
        let types = (0..5_000).chain([16_400, 16_401, 99_999]);
        let mut written = 0;
        for type_oid in types {
            for text in texts {
                for form in [Form::Json, Form::Tagged] {
                    written += usize::from(both(&[("a", type_oid)], &[vec![Some(text)], vec![None]], form).is_some());
                }
            }
        }
        assert!(written > 200_000, "{written}");
        // The rows of a table, and names which make an object of another form.
        let customer: Vec<Option<&[u8]>> =
            vec![Some(b"2"), Some(b"NICK"), None, Some(b"1123456789"), Some(b"2006-02-15 04:34:00.33")];
        let columns =
            [("customer_id", 23), ("first \"name\"", 1043), ("last_name", 1043), ("phone", 20), ("last_update", 1114)];
        assert_eq!(
            both(&columns, &[customer.clone(), customer.clone()], Form::Json).unwrap().split("},{").next().unwrap(),
            r#"[{"customer_id":2,"first \"name\"":"NICK","last_name":null,"phone":1123456789,"last_update":"2006-02-14T23:04:00.330Z""#
        );
        for names in [["a", "a", "b", "c", "d"], ["b", "1", "0", "a", "c"], ["a", "b", "c", "d", "a"]] {
            let columns: Vec<(&str, u32)> =
                names.iter().zip(columns).map(|(name, (_, type_oid))| (*name, type_oid)).collect();
            both(&columns, std::slice::from_ref(&customer), Form::Json).unwrap();
            both(&columns, std::slice::from_ref(&customer), Form::Tagged).unwrap();
        }
        assert_eq!(both(&columns, &[], Form::Json).as_deref(), Some("[]"));
        assert_eq!(both(&[], &[vec![]], Form::Json).as_deref(), Some("[{}]"));
        // More columns than are held against each other one by one.
        let many: Vec<String> = (0..70).map(|index| format!("c{}", if index == 69 { 3 } else { index })).collect();
        for count in [69, 70] {
            let columns: Vec<(&str, u32)> = many[..count].iter().map(|name| (name.as_str(), 23)).collect();
            both(&columns, &[vec![Some(b"5".as_slice()); count]], Form::Json).unwrap();
        }
    }

    /// The server writes its answers to the first statements before it reads the last ones, and little fits between the two.
    #[tokio::test]
    async fn a_long_text_is_written_while_its_answers_are_read() {
        let (mut ours, mut theirs) = tokio::io::duplex(64);
        let server = tokio::spawn(async move {
            theirs.write_all(&[7; 100_000]).await.unwrap();
            let mut got = vec![0; 100_000];
            theirs.read_exact(&mut got).await.unwrap();
            got
        });
        let (sent, mut read) = (vec![9; 100_000], BytesMut::new());
        let patience = std::time::Duration::from_secs(20);
        let written = tokio::time::timeout(patience, write_long(&mut ours, &sent, &mut read)).await;
        written.expect("neither waits for the other").unwrap();
        assert!(server.await.unwrap() == sent);
        assert_eq!(read.len(), 100_000);
        // A server which goes away meanwhile is no endless wait.
        let (mut ours, theirs) = tokio::io::duplex(64);
        drop(theirs);
        assert!(write_long(&mut ours, &sent, &mut read).await.is_err());
    }

    /// An insert gives every column of the key back, as the text the server has of it : what finds the very row.
    #[test]
    fn an_insert_tells_the_whole_key_of_its_rows() {
        use bson::bson;
        let engine = PostgreSql::default();
        let am = super::super::sql::request_with(sql::schema_with(
            &["team_id", "user_id"],
            doc! { "words": "string" },
            false,
        ));
        let rows = bson!([{ "team_id": 5, "user_id": 1, "words": "a" }]);
        let insert = engine.insert_statement(&am, &rows, true).expect("a statement");
        let told = " RETURNING \"team_id\"::text AS \"team_id\", \"user_id\"::text AS \"user_id\"";
        assert!(insert.statement.sql.ends_with(told), "{}", insert.statement.sql);
        // Without a key : every column, for the answer.
        let am = super::super::sql::request_with(doc! { "properties": { "words": "string" } });
        let insert = engine.insert_statement(&am, &bson!({ "words": "a" }), true).expect("a statement");
        assert!(insert.statement.sql.ends_with(") RETURNING *"), "{}", insert.statement.sql);

        // A number is one as far as JavaScript holds it ; a text is one whatever it says.
        let mut schema = sql::schema_with(&["id"], Document::new(), true);
        let key = ["id".to_owned()];
        let written = |ids: &[&str]| Written {
            rows: ids.iter().map(|id| bson!({ "id": (*id) })).collect(),
            ..Written::default()
        };
        let rows = bson!([{}, {}]);
        let found = engine.found_by(&written(&["7", "288230376151711747"]), &Made::of(&rows, Some(&schema), &key));
        let large = Some(doc! { "id": "288230376151711747" });
        assert_eq!(found, FoundBy::in_order(vec![Some(doc! { "id": 7 }), large]));
        schema.insert("properties", doc! { "id": { "__type": "string", "isPrimaryKey": true } });
        let found = engine.found_by(&written(&["7", "07"]), &Made::of(&rows, Some(&schema), &key));
        assert_eq!(found.rows, [Some(doc! { "id": "7" }), Some(doc! { "id": "07" })]);
    }

    #[test]
    fn the_names_of_a_statement_of_the_catalog_are_its_values_or_stand_between_quotes() {
        use crate::engine::quotes::{self, POSTGRESQL};

        assert!(STATS.ends_with(
            " FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace \
             WHERE n.nspname = $1 AND c.relname = $2 AND c.relkind IN ('r', 'p')"
        ));
        assert!(STATS.starts_with(
            "SELECT CASE WHEN c.reltuples < 0 THEN NULL ELSE c.reltuples::bigint END AS row_count, pg_table_size(c.oid) "
        ));
        // The places of the values of the statements which are asked with a schema and a table.
        for sql in [STATS, COLUMNS, KEYS, INDEX_FIELDS] {
            let mut places = quotes::places(sql, "$", POSTGRESQL);
            places.sort_unstable();
            places.dedup();
            assert_eq!(places, [1, 2], "{sql}");
        }
        assert_eq!(
            rows_up_to_statement("public", "orders", 0),
            r#"SELECT COUNT(*) AS row_count FROM (SELECT 1 FROM "public"."orders" LIMIT 1) AS am_bounded"#
        );
        // What the statement did : `"{schema}"."{name}"`, with the names as they came.
        assert_eq!(
            rows_up_to_statement("public", r#"orders" WHERE true --"#, 5),
            r#"SELECT COUNT(*) AS row_count FROM (SELECT 1 FROM "public"."orders"" WHERE true --" LIMIT 5) AS am_bounded"#
        );
    }

    proptest::proptest! {
        #![proptest_config(crate::engine::quotes::cases())]

        /// What a caller names is a quoted name of a statement of the catalog, whatever it holds : the SQL of the
        /// statement is the SQL it has for plain names, and the names are read back as they were given.
        #[test]
        fn what_a_caller_names_is_a_quoted_name_of_a_statement_of_the_catalog(
            schema in crate::engine::quotes::part(),
            table in crate::engine::quotes::part(),
            index in crate::engine::quotes::name(),
        ) {
            use crate::engine::quotes::{self, POSTGRESQL};

            let (s, t, i) = ("plain_schema", "plain_table", "plain_index");
            let named = [(s, schema.as_str()), (t, table.as_str()), (i, index.as_str())];
            let dropped = |schema: &str, index: &str| format!("DROP INDEX {}.{};", quoted(schema), quoted(index));
            for (made, plain) in [
                (rows_up_to_statement(&schema, &table, 9), rows_up_to_statement(s, t, 9)),
                (dropped(&schema, &index), dropped(s, i)),
            ] {
                quotes::holds(&made, &plain, &named, POSTGRESQL);
            }
        }

        /// The statement which makes an index, with every word there is and names by chance : it is the statement
        /// of the plain names.
        #[test]
        fn what_a_request_for_an_index_names_is_a_quoted_name_of_its_statement(
            schema in crate::engine::quotes::part(),
            table in crate::engine::quotes::part(),
            index in crate::engine::quotes::name(),
            field in crate::engine::quotes::name(),
            order in crate::engine::quotes::written(&["", "ASC", "DESC"]),
            nulls in crate::engine::quotes::written(&["", "NULLS LAST", "NULLS FIRST"]),
            kind in crate::engine::quotes::written(&["", "btree", "hash", "gist", "gin", "spgist", "brin"]),
        ) {
            use crate::engine::quotes::{self, POSTGRESQL};

            let plain = ["plain_schema", "plain_table", "plain_index", "plain_field"];
            let names = [schema.as_str(), table.as_str(), index.as_str(), field.as_str()];
            let made = create_statement(&index_request(names, &order, &nulls, &kind), true);
            let of_plain = create_statement(&index_request(plain, order.trim(), nulls.trim(), kind.trim()), true);
            let (Ok(made), Ok(of_plain)) = (made, of_plain) else { panic!("a word there is was refused") };
            let named: Vec<(&str, &str)> = plain.into_iter().zip(names).collect();
            quotes::holds(&made, &of_plain, &named, POSTGRESQL);
        }
    }

    /// Scripts on a server (`AM_TEST_POSTGRESQL`, a scratch one) : a database made by the statements of the panel,
    /// then the checks every engine passes, and a script which makes all of its tables or none
    /// ([`crate::engine::script::live`]). The database is removed.
    #[tokio::test]
    async fn on_a_server_scripts_make_a_database_and_the_tables_of_designs() {
        use crate::engine::script::{RunOptions, Statement, live, run_all};

        let Ok(server) = std::env::var("AM_TEST_POSTGRESQL") else { return };
        let pools = Pools::default();
        let admin = pools.get(&server, "postgres", 2).expect("AM_TEST_POSTGRESQL is a connection string");
        let database = format!("am_script_{}", std::process::id());
        let design = bson::doc! { "name": &database, "encoding": "UTF8", "template": "template0", "locale": "C" };
        let made = am_ddl::database::generate(am_ddl::Kind::PostgreSql, &design, "");
        assert!(made.issues.is_empty(), "{:?}", made.issues);
        let statements: Vec<Statement> = made.statements.into_iter().map(Statement::Sql).collect();
        let mut on_the_server = Script {
            connection: Connection::connect(&admin.target).await.expect("a connection"),
            pool: Arc::clone(&admin),
        };
        let report = run_all(&mut on_the_server, &statements, RunOptions::default()).await.expect("a report");
        assert_eq!(report.first_error(), None);
        on_the_server.connection.close();
        // The connection string names the database of the server : the new one replaces it.
        let (base, _) = server.rsplit_once('/').expect("a database in the connection string");
        let pool = pools.get(&format!("{base}/{database}"), "", 2).expect("a pool");
        let mut session = Script {
            connection: Connection::connect(&pool.target).await.expect("a connection to the new database"),
            pool: Arc::clone(&pool),
        };
        // The catalog is asked the way the designer asks it (`SqlDriver::rows`).
        let ask = async |sql: String| {
            let found = rows(&pool, &sql, &[], true).await.expect("the catalog");
            let found = objects(found, local_to_utc).expect("rows");
            found.into_iter().filter_map(|row| row.as_document().cloned()).collect::<Vec<bson::Document>>()
        };
        live::opens_tables_whose_indexes_have_the_names_of_constraints(
            &mut session,
            am_ddl::Kind::PostgreSql,
            &database,
            &ask,
        )
        .await;
        crate::engine::table_edits::edits_every_part_of_a_table(
            &mut session,
            am_ddl::Kind::PostgreSql,
            &database,
            &ask,
        )
        .await;
        crate::engine::table_edits::opens_what_postgresql_18_adds(&mut session, &database, &ask).await;
        live::edits_tables(&mut session, am_ddl::Kind::PostgreSql, &database, ask).await;
        live::makes_tables(&mut session, am_ddl::Kind::PostgreSql).await;
        assert_eq!(
            live::every_type(&mut session, am_ddl::Kind::PostgreSql).await,
            Vec::<String>::new(),
            "PostgreSQL 14+ takes every type"
        );
        live::all_or_nothing(
            &mut session,
            am_ddl::Kind::PostgreSql,
            "SELECT to_regclass('public.made_then_taken_back')::text AS t",
        )
        .await;
        session.connection.close();
        rows(&admin, &format!("drop database {database} with (force)"), &[], false)
            .await
            .expect("the database is removed");
    }

    /// The statements of the catalog on a server (`AM_TEST_POSTGRESQL=postgres://postgres:password@127.0.0.1:5432/postgres`,
    /// a scratch one : a schema is made on it and removed). A schema, a table, a field and an index are found by
    /// their names whatever the names hold, and a name which reads as SQL is the name of nothing : it finds
    /// nothing, and nothing else is run.
    #[tokio::test]
    async fn on_a_server_the_statements_of_the_catalog_find_what_is_named_and_run_nothing_else() {
        let Ok(server) = std::env::var("AM_TEST_POSTGRESQL") else { return };
        let pools = Pools::default();
        let pool = pools.get(&server, "postgres", 2).expect("AM_TEST_POSTGRESQL is a connection string");
        let schema = format!("am_{}_a'b\"c\\", std::process::id());
        let (table, field, index) = ("t'a\"b\\", "na'me\"\\", "ix'\"\\");
        let ask = async |sql: String, values: Vec<Option<String>>| {
            let found = rows(&pool, &sql, &values, false).await.unwrap_or_else(|thrown| panic!("{sql} : {thrown:?}"));
            objects(found, local_to_utc).expect("rows of the catalog")
        };
        let number = |rows: &[Bson], name: &str| {
            catalog::stat_number(rows.first().and_then(Bson::as_document).and_then(|row| row.get(name)))
        };
        let named = vec![Some(schema.clone()), Some(table.to_owned())];
        let of = format!("{}.{}", quoted(&schema), quoted(table));
        ask(format!("create schema {}", quoted(&schema)), Vec::new()).await;
        ask(format!("create table {of} (id int primary key, {} varchar(20))", quoted(field)), Vec::new()).await;
        ask(format!("insert into {of} (id) values (1), (2), (3)"), Vec::new()).await;

        let stats = ask(STATS.to_owned(), named.clone()).await;
        assert_eq!(stats.len(), 1);
        assert_eq!(number(&stats, "index_count"), Some(1.0));
        for (limit, counted) in [(2, 2.0), (100, 3.0)] {
            let found = ask(rows_up_to_statement(&schema, table, limit), Vec::new()).await;
            assert_eq!(number(&found, "row_count"), Some(counted));
        }
        let columns = ask(COLUMNS.to_owned(), named.clone()).await;
        let mut found: Vec<&str> = columns.iter().map(|column| catalog::text(column, "column_name")).collect();
        found.sort_unstable();
        assert_eq!(found, ["id", field]);
        let request = doc! {
            "name": index, "databaseNameEnv": "postgres", "collectionName": format!("{schema}.{table}"),
            "fields": [{ "fieldName": field, "indexOrderPostgreSQL": "desc", "indexNullOrderPostgreSQL": "nulls first" }],
            "indexTypePostgreSQL": "BTREE", "isUniqueIndexPostgreSQL": true,
        };
        ask(create_statement(&request, false).expect("words there are"), Vec::new()).await;
        let fields = ask(INDEX_FIELDS.to_owned(), named.clone()).await;
        let methods = ask(INDEX_METHODS.to_owned(), Vec::new()).await;
        let found = indexes_of(&fields, &methods);
        assert!(found.iter().any(|found| found.name == index && found.unique), "{found:?}");
        assert_eq!(number(&ask(STATS.to_owned(), named.clone()).await, "index_count"), Some(2.0));

        for name in ["' OR '1'='1", "\\", "\\' OR 1=1 -- ", "x'; DROP SCHEMA public CASCADE; -- ", "$1"] {
            let unknown = vec![Some(name.to_owned()), Some(name.to_owned())];
            assert!(ask(STATS.to_owned(), unknown.clone()).await.is_empty(), "{name}");
            assert!(
                ask(STATS.to_owned(), vec![Some(schema.clone()), Some(name.to_owned())]).await.is_empty(),
                "{name}"
            );
            assert!(ask(COLUMNS.to_owned(), unknown).await.is_empty(), "{name}");
            // The table of a count is a name : the server knows no table of that name.
            assert!(rows(&pool, &rows_up_to_statement(&schema, name, 5), &[], true).await.is_err(), "{name}");
        }
        // The table is as it was.
        assert_eq!(number(&ask(rows_up_to_statement(&schema, table, 100), Vec::new()).await, "row_count"), Some(3.0));
        ask(format!("drop schema {} cascade", quoted(&schema)), Vec::new()).await;
    }

    #[test]
    fn the_words_of_a_request_for_an_index_are_words_there_are_or_refused() {
        use crate::engine::quotes::NO_WORDS;

        let plain = ["plain_schema", "plain_table", "plain_index", "plain_field"];
        assert_eq!(
            create_statement(&index_request(["sales", "orders", "ix", "at"], " desc ", "nulls first", "GIN"), false)
                .ok()
                .as_deref(),
            Some(
                r#"CREATE INDEX "ix" ON "sales"."orders" USING gin ( "at" DESC NULLS FIRST,"plain_other" ASC NULLS LAST )"#
            )
        );
        for word in NO_WORDS {
            for (order, nulls, kind, what, known) in [
                (word, "", "", "order", "ASC, DESC"),
                ("ASC", word, "", "null order", "NULLS LAST, NULLS FIRST"),
                ("ASC", "NULLS LAST", word, "type", "btree, hash, gist, gin, spgist, brin"),
            ] {
                assert_eq!(
                    create_statement(&index_request(plain, order, nulls, kind), true),
                    Err(Thrown::bad_request(format!("Index {what} '{word}' is not one of {known}."))),
                    "{what} : {word}"
                );
            }
        }
    }

    /// The fields as the system API answers them : without what is their own business.
    fn answered(mut fields: Vec<Document>) -> Vec<Document> {
        for field in &mut fields {
            for name in catalog::NOT_ANSWERED {
                field.remove(name);
            }
        }
        fields
    }

    #[test]
    fn a_column_of_a_type_of_its_own_names_that_type() {
        let column = |name: &str, kind: &str, udt: &str| bson!({ "column_name": name, "data_type": kind, "udt_name": udt, "is_identity": "NO", "is_nullable": "YES" });
        let fields = fields_of(
            &[column("geom", "USER-DEFINED", "geometry"), column("title", "character varying", "varchar")],
            &[],
            &[],
        );
        assert_eq!(fields[0].get_str("udtName").ok(), Some("geometry"));
        assert_eq!(
            fields[0].keys().position(|key| key == "udtName"),
            fields[0].keys().position(|key| key == "originalDBType").map(|at| at + 1)
        );
        assert_eq!(fields[1].get("udtName"), None);
        let geometry = indexes::Column::of_field(&fields[0]).expect("a column");
        assert_eq!(PostgreSql::default().unindexable(&geometry).as_deref(), Some("geometry needs a GiST index"));
    }

    #[test]
    fn the_fields_of_a_table_come_from_its_columns_its_keys_and_what_they_refer_to() {
        let column = |name: &str, kind: &str, nullable: &str, identity: &str, default: Bson, length: Bson| {
            bson!({
                "table_schema": "public", "table_name": "orders", "column_name": name, "data_type": kind,
                "is_nullable": nullable, "is_identity": identity, "column_default": default,
                "character_maximum_length": length,
            })
        };
        let columns = vec![
            column("order_id", "integer", "NO", "NO", bson!("nextval('orders_order_id_seq'::regclass)"), Bson::Null),
            column("ticket", "bigint", "NO", "YES", Bson::Null, Bson::Null),
            column("customer_id", "integer", "NO", "NO", Bson::Null, Bson::Null),
            column("shop_id", "integer", "YES", "NO", Bson::Null, Bson::Null),
            column("code", "character varying", "YES", "NO", bson!("'x'::character varying"), bson!(20)),
            column("at", "time without time zone", "YES", "NO", Bson::Null, Bson::Null),
            column("opened", "time", "YES", "NO", Bson::Null, Bson::Null),
            column("tags", "ARRAY", "YES", "NO", Bson::Null, Bson::Null),
            column("paid", "boolean", "NO", "NO", bson!("false"), Bson::Null),
        ];
        let key = |column: &str, name: &str, kind: &str| bson!({ "table_schema": "public", "column_name": column, "constraint_name": name, "constraint_type": kind });
        let keys = vec![
            key("order_id", "orders_pkey", "PRIMARY KEY"),
            key("customer_id", "orders_customer_fk", "FOREIGN KEY"),
            key("shop_id", "orders_shop_fk", "FOREIGN KEY"),
            key("code", "orders_code_key", "UNIQUE"),
        ];
        // A key of two columns is listed once per column : the later one counts. The key of `shop_id` is not
        // listed at all.
        let references = vec![
            bson!({ "constraint_name": "orders_customer_fk", "primary_table": "people", "pk_column": "id" }),
            bson!({ "constraint_name": "orders_customer_fk", "primary_table": "customers", "pk_column": "customer_id" }),
        ];
        assert_eq!(
            answered(fields_of(&columns, &keys, &references)),
            vec![
                doc! { "type": "Number", "name": "order_id", "isDBTypeSupportedByAM": true, "originalDBType": "integer", "isPrimaryKey": true, "isAutoIncrementByDB": true },
                doc! { "type": "Number", "name": "ticket", "isDBTypeSupportedByAM": true, "originalDBType": "bigint", "isAutoIncrementByDB": true, "validations": { "required": true }, "probability": 1 },
                doc! { "type": "Number", "name": "customer_id", "isDBTypeSupportedByAM": true, "originalDBType": "integer", "column": "customer_id", "validations": { "required": true }, "probability": 1 },
                doc! { "type": "Number", "name": "shop_id", "isDBTypeSupportedByAM": true, "originalDBType": "integer", "column": Bson::Undefined },
                doc! { "type": "String", "name": "code", "isDBTypeSupportedByAM": true, "originalDBType": "character varying", "validations": { "maxLength": 20 } },
                doc! { "type": "Date", "name": "at", "isDBTypeSupportedByAM": true, "originalDBType": "time without time zone" },
                doc! { "type": "String", "name": "opened", "isDBTypeSupportedByAM": true, "originalDBType": "time" },
                doc! { "type": "Array", "name": "tags", "isDBTypeSupportedByAM": true, "originalDBType": "ARRAY" },
                doc! { "type": "Boolean", "name": "paid", "isDBTypeSupportedByAM": true, "originalDBType": "boolean", "validations": { "required": true }, "probability": 1 },
            ]
        );
        // The table a key refers to is named with the schema of the key.
        let fields = fields_of(&columns, &keys, &references);
        assert_eq!(fields[2].get_str("table").ok(), Some("public.customers"));
        assert_eq!(fields[2].get_str("collection").ok(), Some("public.customers"));
        assert_eq!(fields[3].get_str("table").ok(), Some("public.undefined"));
    }

    /// A key of two columns refers to a key of two columns : each column to the column at its place, in the schema of
    /// the table it refers to. A column of the primary key which is also a column of a foreign key says both.
    #[test]
    fn each_column_of_a_foreign_key_of_several_columns_refers_to_its_own_column() {
        let column = |name: &str| bson!({ "table_schema": "sales", "table_name": "lines", "column_name": name, "data_type": "integer", "is_nullable": "NO", "is_identity": "NO" });
        let columns = vec![column("order_id"), column("line_no"), column("product_id")];
        let key = |column: &str, name: &str, kind: &str| bson!({ "table_schema": "sales", "column_name": column, "constraint_name": name, "constraint_type": kind });
        let keys = vec![
            key("order_id", "fk_order", "FOREIGN KEY"),
            key("line_no", "fk_order", "FOREIGN KEY"),
            key("order_id", "lines_pkey", "PRIMARY KEY"),
            key("line_no", "lines_pkey", "PRIMARY KEY"),
            key("product_id", "fk_product", "FOREIGN KEY"),
        ];
        let reference = |fk: &str, name: &str, schema: &str, table: &str, pk: &str| bson!({ "constraint_name": name, "fk_column": fk, "foreign_table": "lines", "primary_schema": schema, "primary_table": table, "pk_column": pk });
        let references = vec![
            reference("order_id", "fk_order", "sales", "order_parts", "order_no"),
            reference("line_no", "fk_order", "sales", "order_parts", "part_no"),
            reference("product_id", "fk_product", "catalog", "products", "id"),
        ];
        let fields = fields_of(&columns, &keys, &references);
        let said: Vec<(Option<bool>, Option<&str>, Option<&str>)> = fields
            .iter()
            .map(|field| {
                (field.get_bool("isPrimaryKey").ok(), field.get_str("table").ok(), field.get_str("column").ok())
            })
            .collect();
        assert_eq!(
            said,
            [
                (Some(true), Some("sales.order_parts"), Some("order_no")),
                (Some(true), Some("sales.order_parts"), Some("part_no")),
                (None, Some("catalog.products"), Some("id")),
            ]
        );
    }

    #[test]
    fn the_indexes_of_a_table_come_from_the_fields_of_its_indexes() {
        let field = |index: &str, column: &str, unique: bool, order: &str| bson!({ "table_name": "orders", "index_name": index, "column_name": column, "is_unique": unique, "sort_order": order });
        let fields = vec![
            field("ix_both", "status", false, "ASC"),
            field("ix_both", "at", false, "DESC"),
            field("orders_pkey", "order_id", true, "ASC"),
            field("42", "n", false, "ASC"),
        ];
        let methods = vec![
            bson!({ "index_name": "ix_both", "index_type": "hash" }),
            bson!({ "index_name": "orders_pkey", "index_type": "btree" }),
            bson!({ "index_name": "ix_both", "index_type": "btree" }),
        ];
        let listed: Vec<Document> = indexes_of(&fields, &methods).iter().map(Index::to_document).collect();
        assert_eq!(
            listed,
            vec![
                doc! { "name": "42", "key": { "n": 1 }, "unique": false },
                doc! { "name": "ix_both", "key": { "status": 1, "at": -1 }, "unique": false, "method": "btree" },
                doc! { "name": "orders_pkey", "key": { "order_id": 1 }, "unique": true, "method": "btree" },
            ]
        );
    }

    #[test]
    fn an_index_is_made_by_a_statement_in_the_words_of_postgresql() {
        let engine = PostgreSql::default();
        let mut request = doc! { "name": "ix_one", "databaseNameEnv": "inventory", "collectionName": "public.orders" };
        let mut fields = Vec::new();
        for (name, order, nulls_first) in [("status", "ASC", false), ("at", "DESC", true)] {
            let mut field = doc! { "fieldName": name };
            engine.index_field(order, nulls_first, &mut field);
            fields.push(Bson::Document(field));
        }
        request.insert("fields", fields);
        let wanted = |unique: bool, kind: &str| Wanted {
            name: String::new(),
            fields: Vec::new(),
            unique,
            kind: kind.to_owned(),
            method: String::new(),
            condition: None,
        };
        assert_eq!(engine.index_kind(&wanted(false, ""), &mut request), Ok(()));
        assert_eq!(
            create_statement(&request, false).ok().as_deref(),
            Some(
                r#"CREATE INDEX "ix_one" ON "public"."orders" USING btree ( "status" ASC NULLS LAST,"at" DESC NULLS FIRST )"#
            )
        );
        // Without blocking the writes of the table.
        assert_eq!(
            create_statement(&request, true).ok().as_deref(),
            Some(
                r#"CREATE INDEX CONCURRENTLY "ix_one" ON "public"."orders" USING btree ( "status" ASC NULLS LAST,"at" DESC NULLS FIRST )"#
            )
        );
        assert_eq!(engine.index_kind(&wanted(true, "HASH"), &mut request), Ok(()));
        assert!(
            create_statement(&request, false)
                .is_ok_and(|made| made.starts_with(r#"CREATE UNIQUE INDEX "ix_one" ON "public"."orders" USING hash ("#))
        );
        assert!(
            create_statement(&request, true)
                .is_ok_and(|made| made.starts_with(r#"CREATE UNIQUE INDEX CONCURRENTLY "ix_one" "#))
        );
        assert_eq!(
            engine.index_kind(&wanted(false, "bitmap"), &mut request),
            Err("Index type 'bitmap' is not one of btree, hash, gist, gin, spgist, brin.".to_owned())
        );
        // An index of some rows says which.
        request.insert("where", doc! { "status": "it's", "deleted_at": Bson::Null, "paid": true });
        let made = create_statement(&request, false).expect("a statement");
        assert!(made.ends_with(r#" WHERE ("status" = 'it''s' AND "deleted_at" IS NULL AND "paid" = TRUE)"#), "{made}");
        request.insert("where", doc! { "$or": [{ "status": "OPEN" }] });
        assert!(
            create_statement(&request, false).is_err(),
            "what an index can not hold is told before the database is asked"
        );
        // A table named without its schema is not found by the statements about indexes.
        assert_eq!(parts_of("orders"), ("orders", "undefined"));
        assert_eq!(parts_of("sales.orders.old"), ("sales", "orders"));
        assert_eq!(quoted(r#"a"b"#), r#""a""b""#);
        // The words of a request stay words there are : `index_field` and `index_kind` wrote these.
        assert_eq!(NULL_ORDERS, ["NULLS LAST", "NULLS FIRST"]);
        let column = |kind: &str| indexes::Column {
            name: "c".to_owned(),
            db_type: kind.to_owned(),
            primary_key: false,
            length: None,
            udt_name: None,
        };
        assert_eq!(engine.unindexable(&column("jsonb")), None);
        assert_eq!(
            engine.unindexable(&column("json")).as_deref(),
            Some("json has no B-tree operator class (jsonb has one)")
        );
        assert_eq!(
            engine.unindexable(&column("POINT")).as_deref(),
            Some("a geometric type has no B-tree operator class")
        );
        let of_extension = |udt: &str| indexes::Column { udt_name: Some(udt.to_owned()), ..column("USER-DEFINED") };
        assert_eq!(engine.unindexable(&of_extension("geometry")).as_deref(), Some("geometry needs a GiST index"));
        assert_eq!(engine.unindexable(&of_extension("mood")), None, "an enum is held by a B-tree");
    }

    #[test]
    fn a_connection_goes_to_the_database_which_is_asked_for() {
        let pools = Pools::default();
        let of = |text: &str, database: &str| pools.get(text, database, 5).expect("a pool").target.database.clone();
        let named = "postgres://u:p@127.0.0.1:5432/inventory?sslmode=disable";
        assert_eq!(of(named, "other"), "other");
        assert_eq!(of(named, "inventory"), "inventory");
        // The one the connection string names is for who asks for none.
        assert_eq!(of(named, ""), "inventory");
        assert_eq!(of("postgres://u:p@127.0.0.1:5432", "other"), "other");
        assert_eq!(of("postgres://u:p@127.0.0.1:5432", ""), "");
    }

    #[test]
    fn a_pool_is_kept_until_the_pools_are_retired() {
        let pools = Pools::default();
        let text = "postgres://u:p@127.0.0.1:5432";
        let first = pools.get(text, "inventory", 5).expect("a pool");
        assert!(Arc::ptr_eq(&first, &pools.get(text, "inventory", 5).expect("a pool")));
        assert!(!Arc::ptr_eq(&first, &pools.get(text, "other", 5).expect("a pool")));

        // The sweep keeps a pool a statement holds, and a pool which was asked for lately ; one which nobody holds and
        // nobody asked for since goes.
        pools.sweep(Duration::from_secs(600));
        assert_eq!(pools.len(), 2);
        pools.sweep(Duration::ZERO);
        assert_eq!(pools.len(), 1, "the pool nobody holds goes, the one a statement holds stays");
        assert!(Arc::ptr_eq(&first, &pools.get(text, "inventory", 5).expect("a pool")));
        pools.retire();
        assert!(!Arc::ptr_eq(&first, &pools.get(text, "inventory", 5).expect("a pool")));
    }

    /// Connects with every connection string of the file `AMRS_PG_TLS_CASES` names (`[[label, connection
    /// string, statement], ...]`), runs the statement, and prints a line of JSON for each : the rows, or the
    /// error with the first line of its stack : what to hold against what `pg` of Node.js answers for the same cases.
    #[tokio::test]
    #[ignore = "needs servers of PostgreSQL which take TLS, and a file of cases (AMRS_PG_TLS_CASES)"]
    async fn connections_of_a_file_of_cases() {
        let path = std::env::var("AMRS_PG_TLS_CASES").expect("AMRS_PG_TLS_CASES");
        let text = std::fs::read_to_string(path).expect("the file of cases");
        let Ok(Bson::Array(cases)) = am_value::json::parse(&text) else { panic!("a list") };
        for case in cases {
            let Bson::Array(case) = case else { continue };
            let text = |at: usize| case.get(at).map(to_text).unwrap_or_default();
            let found = match Target::parse(&text(1)) {
                Err(thrown) => doc! { "thrown": format!("{thrown:?}") },
                Ok(target) => match Connection::connect(&target).await {
                    Err(failure) => doc! { "error": error_of(failure) },
                    Ok(mut connection) => {
                        let found = match connection.query(&text(2), &[]).await {
                            Ok(rows) => {
                                doc! { "rows": rows.rows.iter().map(|row| row.iter().map(|value| value.clone().map_or(Bson::Null, Bson::String)).collect::<Vec<Bson>>()).collect::<Vec<Vec<Bson>>>() }
                            }
                            Err(failure) => doc! { "error": error_of(failure) },
                        };
                        connection.close();
                        found
                    }
                },
            };
            println!("{}", am_value::json::to_string(&Bson::Document(doc! { "case": text(0), "found": found })));
        }

        fn error_of(failure: Failure) -> Document {
            let Thrown::Exception(exception) = exception(failure) else { return doc! { "other": true } };
            let mut error = super::super::sql::error_as_it_is(&exception);
            let first = exception.stack.as_deref().unwrap_or_default().lines().next().unwrap_or_default().to_owned();
            error.insert("stack", first);
            error
        }
    }

    #[test]
    fn a_connection_string_is_read() {
        let target = Target::parse("postgres://postgres:p@ss/w#rd@127.0.0.1:5433/inventory").expect("a target");
        assert_eq!(
            target,
            Target {
                host: "127.0.0.1".to_owned(),
                port: 5433,
                user: "postgres".to_owned(),
                password: "p@ss/w#rd".to_owned(),
                database: "inventory".to_owned(),
                tls: Tls::default(),
            }
        );
        let target = Target::parse("postgresql://user:secret@db.local").expect("a target");
        assert_eq!((target.port, target.database.as_str()), (5432, ""));
        assert!(Target::parse("postgres://u:p@h/db?sslmode=require").expect("a target").tls.is_on());
        assert!(!Target::parse("postgres://u:p@h/db?sslmode=disable").expect("a target").tls.is_on());
        assert!(Target::parse("nonsense").is_err());
    }
}

/// Requests run as the role of their caller : the policies of PostgreSQL decide what the APIs of an instance read and
/// write. The live test needs a database with Supabase's roles and its `auth.uid()` (`AM_TEST_SUPABASE_DB`).
#[cfg(test)]
mod caller_tests {
    use std::sync::Arc;

    use bson::{Bson, doc};

    use super::*;

    fn request(instance: bson::Document, auth: bson::Document) -> AmData {
        let user = doc! { "_id": bson::oid::ObjectId::new(), "apiPath": "shop" };
        let mut common = crate::request::Common::of_account(Arc::new(user));
        common.auth = auth;
        AmData {
            common,
            kind: crate::consts::InstanceApi { kind: crate::consts::InstanceApiKind::Query, schema: false },
            schema: None,
            instance: Arc::new(instance),
            engine: Arc::new(PostgreSql::default()),
            deep_errors: Vec::new(),
            to_caller: false,
            to_code: false,
            rendered: None,
            fills: crate::instance::fills::Fills::default(),
        }
    }

    #[test]
    fn a_request_runs_as_its_caller_when_the_instance_asks_for_it() {
        let claims = doc! { "sub": "u1", "role": "authenticated", "email": "a@b.c" };
        let on = doc! { "name": "db", "type": "POSTGRE_SQL_DB", "rowLevelSecurity": { "enabled": true } };
        let caller = Caller::of(&request(on.clone(), doc! { "authSupabase": claims.clone() })).expect("a caller");
        assert_eq!(caller.role, "authenticated");
        let read: serde_json::Value = serde_json::from_str(&caller.claims).unwrap();
        assert_eq!(read["sub"], "u1");
        // Claims without a role are the ones of anon.
        let anonymous = Caller::of(&request(on.clone(), doc! { "authSupabase": { "ref": "x" } })).expect("a caller");
        assert_eq!(anonymous.role, "anon");
        // No claims : the role of the connection (an API user's token, the admin panel, API Maker itself).
        assert_eq!(Caller::of(&request(on, doc! { "authAMUser": { "name": "app" } })), None);
        // An instance which does not ask for it, or asks with it off.
        let off = doc! { "name": "db", "type": "POSTGRE_SQL_DB", "rowLevelSecurity": { "enabled": false } };
        assert_eq!(Caller::of(&request(off, doc! { "authSupabase": claims.clone() })), None);
        assert_eq!(Caller::of(&request(doc! { "name": "db" }, doc! { "authSupabase": claims })), None);
        // The claims of another provider, when the instance names it.
        let other = doc! { "name": "db", "rowLevelSecurity": { "enabled": true, "claimsFrom": "authCustom" } };
        let caller = Caller::of(&request(other, doc! { "authCustom": { "role": "reader" } })).expect("a caller");
        assert_eq!(caller.role, "reader");
    }

    #[tokio::test]
    async fn the_policies_decide_what_a_caller_reads_and_writes() {
        let Ok(url) = std::env::var("AM_TEST_SUPABASE_DB") else { return };
        let pool = Pools::default().get(&url, "postgres", 4).expect("a pool");
        let table = format!("am_rls_{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
        let (one, two) = (uuid::Uuid::new_v4().to_string(), uuid::Uuid::new_v4().to_string());
        let setup = format!(
            "CREATE TABLE public.{table} (id int PRIMARY KEY, owner uuid, title text);
             ALTER TABLE public.{table} ENABLE ROW LEVEL SECURITY;
             CREATE POLICY own_rows ON public.{table} FOR SELECT TO authenticated USING (owner = auth.uid());
             CREATE POLICY own_inserts ON public.{table} FOR INSERT TO authenticated WITH CHECK (owner = auth.uid());
             GRANT SELECT, INSERT ON public.{table} TO anon, authenticated;
             INSERT INTO public.{table} VALUES (1, '{one}', 'of one'), (2, '{two}', 'of two');"
        );
        rows(&pool, &setup, &[], false).await.expect("the table");
        let caller = |sub: &str, role: &str| Caller {
            role: role.to_owned(),
            claims: serde_json::json!({ "sub": sub, "role": role }).to_string(),
        };
        let titles = |found: Rows| -> Vec<String> {
            found.rows.iter().filter_map(|row| row.first().cloned().flatten()).collect()
        };
        let select = format!("SELECT title FROM public.{table} ORDER BY id");
        let found = as_caller(Arc::clone(&pool), &caller(&one, "authenticated"), &select, &[], Theirs::default())
            .await
            .expect("read");
        assert_eq!(titles(found), ["of one"], "its own row only");
        let found =
            as_caller(Arc::clone(&pool), &caller("", "anon"), &select, &[], Theirs::default()).await.expect("read");
        assert!(found.rows.is_empty(), "no policy lets anon read");
        // The connection's own role still reads every row : the requests without claims.
        assert_eq!(titles(rows(&pool, &select, &[], true).await.expect("read")).len(), 2);
        // A row a policy refuses is not written, as PostgREST answers it.
        let insert = format!("INSERT INTO public.{table} VALUES ($1, $2::uuid, 'x') RETURNING id");
        let values = [Bson::Int32(3), Bson::String(two.clone())];
        let refused =
            as_caller(Arc::clone(&pool), &caller(&one, "authenticated"), &insert, &values, Theirs::default()).await;
        let said = format!("{refused:?}");
        assert!(said.contains("42501") && said.contains("row-level security"), "{said}");
        let values = [Bson::Int32(3), Bson::String(one.clone())];
        let made = as_caller(Arc::clone(&pool), &caller(&one, "authenticated"), &insert, &values, Theirs::default())
            .await
            .expect("written");
        assert_eq!(made.affected, 1);
        // Nothing of the caller stays on the connection : the next statement without claims sees every row again.
        assert_eq!(titles(rows(&pool, &select, &[], true).await.expect("read")).len(), 3);
        rows(&pool, &format!("DROP TABLE public.{table}"), &[], false).await.expect("dropped");
    }
}

#[cfg(test)]
#[path = "pg_statements_live_tests.rs"]
mod statements_live_tests;

#[cfg(test)]
#[path = "pg_settings_live_tests.rs"]
mod settings_live_tests;

#[cfg(test)]
#[path = "pg_functions_live_tests.rs"]
mod functions_live_tests;
