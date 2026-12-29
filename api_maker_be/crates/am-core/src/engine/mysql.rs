//! The MySQL and MariaDB servers of the instances.
//!
//! A statement is sent as text, with its values written into it (`am_sql::mysql::format`), and the rows come back
//! as text : that is how the driver of the Node.js backend (`mysql2`, `connection.query`) talks to the server,
//! and what a column becomes in an answer follows from it. A `DECIMAL` is a text, a `DATETIME` is a moment in the
//! time zone of the process, a `BIGINT` is a number as far as a number of JavaScript holds it.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use am_value::js::date::{self, date_of_parts, local_to_utc};
use am_value::js::value::{as_number, is_truthy};
use am_value::json5::number_value;
use bson::{Bson, Document, doc};
use mysql_async::consts::ColumnType;
use mysql_async::prelude::Queryable as _;
use mysql_async::{Column, OptsBuilder, PoolConstraints, PoolOpts, Value};

use am_sql::{Built, Dialect};
use am_value::js::date::utc_to_local;
use am_value::json::raw::Form;
use futures_util::future::BoxFuture;

use super::catalog::{self, Catalog, SqlField};
use super::columns::{self, Columns, Holds, Remembered};
use super::index_condition::{Values, quoted_text};
use super::indexes::{self, Index, Wanted};
use super::mongo::encode_password;
use super::mysql_places::{Databases, Goes, Going};
use super::places::PlacesOf;
use super::script;
use super::sql::{self, FoundBy, Insert, Inserted, Made, SqlDriver, Write, error_as_it_is};
use super::{Engine, Family, Kind, Store, connection_string, max_connections};
use crate::app::App;
use crate::error::{Exception, Outcome, ResponseError, Thrown};
use crate::instance::schema;
use crate::request::{AmData, Sender};
use crate::response::Rendered;
use crate::rows::{self, Bunch, Bunches};
use crate::written::{Said, Written};

/// What every connection of a pool runs when it is made, and after a reset. `am_sql::mysql::format` writes values into
/// the text of a statement and escapes a quote with a backslash : on a server which runs with `NO_BACKSLASH_ESCAPES`
/// a backslash is no escape, the quote would end the text, and what follows it would be SQL.
const BACKSLASH_ESCAPES: &str = "SET SESSION sql_mode = REPLACE(@@SESSION.sql_mode, 'NO_BACKSLASH_ESCAPES', '')";

/// The character set which says : bytes, not text.
const BINARY_CHARSET: u16 = 63;

/// What is known of MySQL without its driver.
pub const MYSQL: Kind = Kind {
    name: "MYSQL_DB",
    family: Family::Sql,
    default_schema: None,
    longest_index_name: 64,
    tells_table_changes: true,
};

/// What is known of MariaDB without its driver.
pub const MARIADB: Kind = Kind {
    name: "MARIA_DB",
    family: Family::Sql,
    default_schema: None,
    longest_index_name: 64,
    tells_table_changes: true,
};

/// MySQL and MariaDB, and what speaks like them (TiDB, Percona) : one driver, two dialects.
#[derive(Debug)]
pub struct MySql {
    kind: Kind,
    dialect: Dialect,
    /// The errors of the database are answered in the words API Maker has for them (`getErrorObjectMySQL`),
    /// not as the driver gives them.
    own_errors: bool,
    pools: Pools,
    /// What the catalogs said of the columns of tables a statement writes lists and objects into
    /// ([`super::columns`]).
    columns: Remembered,
    /// Whether a table has a trigger which runs before a row is inserted, as its catalog said.
    triggers: Remembered<bool>,
}

impl MySql {
    /// MySQL. A connection nothing used for `unused` is closed.
    #[must_use]
    pub fn for_mysql(unused: Duration) -> Self {
        Self {
            kind: MYSQL,
            dialect: Dialect::MYSQL,
            own_errors: true,
            pools: Pools::new(unused),
            columns: Remembered::default(),
            triggers: Remembered::default(),
        }
    }

    /// MariaDB. A connection nothing used for `unused` is closed.
    #[must_use]
    pub fn for_mariadb(unused: Duration) -> Self {
        Self {
            kind: MARIADB,
            dialect: Dialect::MARIADB,
            own_errors: false,
            pools: Pools::new(unused),
            columns: Remembered::default(),
            triggers: Remembered::default(),
        }
    }

    async fn pool(&self, app: &App, am: &AmData) -> Outcome<Pool> {
        self.pools.get(&connection_string(app, am).await?, max_connections(am))
    }

    /// The columns of the table of a request which hold vectors, shapes, bytes or JSON values, as its catalog
    /// says, kept for a while ([`Remembered`]).
    async fn columns_of(&self, app: &App, am: &AmData) -> Outcome<Arc<Columns>> {
        let (database, table) = (am.common.base_param("dbUser"), am.common.base_param("collection"));
        let key = columns::key_of(&connection_string(app, am).await?, database, table);
        self.columns
            .of(key, || async {
                let pool = self.pool(app, am).await?;
                let named = [Bson::String(database.to_owned()), Bson::String(table.to_owned())];
                let sql = am_sql::mysql::format(
                    "select * from information_schema.COLUMNS where TABLE_SCHEMA = ? and TABLE_NAME = ?;",
                    &named,
                    utc_to_local,
                );
                let found = rows(&pool, &sql).await?;
                let mut held = columns_of(&found);
                // MariaDB keeps JSON in a `LONGTEXT` it checks with `json_valid` : its catalog of checks says which.
                let texts: Vec<&str> = found
                    .iter()
                    .filter(|row| catalog::text(row, "DATA_TYPE").eq_ignore_ascii_case("longtext"))
                    .map(|row| catalog::text(row, "COLUMN_NAME"))
                    .collect();
                if !texts.is_empty() && self.kind.name == MARIADB.name {
                    let sql = am_sql::mysql::format(
                        "select CHECK_CLAUSE from information_schema.CHECK_CONSTRAINTS \
                         where CONSTRAINT_SCHEMA = ? and TABLE_NAME = ?;",
                        &named,
                        utc_to_local,
                    );
                    // A server without that catalog has no checks.
                    let checks = rows(&pool, &sql).await.unwrap_or_default();
                    for name in texts {
                        if checks.iter().any(|row| catalog::text(row, "CHECK_CLAUSE") == json_check(name)) {
                            held.insert(name.to_owned(), Holds::Json);
                        }
                    }
                }
                // MariaDB says the system of coordinates of a shape in a catalog of its own; MySQL in `SRS_ID`.
                let shapes = held.values().any(|holds| matches!(holds, Holds::Shape(..)));
                if shapes && self.kind.name == MARIADB.name {
                    let sql = am_sql::mysql::format(
                        "select G_GEOMETRY_COLUMN, SRID from information_schema.GEOMETRY_COLUMNS \
                         where G_TABLE_SCHEMA = ? and G_TABLE_NAME = ?;",
                        &named,
                        utc_to_local,
                    );
                    // A server without that catalog keeps its shapes in the system 0.
                    for row in rows(&pool, &sql).await.unwrap_or_default() {
                        let name = catalog::text(&row, "G_GEOMETRY_COLUMN");
                        let srid = catalog::value(&row, "SRID");
                        if let (Some(Holds::Shape(shape, _)), Some(srid)) = (held.get(name).copied(), srid_of(&srid)) {
                            held.insert(name.to_owned(), Holds::Shape(shape, srid));
                        }
                    }
                }
                Ok(held)
            })
            .await
    }
}

impl MySql {
    /// The column of the table of a request which its database counts, as its catalog says : asked for a table whose schema
    /// marks none, when a row comes without its key. A catalog which can not be read leaves it unknown.
    async fn counted_column(&self, app: &App, am: &AmData) -> Option<String> {
        match self.columns_of(app, am).await {
            Ok(held) => held.iter().find(|(_, holds)| **holds == Holds::Counted).map(|(name, _)| name.clone()),
            Err(thrown) => {
                tracing::debug!(?thrown, "the column a table counts could not be asked for");
                None
            }
        }
    }

    /// The vectors of the table of a request, which MariaDB sends as bytes : known from its catalog. MySQL says a
    /// vector is one itself, and a catalog which can not be read leaves the vectors bytes : a read never fails for
    /// them.
    async fn vectors(&self, app: &App, am: &AmData) -> Vectors {
        if self.kind.name != MARIADB.name || am.common.base_param("collection").is_empty() {
            return Vectors::default();
        }
        match self.columns_of(app, am).await {
            Ok(held) if held.values().any(|holds| *holds == Holds::Vector) => Vectors {
                tables: vec![(
                    am.common.base_param("dbUser").to_owned(),
                    am.common.base_param("collection").to_owned(),
                    held,
                )],
            },
            Ok(_) => Vectors::default(),
            Err(thrown) => {
                tracing::debug!(?thrown, "the vectors of a table of MariaDB could not be asked for");
                Vectors::default()
            }
        }
    }
}

/// The columns of a table which hold vectors, shapes, bytes or JSON values, from its rows of
/// `information_schema.COLUMNS`.
fn columns_of(found: &[Bson]) -> Columns {
    let mut held = Columns::new();
    for row in found {
        let name = catalog::text(row, "COLUMN_NAME");
        if catalog::text(row, "EXTRA").to_ascii_lowercase().contains("auto_increment") {
            held.insert(name.to_owned(), Holds::Counted);
            continue;
        }
        let data_type = catalog::text(row, "DATA_TYPE").to_ascii_lowercase();
        let holds = match data_type.as_str() {
            "vector" => Holds::Vector,
            "json" => Holds::Json,
            "datetime" | "timestamp" => Holds::Moment,
            "binary" | "varbinary" | "tinyblob" | "blob" | "mediumblob" | "longblob" | "bit" => Holds::Bytes,
            other => match columns::Shape::of_type(other) {
                Some(shape) => Holds::Shape(shape, srid_of(&catalog::value(row, "SRS_ID")).unwrap_or(0)),
                None => continue,
            },
        };
        held.insert(name.to_owned(), holds);
    }
    held
}

/// The check MariaDB keeps a column of JSON with, as its catalog says it : `json_valid(`doc`)`.
fn json_check(name: &str) -> String {
    format!("json_valid(`{}`)", name.replace('`', "``"))
}

/// The id of a system of coordinates a catalog gives : `None` for none.
fn srid_of(value: &Bson) -> Option<u32> {
    as_number(value).filter(|id| id.fract() == 0.0 && *id >= 0.0).and_then(|id| {
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a whole id, checked")]
        u32::try_from(id as u64).ok()
    })
}

impl Engine for MySql {
    fn name(&self) -> &'static str {
        self.kind.name
    }

    fn store(&self) -> Store<'_> {
        Store::Sql(self)
    }

    fn catalog(&self) -> &dyn Catalog {
        self
    }

    fn connections_stay(&self) -> bool {
        true
    }

    fn run_plain<'a>(
        &'a self,
        app: &'a App,
        am: &'a AmData,
        _database: &'a str,
        query: &'a Bson,
    ) -> BoxFuture<'a, Outcome<Bson>> {
        Box::pin(async move {
            // What is no text is refused before anything is sent, in the words of `mysql2`.
            let sql = match query {
                Bson::String(sql) => sql,
                Bson::Null => {
                    return Err(super::refused("TypeError", "Cannot read properties of null (reading 'constructor')"));
                }
                Bson::Undefined => {
                    return Err(super::refused(
                        "TypeError",
                        "Cannot read properties of undefined (reading 'constructor')",
                    ));
                }
                Bson::Document(_) | Bson::Array(_) => {
                    return Err(super::refused("TypeError", "Cannot read properties of undefined (reading 'length')"));
                }
                other => {
                    let kind = am_value::js::value::type_of(other);
                    let shown = am_value::js::value::to_text(other);
                    return Err(super::refused(
                        "TypeError",
                        format!(
                            "The first argument must be of type string or an instance of Buffer, ArrayBuffer, or Array or an Array-like Object. Received type {kind} ({shown})"
                        ),
                    ));
                }
            };
            let pool = self.pool(app, am).await?;
            rows_or_header(&pool, sql, am.common.internals.sender).await
        })
    }

    fn try_connection<'a>(&'a self, app: &'a App, am: &'a AmData) -> BoxFuture<'a, Outcome<()>> {
        Box::pin(async move {
            let text = connection_string(app, am).await?;
            // `mysql2` reads the connection string as a URL (`new URL`).
            let Some(target) = Target::parse(&text) else {
                let mut exception = Exception::new("Invalid URL");
                exception.stack = Some("TypeError: Invalid URL".to_owned());
                exception.fields.insert("code", "ERR_INVALID_URL");
                exception.fields.insert("input", text);
                return Err(Thrown::from(exception));
            };
            let address = format!("{}:{}", target.host, target.port);
            let options = OptsBuilder::default()
                .ip_or_hostname(target.host.clone())
                .tcp_port(target.port)
                .user(Some(target.user))
                .pass(Some(target.password))
                .db_name(target.database)
                .prefer_socket(false);
            let connection = match mysql_async::Conn::new(options).await {
                Ok(connection) => connection,
                Err(error) => return Err(connect_error(&error, &target.host, &address)),
            };
            let _ = connection.disconnect().await;
            Ok(())
        })
    }

    fn retire(&self) {
        self.pools.retire();
    }

    fn sweep(&self, unused: Duration) {
        self.pools.sweep(unused);
    }

    fn error_of(&self, am: &AmData, exception: &Exception) -> Option<ResponseError> {
        Some(if self.own_errors { error_in_own_words(am, exception) } else { error_as_it_is(exception) })
    }
}

/// A name inside a statement, between `` ` `` : every `` ` `` twice.
pub(super) fn ticked(name: &str) -> String {
    format!("`{}`", name.replace('`', "``"))
}

/// The kinds of index, and the ways an index is kept (`EIndexTypeMySQL`, `EIndexMethodMySQL`).
const INDEX_KINDS: [&str; 4] = ["FULLTEXT", "NORMAL", "SPATIAL", "UNIQUE"];
const INDEX_METHODS: [&str; 3] = ["BTREE", "HASH", "RTREE"];

/// An InnoDB key is 3072 bytes at most : 768 characters of four bytes.
const LONGEST_KEY_CHARACTERS: f64 = 768.0;
const LONGEST_KEY_BYTES: f64 = 3072.0;

impl Catalog for MySql {
    fn fields<'a>(
        &'a self,
        app: &'a App,
        am: &'a AmData,
        database: &'a str,
        table: &'a str,
    ) -> BoxFuture<'a, Outcome<Vec<Document>>> {
        Box::pin(async move {
            let pool = self.pool(app, am).await?;
            let named = [Bson::String(database.to_owned()), Bson::String(table.to_owned())];
            let asked = |sql: &str| am_sql::mysql::format(sql, &named, utc_to_local);
            // In the order of the table : MySQL 8 lists the columns of its catalog by their names otherwise.
            let columns = asked(
                "select * from information_schema.COLUMNS where TABLE_SCHEMA = ? and TABLE_NAME = ? order by ORDINAL_POSITION;",
            );
            let keys =
                asked("SELECT * FROM information_schema.KEY_COLUMN_USAGE WHERE TABLE_SCHEMA = ? AND TABLE_NAME = ?;");
            let (columns, keys) = tokio::join!(rows(&pool, &columns), rows(&pool, &keys));
            Ok(fields_of(&columns?, &keys?))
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
            let pool = self.pool(app, am).await?;
            let listed = rows(&pool, &format!("SHOW INDEX FROM {}.{};", ticked(database), ticked(table))).await?;
            Ok(indexes_of(listed))
        })
    }

    fn make_index<'a>(&'a self, app: &'a App, am: &'a AmData, request: &'a Document) -> BoxFuture<'a, Outcome<Bson>> {
        Box::pin(async move {
            let pool = self.pool(app, am).await?;
            let statement = create_statement(request)?;
            let Some(condition) = indexes::condition_of_request(request)? else {
                return Ok(header_of(&write(&pool, &statement).await?));
            };
            // The condition is a part more of the key : a value where it holds, nothing where it does not, and two rows with
            // nothing in their key are not the same. MySQL 8 takes it as an expression.
            if self.kind.name != MARIADB.name {
                match write(&pool, &statement).await {
                    Err(Thrown::Exception(exception))
                        if NO_EXPRESSIONS.contains(&exception.fields.get_i32("errno").unwrap_or(0)) => {}
                    made => return Ok(header_of(&made?)),
                }
            }
            // MariaDB, TiDB and MySQL 5.7 take it as a column which is worked out ; MariaDB keeps it out of `SELECT *`.
            let [table, column] = [
                format!(
                    "{}.{}",
                    ticked(request.get_str("databaseNameEnv").unwrap_or_default()),
                    ticked(request.get_str("collectionName").unwrap_or_default())
                ),
                ticked(&column_of_condition(request.get_str("name").unwrap_or_default())),
            ];
            let hidden = if self.kind.name == MARIADB.name { " INVISIBLE" } else { "" };
            let add = format!(
                "ALTER TABLE {table} ADD COLUMN {column} TINYINT GENERATED ALWAYS AS (CASE WHEN {} THEN 1 END) VIRTUAL{hidden};",
                condition.sql(ticked, VALUES_OF_A_CONDITION)
            );
            write(&pool, &add).await?;
            match write(&pool, &statement_with(request, &column)?).await {
                Ok(made) => Ok(header_of(&made)),
                Err(thrown) => {
                    // The rows there are have a value twice : nothing is left of it.
                    let _ = write(&pool, &format!("ALTER TABLE {table} DROP COLUMN {column};")).await;
                    Err(thrown)
                }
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
            let pool = self.pool(app, am).await?;
            // The column of its condition goes with it ([`column_of_condition`]).
            let column = column_of_condition(name);
            let listed = rows(&pool, &format!("SHOW INDEX FROM {}.{};", ticked(database), ticked(table))).await?;
            let has_it = listed
                .iter()
                .any(|row| catalog::text(row, "Key_name") == name && catalog::text(row, "Column_name") == column);
            let statement = format!("DROP INDEX {} ON {}.{};", ticked(name), ticked(database), ticked(table));
            let dropped = write(&pool, &statement).await?;
            if has_it {
                write(
                    &pool,
                    &format!("ALTER TABLE {}.{} DROP COLUMN {};", ticked(database), ticked(table), ticked(&column)),
                )
                .await?;
            }
            Ok(header_of(&dropped))
        })
    }

    fn keeps_part_of_the_rows(&self) -> bool {
        false
    }

    fn longest_index_name(&self) -> usize {
        self.kind.longest_index_name
    }

    fn index_field(&self, order: &str, _nulls_first: bool, field: &mut Document) {
        field.insert("indexOrderMySQL", if order == "DESC" { "DESC" } else { "ASC" });
    }

    fn index_kind(&self, wanted: &Wanted, request: &mut Document) -> Result<(), String> {
        if !wanted.kind.is_empty() {
            let kind = indexes::one_of("type", &wanted.kind, &INDEX_KINDS, true)?;
            if kind != "NORMAL" {
                request.insert("indexTypeMySQL", kind);
            }
        }
        if wanted.unique {
            request.insert("indexTypeMySQL", "UNIQUE");
        }
        if !wanted.method.is_empty() {
            request.insert("indexMethodMySQL", indexes::one_of("method", &wanted.method, &INDEX_METHODS, true)?);
        }
        Ok(())
    }

    fn unindexable(&self, column: &indexes::Column) -> Option<String> {
        let kind = column.db_type.trim().to_lowercase();
        let base = indexes::Column::base_type(&kind);
        let needs_prefix = |name: &str| format!("a {name} column needs a prefix length in an index");
        let reason = match base {
            "" => return None,
            "text" | "tinytext" | "mediumtext" | "longtext" | "blob" | "tinyblob" | "mediumblob" | "longblob" => {
                needs_prefix(&base.to_uppercase())
            }
            "json" => "a JSON column is indexed through a generated column, not directly".to_owned(),
            "geometry" | "geometrycollection" | "linestring" | "multilinestring" | "point" | "multipoint"
            | "polygon" | "multipolygon" => "a spatial column needs a SPATIAL index".to_owned(),
            _ => {
                let length = column.length();
                let printed = indexes::printed(length);
                if (base == "varchar" || base == "char") && length > LONGEST_KEY_CHARACTERS {
                    format!(
                        "{base}({printed}) is longer than 768 characters : the key would pass the 3072 byte limit of InnoDB"
                    )
                } else if (base == "varbinary" || base == "binary") && length > LONGEST_KEY_BYTES {
                    format!("{base}({printed}) is longer than the 3072 byte limit of an InnoDB key")
                } else {
                    return None;
                }
            }
        };
        Some(reason)
    }

    fn databases_with_stats<'a>(&'a self, app: &'a App, am: &'a AmData) -> BoxFuture<'a, Outcome<Vec<Document>>> {
        Box::pin(async move {
            // The schemas with the sizes of their tables, grouped by schema (`_.groupBy`, then `for … in`) and
            // summed (`_.sumBy`).
            let sql = "SELECT SCHEMATA.SCHEMA_NAME, TABLES.DATA_LENGTH
                           FROM information_schema.SCHEMATA
                                    LEFT JOIN information_schema.TABLES ON SCHEMATA.SCHEMA_NAME = TABLES.TABLE_SCHEMA";
            let pool = self.pool(app, am).await?;
            let listed = rows(&pool, sql).await?;
            let names =
                catalog::in_key_order(listed.iter().map(|row| catalog::text(row, "SCHEMA_NAME").to_owned()).collect());
            Ok(names
                .into_iter()
                .map(|name| {
                    let sizes = listed.iter().filter(|row| catalog::text(row, "SCHEMA_NAME") == name).map(|row| {
                        row.as_document().and_then(|row| row.get("DATA_LENGTH")).unwrap_or(&Bson::Undefined)
                    });
                    doc! { "db": &name, "storageSize": catalog::sum_by(sizes) }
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
            let pool = self.pool(app, am).await?;
            let listed = rows(&pool, &collections_statement(database)).await?;
            Ok(listed.iter().map(|row| doc! { "name": catalog::text(row, "TABLE_NAME") }).collect())
        })
    }

    fn tells_table_changes(&self) -> bool {
        self.kind.tells_table_changes
    }

    fn table_changes<'a>(
        &'a self,
        app: &'a App,
        am: &'a AmData,
        database: &'a str,
        table: Option<&'a str>,
    ) -> BoxFuture<'a, Outcome<Vec<Document>>> {
        Box::pin(async move {
            let pool = self.pool(app, am).await?;
            let listed = rows(&pool, &table_changes_statement(database, table)).await?;
            Ok(listed
                .iter()
                .filter_map(Bson::as_document)
                .map(|row| {
                    doc! {
                        "tableUpdateTime": catalog::iso_or_null(row.get("UPDATE_TIME")),
                        "tableCreateTime": catalog::iso_or_null(row.get("CREATE_TIME")),
                        "database": row.get("TABLE_SCHEMA").cloned().unwrap_or(Bson::Undefined),
                        "collection": row.get("TABLE_NAME").cloned().unwrap_or(Bson::Undefined),
                    }
                })
                .collect())
        })
    }

    fn remove_database<'a>(&'a self, app: &'a App, am: &'a AmData, database: &'a str) -> BoxFuture<'a, Outcome<Bson>> {
        Box::pin(async move {
            let pool = self.pool(app, am).await?;
            // (A connection which was in it is in none now.)
            let sql = format!("drop database if exists {}", catalog::plain_or(database, ticked));
            rows_or_header(&pool, &sql, None).await?;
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
            let pool = self.pool(app, am).await?;
            let mut session = Script::open(&pool, database).await?;
            let report = script::run_statements(&mut session, statements, options, listener).await;
            // A script changes tables : their columns are asked again.
            self.columns.forget();
            report
        })
    }

    fn stats<'a>(
        &'a self,
        app: &'a App,
        am: &'a AmData,
        database: &'a str,
        table: &'a str,
    ) -> BoxFuture<'a, Outcome<catalog::Stats>> {
        Box::pin(async move {
            // What information_schema estimates (exact for MyISAM, a sample for InnoDB) : one read, no scan.
            let pool = self.pool(app, am).await?;
            let found = rows(&pool, &stats_statement(database, table)).await?;
            let row = found.first().and_then(Bson::as_document);
            let number = |name: &str| catalog::stat_number(row.and_then(|row| row.get(name)));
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
        database: &'a str,
        table: &'a str,
        limit: u64,
    ) -> BoxFuture<'a, Outcome<f64>> {
        Box::pin(async move {
            let pool = self.pool(app, am).await?;
            let found = rows(&pool, &rows_up_to_statement(database, table, limit)).await?;
            let count = found.first().and_then(Bson::as_document).and_then(|row| row.get("row_count"));
            Ok(catalog::stat_number(count).filter(|count| *count != 0.0).unwrap_or(0.0))
        })
    }
}

/// A statement of the catalog with its values written into it as `mysql2` writes them (`am_sql::mysql::format` :
/// every `?` is its value, escaped). A name a caller gave is a value of the statement, never a part of its text :
/// written between `'` with only its `'` doubled, a name which ends with a backslash took the closing quote with
/// it, and what followed was read as SQL.
fn with_names(sql: &str, names: &[&str]) -> String {
    let values: Vec<Bson> = names.iter().map(|name| Bson::String((*name).to_owned())).collect();
    am_sql::mysql::format(sql, &values, utc_to_local)
}

/// The tables of a database (`getCollections`).
fn collections_statement(database: &str) -> String {
    with_names(
        "select *
                           from information_schema.TABLES
                           where table_schema = ?",
        &[database],
    )
}

/// When the tables of a database were made and changed, of one table when one is named (`getTableChanges`).
fn table_changes_statement(database: &str, table: Option<&str>) -> String {
    let sql = [
        "SELECT UPDATE_TIME, CREATE_TIME, TABLE_SCHEMA, TABLE_NAME",
        "FROM information_schema.tables",
        "WHERE TABLE_SCHEMA = ?",
        if table.is_some() { "AND TABLE_NAME = ?" } else { "" },
        "ORDER BY UPDATE_TIME DESC, TABLE_SCHEMA, TABLE_NAME",
    ]
    .join(" \n");
    let names: Vec<&str> = std::iter::once(database).chain(table).collect();
    with_names(&sql, &names)
}

/// What `information_schema` estimates of a table : its rows, its bytes, its indexes.
fn stats_statement(database: &str, table: &str) -> String {
    let sql = [
        "SELECT t.TABLE_ROWS AS row_count, t.DATA_LENGTH AS data_bytes, t.INDEX_LENGTH AS index_bytes,",
        "(SELECT COUNT(DISTINCT s.INDEX_NAME) FROM information_schema.STATISTICS s WHERE s.TABLE_SCHEMA = ? AND s.TABLE_NAME = ?) AS index_count",
        "FROM information_schema.TABLES t WHERE t.TABLE_SCHEMA = ? AND t.TABLE_NAME = ?",
    ]
    .join(" ");
    with_names(&sql, &[database, table, database, table])
}

/// The rows of a table, counted up to `limit` of them. Where SQL takes a name only, the name stands between
/// backticks, each of its own doubled ([`ticked`]).
fn rows_up_to_statement(database: &str, table: &str, limit: u64) -> String {
    format!(
        "SELECT COUNT(*) AS row_count FROM (SELECT 1 FROM {}.{} LIMIT {}) AS am_bounded",
        ticked(database),
        ticked(table),
        catalog::bounded_limit(limit)
    )
}

/// The indexes of a table, from what `SHOW INDEX` lists : a row per field of an index (`getDataForMySQL`).
fn indexes_of(mut listed: Vec<Bson>) -> Vec<Index> {
    // The fields of an index in their order; rows with the same place stay as the server gave them.
    listed.sort_by(|left, right| {
        let place = |row: &Bson| as_number(&catalog::value(row, "Seq_in_index")).unwrap_or(f64::NAN);
        place(left).partial_cmp(&place(right)).unwrap_or(std::cmp::Ordering::Equal)
    });
    indexes::grouped(
        &listed,
        "Key_name",
        |row| am_value::js::value::to_text(&catalog::value(row, "Column_name")),
        |row| match catalog::text(row, "Collation") {
            "A" => Some(1),
            "D" => Some(-1),
            _ => None,
        },
        |row| as_number(&catalog::value(row, "Non_unique")) == Some(0.0),
        |_| None,
    )
}

/// The statement which makes the index of a request (`buildCreateIndexQuery`).
///
/// The names of the request stand between backticks. Its words of SQL (the order of a field, the kind of the index,
/// the way it is kept) are written when they are words there are, and refused otherwise : they went into the
/// statement as the request wrote them. The condition of the index is a part of its key, as an expression.
///
/// # Errors
///
/// A word of the request which is none of the words of an index.
fn create_statement(request: &Document) -> Outcome<String> {
    let condition = indexes::condition_of_request(request)?;
    let part =
        condition.map(|condition| format!("((CASE WHEN {} THEN 1 END))", condition.sql(ticked, VALUES_OF_A_CONDITION)));
    statement_with(request, &part.unwrap_or_default())
}

/// What MySQL answers an index on an expression with when it knows none : a syntax error (before 8.0.13), what TiDB says of
/// one it does not take.
const NO_EXPRESSIONS: [i32; 3] = [1064, 1235, 8200];

/// How a condition of an index is written : a backslash in a text is one.
const VALUES_OF_A_CONDITION: Values =
    Values { text: |text| quoted_text(&text.replace('\\', "\\\\")), flags: ["TRUE", "FALSE"] };

/// The column which holds whether the condition of an index holds, where an index takes no expression.
fn column_of_condition(index: &str) -> String {
    format!("am_if_{}", indexes::hash(index))
}

/// [`create_statement`], with a part more of the key after the fields of the request.
fn statement_with(request: &Document, part: &str) -> Outcome<String> {
    let text = |name: &str| request.get_str(name).unwrap_or_default();
    let mut fields: Vec<String> = Vec::new();
    for field in request.get_array("fields").into_iter().flatten().filter_map(Bson::as_document) {
        let name = ticked(field.get_str("fieldName").unwrap_or_default());
        fields.push(match indexes::word(field, "indexOrderMySQL", "order", &indexes::DIRECTIONS)? {
            Some(order) => format!("{name} {order}"),
            None => name,
        });
    }
    if !part.is_empty() {
        fields.push(part.to_owned());
    }
    let mut parts = vec![
        "ALTER TABLE".to_owned(),
        format!("{}.{} ADD ", ticked(text("databaseNameEnv")), ticked(text("collectionName"))),
    ];
    // `NORMAL` is the kind of an index which is none of the others : it is no word of the statement.
    if let Some(kind) = indexes::word(request, "indexTypeMySQL", "type", &INDEX_KINDS)?.filter(|kind| *kind != "NORMAL")
    {
        parts.push(kind.to_owned());
    }
    parts.push("INDEX".to_owned());
    parts.push(format!("{}({})", ticked(text("name")), fields.join(",")));
    if let Some(method) = indexes::word(request, "indexMethodMySQL", "method", &INDEX_METHODS)? {
        parts.push(format!("USING {method}"));
    }
    Ok(format!("{};", parts.join(" ")))
}

/// The fields of a table, from its columns and the keys they are part of, as `information_schema` lists them
/// (`makeMysqlAndMariaObj`).
fn fields_of(columns: &[Bson], keys: &[Bson]) -> Vec<Document> {
    let mut fields = Vec::with_capacity(columns.len());
    for column in columns {
        let name = catalog::text(column, "COLUMN_NAME");
        let mut field = SqlField::new(catalog::value(column, "COLUMN_NAME"), &catalog::value(column, "DATA_TYPE"));
        // A column can be part of several keys : the primary key and a foreign key (a table which links two others),
        // a foreign key and a key of unique values. Each says its part, whatever order the catalog lists them in.
        let of_column: Vec<&Bson> = keys.iter().filter(|key| catalog::text(key, "COLUMN_NAME") == name).collect();
        let primary = |key: &&&Bson| catalog::text(key, "CONSTRAINT_NAME").eq_ignore_ascii_case("PRIMARY");
        let is_primary = of_column.iter().any(|key| primary(&key));
        if is_primary {
            field.primary_key();
        }
        // The key which refers to another table ; else, of a column which is no part of the primary key, a key of
        // unique values, which refers to nothing and says so.
        let refers = of_column
            .iter()
            .find(|key| is_truthy(&catalog::value(key, "REFERENCED_TABLE_NAME")))
            .or_else(|| if is_primary { None } else { of_column.iter().rev().find(|key| !primary(key)) });
        if let Some(key) = refers {
            let database = catalog::value(key, "REFERENCED_TABLE_SCHEMA");
            let elsewhere = catalog::value(column, "TABLE_SCHEMA") != database;
            field.refers_to(
                elsewhere.then_some(database),
                catalog::value(key, "REFERENCED_TABLE_NAME"),
                catalog::value(key, "REFERENCED_COLUMN_NAME"),
            );
        }
        if catalog::text(column, "EXTRA").contains("auto_increment") {
            field.auto_increment();
        }
        if catalog::text(column, "IS_NULLABLE") == "NO" && !(field.is_primary_key() && field.is_auto_increment()) {
            field.required();
        }
        let length = catalog::value(column, "CHARACTER_MAXIMUM_LENGTH");
        if is_truthy(&length) {
            if field.holds_counted_texts() && as_number(&length) != Some(-1.0) {
                field.max_length(length.clone());
            }
            field.db_max_length(length);
        }
        fields.push(field.done());
    }
    fields
}

impl SqlDriver for MySql {
    fn dialect(&self) -> Dialect {
        self.dialect
    }

    fn table(&self, database: &str, name: &str) -> Outcome<String> {
        Ok(format!("{database}.{name}"))
    }

    fn rows<'a>(&'a self, app: &'a App, am: &'a AmData, statement: &'a Built) -> BoxFuture<'a, Outcome<Vec<Bson>>> {
        Box::pin(async move {
            let pool = self.pool(app, am).await?;
            let vectors = self.vectors(app, am).await;
            rows_with(&pool, &am_sql::mysql::format(&statement.sql, &statement.values, utc_to_local), &vectors).await
        })
    }

    fn rendered_rows<'a>(
        &'a self,
        app: &'a App,
        am: &'a AmData,
        statement: &'a Built,
        form: Form,
    ) -> BoxFuture<'a, Outcome<Rendered>> {
        Box::pin(async move {
            let pool = self.pool(app, am).await?;
            let vectors = self.vectors(app, am).await;
            let sql = am_sql::mysql::format(&statement.sql, &statement.values, utc_to_local);
            rendered(&pool, &sql, form, &vectors).await
        })
    }

    fn stream<'a>(&'a self, app: &'a App, am: &'a AmData, statement: Built) -> BoxFuture<'a, Outcome<Bunches>> {
        Box::pin(async move {
            let pool = self.pool(app, am).await?;
            let vectors = self.vectors(app, am).await;
            stream(&pool, am_sql::mysql::format(&statement.sql, &statement.values, utc_to_local), vectors).await
        })
    }

    fn write<'a>(
        &'a self,
        app: &'a App,
        am: &'a mut AmData,
        statement: &'a Built,
        _with_rows: bool,
    ) -> BoxFuture<'a, Outcome<Written>> {
        Box::pin(async move {
            let pool = self.pool(app, am).await?;
            let sql = am_sql::mysql::format(&statement.sql, &statement.values, utc_to_local);
            am.common.wrote = true;
            write(&pool, &sql).await
        })
    }

    fn shape(&self, kind: Write, object: &mut Document) {
        if kind == Write::DeleteOne {
            object.insert("$limit", 1);
        }
    }

    fn json_as_text(&self) -> bool {
        true
    }

    fn fit_values<'a>(&'a self, app: &'a App, am: &'a AmData, find: &'a mut Document) -> BoxFuture<'a, Outcome<()>> {
        Box::pin(async move {
            columns::fit_values(find, &*self.columns_of(app, am).await?);
            Ok(())
        })
    }

    fn json_columns<'a>(&'a self, app: &'a App, am: &'a AmData) -> BoxFuture<'a, Outcome<Vec<String>>> {
        Box::pin(async move { Ok(columns::json_of(&*self.columns_of(app, am).await?)) })
    }

    fn json_texts<'a>(
        &'a self,
        app: &'a App,
        am: &'a AmData,
        columns: Vec<String>,
    ) -> BoxFuture<'a, Outcome<Vec<String>>> {
        Box::pin(async move {
            // JSON of MariaDB is a `LONGTEXT`, whatever its catalog says of it.
            if self.kind.name == MARIADB.name {
                return Ok(columns);
            }
            let read = self.json_columns(app, am).await?;
            Ok(columns.into_iter().filter(|column| !read.contains(column)).collect())
        })
    }

    fn adapt<'a>(&'a self, app: &'a App, am: &'a AmData, rows: Vec<&'a mut Document>) -> BoxFuture<'a, Outcome<()>> {
        Box::pin(async move {
            // The columns are asked for only when a value is a list, an object, or the JSON text of one (what a
            // schema which says the column holds texts makes of them).
            let asks = rows.iter().any(|row| {
                row.values().any(|value| columns::is_list_or_object(value) || columns::may_be_json_text(value))
            });
            let held = if asks { self.columns_of(app, am).await? } else { Arc::default() };
            for row in rows {
                for (name, value) in row.iter_mut() {
                    if am_sql::is_wrapped(value) {
                        continue;
                    }
                    let made = match held.get(name) {
                        Some(Holds::Vector) => columns::vector_bytes(value),
                        Some(Holds::Shape(shape, srid)) => columns::shape_bytes(value, *shape, *srid),
                        Some(Holds::Bytes) => am_sql::postgres::buffer_of(value),
                        Some(Holds::Json | Holds::Whole(_) | Holds::Counted | Holds::Moment) | None => None,
                    };
                    if let Some(made) = made {
                        *value = columns::bound(columns::bytes(made));
                    } else if matches!(value, Bson::Binary(_)) {
                        // Bytes are written as `X'0102'` (`mysql2` writes a `Buffer` so).
                        *value = columns::bound(std::mem::take(value));
                    } else if columns::is_list_or_object(value) {
                        // Into JSON (`JSON` of MySQL, the `LONGTEXT` MariaDB has for it), or refused by the database
                        // in its own words.
                        *value = columns::as_json(std::mem::take(value));
                    }
                }
            }
            Ok(())
        })
    }

    fn answer_of_write(&self, kind: Write, written: Written) -> Bson {
        // The answer of a generated API is what the driver of Node.js says about the statement.
        match kind {
            Write::Insert { .. } | Write::UpdateOne => header_of(&written),
            Write::UpdateMany | Write::DeleteOne | Write::DeleteMany => Bson::Undefined,
        }
    }

    fn answer_of_keyless_insert(&self, _kind: Write, _written: Written) -> Bson {
        // `result.rows` of the `ResultSetHeader` of `mysql2` : there is no such thing.
        Bson::Undefined
    }

    /// The rows of one insert whose numbers the database counts stand behind the ones which bring theirs ([`counted_last`]).
    fn insert_statement(&self, am: &AmData, rows: &Bson, of_insert_api: bool) -> Outcome<Insert> {
        let schema = am.schema.as_deref().filter(|_| am.kind.schema);
        let (Bson::Array(list), Some(order)) = (rows, schema.and_then(|schema| counted_last(schema, rows))) else {
            return sql::insert_statement(self, am, rows, of_insert_api);
        };
        let ordered: Vec<Bson> = order.iter().filter_map(|at| list.get(*at)).cloned().collect();
        let mut insert = sql::insert_statement(self, am, &Bson::Array(ordered), of_insert_api)?;
        insert.plan = Some(Box::new(Order(order)));
        Ok(insert)
    }

    fn insert_rows<'a>(
        &'a self,
        app: &'a App,
        am: &'a mut AmData,
        insert: &'a Insert,
        rows: &'a Bson,
    ) -> BoxFuture<'a, Outcome<Inserted>> {
        Box::pin(async move {
            let schema = am.schema.clone().filter(|_| am.kind.schema);
            let key = schema.as_deref().map(schema::key_columns).unwrap_or_default();
            let Some(schema) = schema.filter(|_| !key.is_empty()) else {
                return sql::insert_rows(self, app, am, insert, rows).await;
            };
            let mut counted = schema::counted_column(&schema).map(str::to_owned);
            let made = Made::of(rows, Some(&schema), &key).counting(Some(&key[0]));
            if counted.is_none() && !made.has_every_key() {
                // (Asked before anything is written : the row is there afterwards, whatever the catalog answers. TiDB makes a key
                // of `AUTO_RANDOM` without saying so in its catalog : a number is told, and no other column is counted.)
                let one = key.first().filter(|column| key.len() == 1 && made.is_number(column)).cloned();
                counted = self.counted_column(app, am).await.or(one);
            }
            let made = Made::of(rows, Some(&schema), &key).counting(counted.as_deref());
            let order = insert.plan.as_deref().and_then(|plan| plan.downcast_ref::<Order>());
            let order: Vec<usize> = order.map_or_else(|| (0..made.len()).collect(), |Order(order)| order.clone());
            let without = |at: &&usize| counted.as_deref().is_some_and(|column| made.sent(**at, column).is_none());
            let asks_step = order.iter().filter(without).count() > 1;
            let pool = self.pool(app, am).await?;
            let sql = am_sql::mysql::format(&insert.statement.sql, &insert.statement.values, utc_to_local);
            am.common.wrote = true;
            let told = self::insert(&pool, &sql, self.kind.name == MARIADB.name, &key, asks_step).await?;
            Ok(Inserted::Found(FoundBy::in_order(told.finds(made, &order))))
        })
    }

    fn may_change_keys<'a>(&'a self, app: &'a App, am: &'a AmData) -> BoxFuture<'a, bool> {
        Box::pin(async move {
            let (database, table) = (am.common.base_param("dbUser"), am.common.base_param("collection"));
            let asked = async {
                let key = columns::key_of(&connection_string(app, am).await?, database, table);
                let ask = || async {
                    let named = [Bson::String(database.to_owned()), Bson::String(table.to_owned())];
                    let sql = am_sql::mysql::format(
                        "select 1 from information_schema.TRIGGERS where EVENT_OBJECT_SCHEMA = ? \
                         and EVENT_OBJECT_TABLE = ? and EVENT_MANIPULATION = 'INSERT' and ACTION_TIMING = 'BEFORE' limit 1;",
                        &named,
                        utc_to_local,
                    );
                    Ok(!rows(&self.pool(app, am).await?, &sql).await?.is_empty())
                };
                self.triggers.of(key, ask).await
            };
            // A catalog which can not be read : a trigger can be there.
            asked.await.map_or(true, |has_one| *has_one)
        })
    }

    fn changed_count(&self, written: &Written) -> u64 {
        // The rows whose values are others now, not the rows which matched.
        written.changed
    }
}

/// The order the rows of an insert are sent in, by their places in the request.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Order(Vec<usize>);

/// The order of the rows of an insert when some of them bring the number the database counts and others do not : these last. The
/// server says the first number it counted only, and the next ones follow it as long as no row with a number of its own stands
/// between them. (Its counter is behind the numbers which were brought by then : it counts none of them once more.)
fn counted_last(schema: &Document, rows: &Bson) -> Option<Vec<usize>> {
    let key = schema::key_columns(schema);
    let counted = schema::counted_column(schema).or_else(|| key.first().map(String::as_str))?;
    let made = Made::of(rows, Some(schema), &key).counting(Some(counted));
    let (brings, lacks): (Vec<usize>, Vec<usize>) = (0..made.len()).partition(|at| made.sent(*at, counted).is_some());
    (!brings.is_empty() && !lacks.is_empty()).then(|| [brings, lacks].concat())
}

/// What the server told of an insert.
#[derive(Debug, Default)]
struct Told {
    /// The keys of its rows, from a server which gives them back (`INSERT … RETURNING` of MariaDB 10.5), in the order they were
    /// sent.
    keys: Option<Vec<Option<Document>>>,
    /// The number it counted for the first row which came without one, else the one the last row came with. 0 without any.
    insert_id: u64,
    /// How far the numbers it counts are apart (`auto_increment_increment` : more than 1 on the servers of a cluster).
    step: u64,
}

impl Told {
    /// What finds each row, by its place in the request. `order` : the places of the rows in the order they were sent.
    fn finds(self, made: Made<'_>, order: &[usize]) -> Vec<Option<Document>> {
        let mut found = vec![None; made.len()];
        if let Some(keys) = self.keys {
            for (at, key) in order.iter().zip(keys) {
                found[*at] = key;
            }
            return found;
        }
        let Some(counted) = made.counted.filter(|_| self.insert_id != 0) else {
            // It counted nothing : every row has the values it came with.
            let made = made.counting(None);
            return (0..made.len()).map(|at| made.found_by(at, None)).collect();
        };
        let number = |number: u64| sql::whole(i128::from(number));
        if let ([at], [column]) = (order, made.key)
            && column == counted
            && let Some(sent) = made.sent(*at, counted).map(am_value::js::value::to_number).filter(|sent| *sent > 0.0)
        {
            // One row which came with its number : the server says the one it has, also when a trigger gave it another.
            let is_changed = number(self.insert_id) != number_value(sent);
            return vec![if is_changed { Some(doc! { counted: number(self.insert_id) }) } else { made.key_sent(*at) }];
        }
        let (mut next, mut has_counted) = (Some(self.insert_id), false);
        for at in order {
            let own = if made.sent(*at, counted).is_some() {
                // Behind a row with a number of its own nothing says what was counted.
                next = next.filter(|_| !has_counted);
                None
            } else {
                has_counted = true;
                let own = next;
                next = next.and_then(|own| own.checked_add(self.step));
                own
            };
            found[*at] = made.found_by(*at, own.map(number));
        }
        found
    }
}

/// Runs an insert, and asks what finds its rows : their keys, of a MariaDB which gives them back, else the numbers it counted.
/// `asks_step` : it counted more than one.
///
/// # Errors
///
/// What the server answers to the insert, or what went wrong on the way to it.
async fn insert(pool: &Pool, sql: &str, is_mariadb: bool, key: &[String], asks_step: bool) -> Outcome<Told> {
    /// The first version whose `INSERT` has a `RETURNING`.
    const RETURNS: (u16, u16, u16) = (10, 5, 0);
    let run = async {
        let mut connection = pool.get_conn().await?;
        if is_mariadb && connection.server_version() >= RETURNS {
            let columns: Vec<String> = key.iter().map(|column| format!("`{}`", column.replace('`', "``"))).collect();
            let mut result = connection.query_iter(format!("{sql} RETURNING {}", columns.join(", "))).await?;
            let rows: Vec<mysql_async::Row> = result.collect().await?;
            result.drop_result().await?;
            let keys = rows.into_iter().map(|row| key_of(key, row)).collect();
            return Ok(Told { keys: Some(keys), ..Told::default() });
        }
        let result = connection.query_iter(sql).await?;
        let insert_id = result.last_insert_id().unwrap_or(0);
        result.drop_result().await?;
        // (The rows are there by now. A server which does not know the setting counts one by one.)
        let step = if asks_step && insert_id != 0 {
            connection.query_first("SELECT @@auto_increment_increment").await.unwrap_or_default()
        } else {
            None
        };
        Ok::<_, mysql_async::Error>(Told { keys: None, insert_id, step: step.unwrap_or(1) })
    };
    run.await.map_err(|error| exception(&error, sql, &pool.known.address))
}

/// The key of a row as the server wrote it, as the condition which finds it. `None` when a part of it is `NULL`.
fn key_of(key: &[String], row: mysql_async::Row) -> Option<Document> {
    let columns = row.columns();
    let values = row.unwrap().into_iter().zip(columns.iter());
    let written = key.iter().zip(values).map(|(name, (value, column))| {
        let Value::Bytes(value) = value else { return None };
        let value = match column.column_type() {
            ColumnType::MYSQL_TYPE_TINY
            | ColumnType::MYSQL_TYPE_SHORT
            | ColumnType::MYSQL_TYPE_INT24
            | ColumnType::MYSQL_TYPE_LONG
            | ColumnType::MYSQL_TYPE_LONGLONG
            | ColumnType::MYSQL_TYPE_NEWDECIMAL => sql::number_of(String::from_utf8(value).ok()?),
            ColumnType::MYSQL_TYPE_VAR_STRING | ColumnType::MYSQL_TYPE_STRING | ColumnType::MYSQL_TYPE_VARCHAR
                if column.character_set() == BINARY_CHARSET =>
            {
                columns::bytes(value)
            }
            _ => Bson::String(String::from_utf8(value).ok()?),
        };
        Some((name.clone(), value))
    });
    written.collect()
}

/// The error of MySQL in the words API Maker has for it (`getErrorObjectMySQL`) : the message is what counts.
fn error_in_own_words(am: &AmData, exception: &Exception) -> ResponseError {
    let stack = exception.stack.clone().map_or(Bson::Undefined, Bson::String);
    let mut error = Document::new();
    let duplicate = exception.fields.get_i32("errno").ok() == Some(1062);
    let key = am.schema.as_deref().and_then(schema::primary_key);
    if duplicate {
        // A table without a schema has no primary key to name.
        let field = key.clone().map_or(Bson::Undefined, Bson::String);
        let key = key.as_deref().unwrap_or("undefined");
        error.insert(
            "message",
            format!(
                "Please provide unique key for '{key}' or you can skip '{key}' if it is auto generated by database."
            ),
        );
        error.insert("field", field);
    } else {
        error.insert("message", exception.message.clone());
        // The error names the column it is about : none. It only shows in an answer written as XML.
        error.insert("field", Bson::Undefined);
    }
    error.insert("stack", stack);
    error.insert("code", crate::consts::status::INTERNAL_SERVER_ERROR);
    error
}

/// The connection a script runs on. What its statements leave on it (a variable) is reset when it goes back to the
/// pool, and where it is then is noted on it ([`super::mysql_places`]).
struct Script {
    connection: mysql_async::Conn,
    address: String,
}

impl Script {
    /// A connection of the pool, which uses `database` when one is named.
    async fn open(pool: &Pool, database: &str) -> Outcome<Self> {
        let opened = async {
            let mut connection = pool.known.databases.in_database(pool, database).await?;
            connection.reset_connection(true);
            Ok::<_, mysql_async::Error>(connection)
        };
        let connection = opened.await.map_err(|error| exception(&error, "", &pool.known.address))?;
        Ok(Self { connection, address: pool.known.address.clone() })
    }
}

impl script::Session for Script {
    fn run<'a>(&'a mut self, statement: &'a script::Statement) -> BoxFuture<'a, Outcome<script::Answer>> {
        Box::pin(async move {
            let script::Statement::Sql(sql) = statement else {
                return Err(Thrown::bad_request("A script of MySQL holds statements of SQL."));
            };
            let Self { connection, address } = self;
            // (Where it goes is not asked : whoever gets the connection next is taken to where they belong.)
            Going::begins(connection, Goes::of(sql));
            let run = async {
                let mut result = connection.query_iter(sql.as_str()).await?;
                let mut answer = script::Answer::default();
                match result.columns().filter(|columns| !columns.is_empty()) {
                    Some(columns) => {
                        let mut kept = Vec::new();
                        let mut count: u64 = 0;
                        result
                            .for_each(|row| {
                                count += 1;
                                if kept.len() < script::MOST_ROWS {
                                    kept.push(object_of(&columns, row));
                                }
                            })
                            .await?;
                        answer.rows = kept;
                        answer.row_count = count;
                    }
                    None => answer.affected = Some(result.affected_rows()),
                }
                let warnings = result.warnings();
                result.drop_result().await?;
                if warnings > 0 {
                    answer.notices.push(format!("The server gave {warnings} warning(s) : SHOW WARNINGS lists them."));
                }
                Ok::<_, mysql_async::Error>(answer)
            };
            run.await.map_err(|error| exception(&error, sql, address))
        })
    }
}

/// A pool of connections to one server.
#[derive(Debug, Clone)]
pub struct Pool {
    connections: mysql_async::Pool,
    known: Arc<Known>,
}

/// What is known of the connections of a pool.
#[derive(Debug)]
struct Known {
    /// The address they go to : a connection the server refuses is told with it, as `mysql2` tells it
    /// (`connect ECONNREFUSED 127.0.0.1:3306`).
    address: String,
    /// The databases they are in.
    databases: Databases,
}

impl std::ops::Deref for Pool {
    type Target = mysql_async::Pool;

    fn deref(&self) -> &Self::Target {
        &self.connections
    }
}

/// The pools of connections, by connection string.
#[derive(Debug)]
pub struct Pools {
    /// Looked at by every request, written once per connection string : the requests never wait for each other.
    pools: parking_lot::RwLock<crate::FastMap<String, Kept>>,
    /// How long a connection which nothing uses stays open.
    unused: Duration,
    /// The databases the requests went to.
    places: PlacesOf<String>,
}

/// A pool, and when it was last asked for.
#[derive(Debug)]
struct Kept {
    pool: Pool,
    used: crate::engine::Used,
}

impl Default for Pools {
    fn default() -> Self {
        Self::new(Duration::from_secs(600))
    }
}

impl Pools {
    /// No pools yet. A connection nothing used for `unused` is closed (`removeIfNotUsedTillS` of the pools of
    /// the Node.js backend).
    #[must_use]
    pub fn new(unused: Duration) -> Self {
        Self { pools: parking_lot::RwLock::default(), unused, places: PlacesOf::new(unused) }
    }

    /// The pool for a connection string (`mysql://user:password@host:port/database`). Connections are made on
    /// first use, `max` of them at most.
    ///
    /// # Errors
    ///
    /// When the connection string is not one.
    pub fn get(&self, connection_string: &str, max: usize) -> Outcome<Pool> {
        if let Some(kept) = self.pools.read().get(connection_string) {
            kept.used.now();
            return Ok(kept.pool.clone());
        }
        let target = Target::parse(connection_string)
            .ok_or_else(|| Thrown::exception(format!("Invalid URL : {connection_string}")))?;
        let constraints = PoolConstraints::new(0, max.clamp(1, 200)).unwrap_or_default();
        let known = Known {
            address: format!("{}:{}", target.host, target.port),
            databases: Databases::new(target.database.as_deref(), self.places.of(connection_string.to_owned())),
        };
        let options = OptsBuilder::default()
            .ip_or_hostname(target.host)
            .tcp_port(target.port)
            .user(Some(target.user))
            .pass(Some(target.password))
            .db_name(target.database)
            // The answer of `@@socket` names a file of the server : it is of no use to a client elsewhere.
            .prefer_socket(false)
            .setup(vec![BACKSLASH_ESCAPES])
            .pool_opts(
                PoolOpts::default()
                    .with_constraints(constraints)
                    // A connection goes back to the pool as it is, as with the pools of `mysql2` : resetting it
                    // costs a way to the server and back on every request. The statements of the caller
                    // (`execute-plain-query`), which may change what a connection keeps, reset theirs.
                    .with_reset_connection(false)
                    .with_inactive_connection_ttl(self.unused)
                    .with_ttl_check_interval(Duration::from_secs(60)),
            );
        let pool = Pool { connections: mysql_async::Pool::new(options), known: Arc::new(known) };
        let mut pools = self.pools.write();
        let kept = pools
            .entry(connection_string.to_owned())
            .or_insert_with(|| Kept { pool, used: crate::engine::Used::now_used() });
        Ok(kept.pool.clone())
    }

    /// Forgets every pool : the next request makes a new one. The connections of a forgotten pool are closed
    /// when the statements which still run on it are done.
    pub fn retire(&self) {
        self.pools.write().clear();
    }

    /// Forgets the pools nothing asked for since `unused` (`removeIfNotUsedTillS` of the pools of the Node.js
    /// backend) : the driver closes the idle connections of a pool which is let go at once, and the ones statements
    /// still run on once they are done. The pool itself closes a connection nothing used for that long already
    /// (`inactive_connection_ttl`) ; what it kept besides (its tasks, its options) goes with it.
    pub fn sweep(&self, unused: Duration) {
        self.places.sweep();
        self.pools.write().retain(|_, kept| !kept.used.unused_for(unused));
    }

    /// Number of pools kept.
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.pools.read().len()
    }
}

/// The database a connection string names : a connection begins there.
pub(crate) fn database_named_by(connection_string: &str) -> Option<String> {
    Target::parse(connection_string)?.database
}

/// What a connection string names.
#[derive(Debug, PartialEq, Eq)]
struct Target {
    host: String,
    port: u16,
    user: String,
    password: String,
    database: Option<String>,
}

impl Target {
    /// The parts of `mysql://user:password@host:port/database?options` (and `mariadb://`), as `mysql2` reads
    /// them from a URL.
    fn parse(connection_string: &str) -> Option<Self> {
        let encoded = encode_password(connection_string);
        let (_, rest) = encoded.split_once("://")?;
        let rest = rest.split(['?', '#']).next().unwrap_or(rest);
        let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
        let (credentials, host) = authority.rsplit_once('@').unwrap_or(("", authority));
        let (user, password) = credentials.split_once(':').unwrap_or((credentials, ""));
        let (host, port) = match host.rsplit_once(':') {
            Some((host, port)) => (host, port.parse().ok()?),
            None => (host, 3306),
        };
        if host.is_empty() {
            return None;
        }
        Some(Self {
            host: decode(host),
            port,
            user: decode(user),
            // Decoded once by the URL, and once more by the Node.js backend.
            password: decode(&decode(password)),
            database: Some(decode(path)).filter(|database| !database.is_empty()),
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

/// Runs a statement and gives its rows, each as an object of its columns.
///
/// # Errors
///
/// What the server answers, or what went wrong on the way to it.
pub async fn rows(pool: &Pool, sql: &str) -> Outcome<Vec<Bson>> {
    rows_with(pool, sql, &Vectors::default()).await
}

/// [`rows`], with the columns which hold vectors MariaDB sends as bytes.
///
/// # Errors
///
/// See [`rows`].
pub async fn rows_with(pool: &Pool, sql: &str, vectors: &Vectors) -> Outcome<Vec<Bson>> {
    let run = async {
        let mut connection = pool.get_conn().await?;
        let mut result = connection.query_iter(sql).await?;
        let mut rows: Vec<Bson> = Vec::new();
        if let Some(columns) = result.columns() {
            let vectors = vectors.of(&columns);
            let found: Vec<mysql_async::Row> = result.collect().await?;
            rows.reserve(found.len());
            for row in found {
                rows.push(object_with(&columns, &vectors, row));
            }
        }
        result.drop_result().await?;
        Ok::<_, mysql_async::Error>(rows)
    };
    run.await.map_err(|error| exception(&error, sql, &pool.known.address))
}

/// [`rows`], written as a JSON list : each row is written from the values of its columns, without an object
/// made of them. Columns with the same name, or a name which is an index of an array, make an object as
/// [`rows`] does (the last value wins, JavaScript lists such names first).
///
/// # Errors
///
/// See [`rows`].
pub async fn rendered(pool: &Pool, sql: &str, form: Form, vectors: &Vectors) -> Outcome<Rendered> {
    let run = async {
        let mut connection = pool.get_conn().await?;
        let mut result = connection.query_iter(sql).await?;
        let mut json = Vec::with_capacity(8192);
        json.push(b'[');
        let mut count = 0;
        if let Some(columns) = result.columns() {
            let vectors = vectors.of(&columns);
            match json_names(&columns) {
                // Each row straight from the bytes of its packet, as it arrives.
                Some(names) => loop {
                    let written = result
                        .next_raw(|packet| {
                            let mark = json.len();
                            if count > 0 {
                                json.push(b',');
                            }
                            let written = write_raw_row_with(&mut json, &names, &columns, &vectors, packet, form);
                            if written.is_none() {
                                json.truncate(mark);
                            }
                            written
                        })
                        .await?;
                    match written {
                        Some(Some(())) => count += 1,
                        Some(None) => return Err(unreadable_row()),
                        None => break,
                    }
                },
                None => {
                    let found: Vec<mysql_async::Row> = result.collect().await?;
                    for row in found {
                        if count > 0 {
                            json.push(b',');
                        }
                        match form {
                            Form::Json => am_value::json::write_bson(&mut json, &object_with(&columns, &vectors, row)),
                            Form::Tagged => am_sandbox::value::write(&mut json, &object_with(&columns, &vectors, row)),
                        }
                        count += 1;
                    }
                }
            }
        }
        result.drop_result().await?;
        json.push(b']');
        Ok::<_, mysql_async::Error>(Rendered { json, rows: count, tagged: None })
    };
    run.await.map_err(|error| exception(&error, sql, &pool.known.address))
}

/// The names of the columns as JSON keys (`"name":`), when each is there once and none is an index of an array.
fn json_names(columns: &[Column]) -> Option<Vec<Vec<u8>>> {
    let mut names: Vec<Vec<u8>> = Vec::with_capacity(columns.len());
    let mut seen: crate::FastSet<std::borrow::Cow<'_, str>> = crate::FastSet::default();
    seen.reserve(columns.len());
    for column in columns {
        let name = column.name_str();
        if am_value::json::array_index(&name).is_some() || seen.contains(&name) {
            return None;
        }
        let mut key = Vec::with_capacity(name.len() + 3);
        am_value::json::write_string(&mut key, &name);
        key.push(b':');
        names.push(key);
        seen.insert(name);
    }
    Some(names)
}

/// A row as a JSON object of this form, as [`object_of`] and the writer of values of that form write it, from the
/// packet of the row in the text protocol : each value a length coded text, or `0xFB` for `NULL`. `None` for a
/// packet which is not that.
#[cfg(test)]
fn write_raw_row(json: &mut Vec<u8>, names: &[Vec<u8>], columns: &[Column], packet: &[u8], form: Form) -> Option<()> {
    write_raw_row_with(json, names, columns, &[], packet, form)
}

/// [`write_raw_row`], with the columns which hold vectors MariaDB sends as bytes ([`Vectors::of`]).
fn write_raw_row_with(
    json: &mut Vec<u8>,
    names: &[Vec<u8>],
    columns: &[Column],
    vectors: &[bool],
    packet: &[u8],
    form: Form,
) -> Option<()> {
    json.push(b'{');
    let mut first = true;
    let mut at = 0;
    for (index, (name, column)) in names.iter().zip(columns).enumerate() {
        let value = length_coded(packet, &mut at)?;
        let mark = json.len();
        if !first {
            json.push(b',');
        }
        json.extend_from_slice(name);
        let written = match value {
            None => {
                json.extend_from_slice(b"null");
                true
            }
            Some(bytes) if vectors.get(index) == Some(&true) => {
                match form {
                    Form::Json => am_value::json::write_bson(json, &vector_of(bytes)),
                    Form::Tagged => am_sandbox::value::write(json, &vector_of(bytes)),
                }
                true
            }
            Some(bytes) => {
                write_text(json, column, bytes, form) || write_value(json, column, Value::Bytes(bytes.to_vec()), form)
            }
        };
        if written {
            first = false;
        } else {
            // `undefined` is no part of an object.
            json.truncate(mark);
        }
    }
    json.push(b'}');
    (at == packet.len()).then_some(())
}

/// The next value of a row of the text protocol : `None` inside for `NULL`, `None` for bytes which end too early.
fn length_coded<'a>(packet: &'a [u8], at: &mut usize) -> Option<Option<&'a [u8]>> {
    let first = *packet.get(*at)?;
    *at += 1;
    let mut number = |count: usize| -> Option<usize> {
        let bytes = packet.get(*at..at.checked_add(count)?)?;
        *at += count;
        let mut value = 0_u64;
        for (shift, byte) in bytes.iter().enumerate() {
            value |= u64::from(*byte) << (8 * shift);
        }
        usize::try_from(value).ok()
    };
    let length = match first {
        0xFB => return Some(None),
        0xFC => number(2)?,
        0xFD => number(3)?,
        0xFE => number(8)?,
        0xFF => return None,
        length => usize::from(length),
    };
    let value = packet.get(*at..at.checked_add(length)?)?;
    *at += length;
    Some(Some(value))
}

/// What is said of a row which can not be read.
fn unreadable_row() -> mysql_async::Error {
    mysql_async::Error::Io(mysql_async::IoError::Io(std::io::Error::new(
        std::io::ErrorKind::InvalidData,
        "a row the server sent can not be read",
    )))
}

/// Writes a value of a row as JSON of this form, as [`value_of`] and the writer of values of that form write it :
/// the common kinds straight from the text the server sent. `false`, and nothing written, for `undefined` of JSON.
fn write_value(json: &mut Vec<u8>, column: &Column, value: Value, form: Form) -> bool {
    if let Value::Bytes(bytes) = &value
        && write_text(json, column, bytes, form)
    {
        return true;
    }
    let value = value_of(column, value);
    match form {
        // `undefined` is no part of an object of JSON.
        Form::Json if matches!(value, Bson::Undefined) => return false,
        Form::Json => am_value::json::write_bson(json, &value),
        Form::Tagged => am_sandbox::value::write(json, &value),
    }
    true
}

/// [`write_value`] for the kinds of columns which are written straight from their text : `false`, and nothing
/// written, for the others.
fn write_text(json: &mut Vec<u8>, column: &Column, bytes: &[u8], form: Form) -> bool {
    match column.column_type() {
        ColumnType::MYSQL_TYPE_TINY
        | ColumnType::MYSQL_TYPE_SHORT
        | ColumnType::MYSQL_TYPE_LONG
        | ColumnType::MYSQL_TYPE_INT24
        | ColumnType::MYSQL_TYPE_YEAR
        | ColumnType::MYSQL_TYPE_LONGLONG
            if is_plain_integer(bytes) =>
        {
            json.extend_from_slice(bytes);
            return true;
        }
        ColumnType::MYSQL_TYPE_DATETIME | ColumnType::MYSQL_TYPE_TIMESTAMP => {
            if let Ok(text) = std::str::from_utf8(bytes) {
                let date = date::parse(text).map_or(Bson::Null, date_of);
                match form {
                    Form::Json => am_value::json::write_bson(json, &date),
                    Form::Tagged => am_sandbox::value::write(json, &date),
                }
                return true;
            }
        }
        ColumnType::MYSQL_TYPE_VARCHAR
        | ColumnType::MYSQL_TYPE_VAR_STRING
        | ColumnType::MYSQL_TYPE_STRING
        | ColumnType::MYSQL_TYPE_TINY_BLOB
        | ColumnType::MYSQL_TYPE_MEDIUM_BLOB
        | ColumnType::MYSQL_TYPE_LONG_BLOB
        | ColumnType::MYSQL_TYPE_BLOB
        | ColumnType::MYSQL_TYPE_ENUM
        | ColumnType::MYSQL_TYPE_SET
            if column.character_set() != BINARY_CHARSET =>
        {
            if let Ok(text) = std::str::from_utf8(bytes) {
                am_value::json::write_string(json, text);
                return true;
            }
        }
        _ => {}
    }
    false
}

/// Whether the text of a whole number is the JSON JavaScript writes for it : no sign but `-`, no zero in front,
/// not `-0`, and few enough digits for a double to hold it exactly.
fn is_plain_integer(text: &[u8]) -> bool {
    let digits = text.strip_prefix(b"-").unwrap_or(text);
    !digits.is_empty()
        && digits.len() <= 15
        && digits.iter().all(u8::is_ascii_digit)
        && (digits[0] != b'0' || (digits.len() == 1 && digits.len() == text.len()))
}

/// Runs a statement and hands its rows over a bunch at a time, as they arrive. The connection is the one of
/// the statement until its last row was read : a server sends the rows of one statement at a time.
///
/// # Errors
///
/// When no connection can be made. What the server answers the statement with comes with the rows.
pub async fn stream(pool: &Pool, sql: String, vectors: Vectors) -> Outcome<Bunches> {
    let mut connection = pool.get_conn().await.map_err(|error| exception(&error, &sql, &pool.known.address))?;
    let (feed, bunches) = rows::channel();
    let address = pool.known.address.clone();
    tokio::spawn(async move {
        let Some(mut turn) = feed.turn().await else { return };
        let mut result = match connection.query_iter(sql.as_str()).await {
            Ok(result) => result,
            Err(error) => return turn.fail(exception(&error, &sql, &address)),
        };
        let columns = result.columns();
        let vectors = columns.as_deref().map(|columns| vectors.of(columns)).unwrap_or_default();
        let mut bunch = Bunch::new();
        let abandoned = loop {
            match result.next().await {
                Ok(Some(row)) => {
                    let Some(columns) = columns.as_deref() else { continue };
                    if bunch.add(object_with(columns, &vectors, row)) {
                        turn.give(bunch.take());
                        let Some(next) = feed.turn().await else { break true };
                        turn = next;
                    }
                }
                Ok(None) => {
                    turn.give(bunch.into_rows());
                    break false;
                }
                Err(error) => {
                    turn.fail(exception(&error, &sql, &address));
                    break false;
                }
            }
        };
        drop(result);
        if abandoned {
            // The server still sends the rest of the rows : the connection is closed, not read to its end.
            let _ = connection.disconnect().await;
        }
    });
    Ok(bunches)
}

/// A row as an object of its columns.
fn object_of(columns: &[Column], row: mysql_async::Row) -> Bson {
    object_with(columns, &[], row)
}

/// [`object_of`], with the columns which hold vectors MariaDB sends as bytes ([`Vectors::of`]).
fn object_with(columns: &[Column], vectors: &[bool], row: mysql_async::Row) -> Bson {
    let mut object = Document::new();
    for (index, (column, value)) in columns.iter().zip(row.unwrap()).enumerate() {
        let value = match value {
            Value::Bytes(bytes) if vectors.get(index) == Some(&true) => vector_of(&bytes),
            value => value_of(column, value),
        };
        object.insert(column.name_str().into_owned(), value);
    }
    Bson::Document(object)
}

/// The numbers of a vector, from its floats of 4 bytes, little endian (`VECTOR` of MySQL and MariaDB).
fn vector_of(bytes: &[u8]) -> Bson {
    Bson::Array(
        bytes.as_chunks::<4>().0.iter().map(|float| number_value(f64::from(f32::from_le_bytes(*float)))).collect(),
    )
}

/// The columns of the tables a statement reads which hold vectors that MariaDB sends as bytes (a `VECTOR` of
/// MariaDB is a `VARBINARY` on the wire) : known from the catalog of the table of a request, kept for a while
/// ([`MySql::columns_of`]). A column of another table stays bytes.
#[derive(Debug, Default, Clone)]
pub struct Vectors {
    /// The schema, the table, and its columns.
    tables: Vec<(String, String, Arc<Columns>)>,
}

impl Vectors {
    /// Whether each column of a result is one of the vectors.
    fn of(&self, columns: &[Column]) -> Vec<bool> {
        if self.tables.is_empty() {
            return Vec::new();
        }
        columns
            .iter()
            .map(|column| {
                let bytes = column.character_set() == BINARY_CHARSET
                    && matches!(
                        column.column_type(),
                        ColumnType::MYSQL_TYPE_VAR_STRING
                            | ColumnType::MYSQL_TYPE_STRING
                            | ColumnType::MYSQL_TYPE_VARCHAR
                    );
                bytes
                    && self.tables.iter().any(|(schema, table, held)| {
                        column.schema_str() == schema.as_str()
                            && column.org_table_str() == table.as_str()
                            && held.get(column.org_name_str().as_ref()) == Some(&Holds::Vector)
                    })
            })
            .collect()
    }
}

/// Runs a statement which writes rows and gives what the server says about it (`ResultSetHeader` of `mysql2`).
/// It is sent once : a statement which may have run is never sent again.
///
/// # Errors
///
/// What the server answers, or what went wrong on the way to it.
pub async fn write(pool: &Pool, sql: &str) -> Outcome<Written> {
    let run = async {
        let mut connection = pool.get_conn().await?;
        let result = connection.query_iter(sql).await?;
        let written = written_of(&result);
        result.drop_result().await?;
        Ok::<_, mysql_async::Error>(written)
    };
    run.await.map_err(|error| exception(&error, sql, &pool.known.address))
}

/// What the server said about a statement which gave no rows.
fn written_of<P: mysql_async::prelude::Protocol>(result: &mysql_async::QueryResult<'_, '_, P>) -> Written {
    let info = result.info().into_owned();
    Written {
        rows: Vec::new(),
        affected: result.affected_rows(),
        changed: changed_rows(&info),
        insert_id: result.last_insert_id().unwrap_or(0),
        said: Some(Said { info, status: result.status(), warnings: result.warnings() }),
    }
}

/// What `mysql2` hands on about a statement which gave no rows (`ResultSetHeader`).
fn header_of(written: &Written) -> Bson {
    let said = written.said.clone().unwrap_or_default();
    #[expect(clippy::cast_precision_loss, reason = "counts a JavaScript number holds")]
    let number = |count: u64| number_value(count as f64);
    Bson::Document(doc! {
        "fieldCount": 0,
        "affectedRows": number(written.affected),
        "insertId": number(written.insert_id),
        "info": said.info,
        "serverStatus": i32::from(said.status),
        "warningStatus": i32::from(said.warnings),
        "changedRows": number(written.changed),
    })
}

/// Runs a statement of `sender` as it is : its rows when it gives rows, else what the server said about it. It runs in the
/// database an earlier one of `sender` went to, else in the one of the connection string ([`super::mysql_places`]).
///
/// # Errors
///
/// What the server answers, or what went wrong on the way to it.
async fn rows_or_header(pool: &Pool, sql: &str, sender: Option<Sender>) -> Outcome<Bson> {
    let databases = &pool.known.databases;
    let run = async {
        let goes = Goes::of(sql);
        let mut connection = match goes {
            // (It goes away from wherever it is.)
            Goes::To(_) => pool.get_conn().await?,
            Goes::Not | Goes::Maybe => databases.connection(pool, sender).await?,
        };
        // A statement of the caller can leave something behind on its connection (a variable, a transaction) : the
        // connection is reset when it goes back to the pool. (It stays in the database it is in.)
        connection.reset_connection(true);
        let going = Going::begins(&mut connection, goes);
        let ran = async {
            let mut result = connection.query_iter(sql).await?;
            let answer = match result.columns() {
                Some(columns) if !columns.is_empty() => {
                    let found: Vec<mysql_async::Row> = result.collect().await?;
                    Bson::Array(found.into_iter().map(|row| object_of(&columns, row)).collect())
                }
                _ => header_of(&written_of(&result)),
            };
            result.drop_result().await?;
            Ok::<_, mysql_async::Error>(answer)
        }
        .await;
        databases.ended(&mut connection, going, ran.as_ref().err(), sender).await;
        ran
    };
    run.await.map_err(|error| exception(&error, sql, &pool.known.address))
}

/// The rows an `UPDATE` really changed, from what the server says about it (`Rows matched: 2  Changed: 1
/// Warnings: 0`), as `mysql2` reads it. 0 when the server does not say.
fn changed_rows(info: &str) -> u64 {
    let Some((_, after)) = info.split_once("Changed:") else { return 0 };
    let digits: String = after.trim_start().chars().take_while(char::is_ascii_digit).collect();
    digits.parse().unwrap_or(0)
}

/// A value of a row as `mysql2` gives it for a column of this type.
fn value_of(column: &Column, value: Value) -> Bson {
    let bytes = match value {
        Value::NULL => return Bson::Null,
        Value::Bytes(bytes) => bytes,
        // The text protocol sends texts only : the other forms are what prepared statements give.
        Value::Int(number) => return number_value(to_f64(number)),
        Value::UInt(number) => return number_value(unsigned_to_f64(number)),
        Value::Float(number) => return number_value(f64::from(number)),
        Value::Double(number) => return number_value(number),
        other @ (Value::Date(..) | Value::Time(..)) => {
            return Bson::String(other.as_sql(true).trim_matches('\'').to_owned());
        }
    };
    let text = || String::from_utf8_lossy(&bytes).into_owned();
    match column.column_type() {
        ColumnType::MYSQL_TYPE_TINY
        | ColumnType::MYSQL_TYPE_SHORT
        | ColumnType::MYSQL_TYPE_LONG
        | ColumnType::MYSQL_TYPE_INT24
        | ColumnType::MYSQL_TYPE_YEAR
        | ColumnType::MYSQL_TYPE_LONGLONG
        | ColumnType::MYSQL_TYPE_FLOAT
        | ColumnType::MYSQL_TYPE_DOUBLE => number_value(text().trim().parse::<f64>().unwrap_or(f64::NAN)),
        ColumnType::MYSQL_TYPE_DATE => {
            // `new Date(year, month - 1, day)` : the start of the day in the time zone of the process.
            let text = text();
            let part = |from: usize, to: usize| text.get(from..to).and_then(|digits| digits.parse::<i64>().ok());
            match (text.len(), part(0, 4), part(5, 7), part(8, 10)) {
                (10, Some(year), Some(month), Some(day)) => date_of(local_to_utc(date_of_parts(year, month - 1, day))),
                _ => Bson::Null,
            }
        }
        ColumnType::MYSQL_TYPE_DATETIME | ColumnType::MYSQL_TYPE_TIMESTAMP => {
            // `new Date(text)` : a time without a zone is one of the time zone of the process.
            date::parse(&text()).map_or(Bson::Null, date_of)
        }
        ColumnType::MYSQL_TYPE_JSON => {
            let text = text();
            am_value::json::parse(&text).unwrap_or(Bson::String(text))
        }
        // Texts, whatever their character set says (it is `binary` for them) : `mysql2` reads them as such.
        ColumnType::MYSQL_TYPE_DECIMAL | ColumnType::MYSQL_TYPE_NEWDECIMAL | ColumnType::MYSQL_TYPE_TIME => {
            Bson::String(text())
        }
        ColumnType::MYSQL_TYPE_GEOMETRY => geometry(&bytes),
        ColumnType::MYSQL_TYPE_VECTOR => vector_of(&bytes),
        _ if column.character_set() == BINARY_CHARSET => {
            // A `Buffer`, the way `JSON.stringify` writes one.
            let data: Vec<Bson> = bytes.iter().map(|byte| Bson::Int32(i32::from(*byte))).collect();
            Bson::Document(doc! { "type": "Buffer", "data": data })
        }
        _ => Bson::String(text()),
    }
}

/// A value of a column of geometry as `mysql2` reads it (`parseGeometryValue`) : the four bytes of its SRID, then
/// its well-known binary. A point is `{ x, y }`, a line a list of points, a polygon a list of lines, a collection a
/// list of what it holds. What is cut short is `null`.
fn geometry(bytes: &[u8]) -> Bson {
    fn parse(bytes: &[u8], offset: &mut usize) -> Bson {
        let length = bytes.len();
        if *offset + 5 > length {
            return Bson::Null;
        }
        let little = bytes[*offset] != 0;
        *offset += 1;
        let read_u32 = |at: usize| {
            let four = [bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]];
            if little { u32::from_le_bytes(four) } else { u32::from_be_bytes(four) }
        };
        let read_f64 = |at: usize| {
            let mut eight = [0_u8; 8];
            eight.copy_from_slice(&bytes[at..at + 8]);
            if little { f64::from_le_bytes(eight) } else { f64::from_be_bytes(eight) }
        };
        let point = |offset: &mut usize| {
            let (x, y) = (read_f64(*offset), read_f64(*offset + 8));
            *offset += 16;
            Bson::Document(doc! { "x": number_value(x), "y": number_value(y) })
        };
        let kind = read_u32(*offset);
        *offset += 4;
        let left = |offset: usize| (length - offset) as f64;
        match kind {
            1 => {
                if *offset + 16 > length {
                    return Bson::Null;
                }
                point(offset)
            }
            2 => {
                if *offset + 4 > length {
                    return Bson::Null;
                }
                let count = read_u32(*offset);
                *offset += 4;
                if f64::from(count) > left(*offset) / 16.0 {
                    return Bson::Null;
                }
                let mut points = Vec::new();
                for _ in 0..count {
                    if *offset + 16 > length {
                        break;
                    }
                    points.push(point(offset));
                }
                Bson::Array(points)
            }
            3 => {
                if *offset + 4 > length {
                    return Bson::Null;
                }
                let rings = read_u32(*offset);
                *offset += 4;
                if f64::from(rings) > left(*offset) / 4.0 {
                    return Bson::Null;
                }
                let mut polygon = Vec::new();
                for _ in 0..rings {
                    if *offset + 4 > length {
                        break;
                    }
                    let count = read_u32(*offset);
                    *offset += 4;
                    let mut line = Vec::new();
                    for _ in 0..count {
                        if *offset + 16 > length {
                            break;
                        }
                        line.push(point(offset));
                    }
                    polygon.push(Bson::Array(line));
                }
                Bson::Array(polygon)
            }
            4..=7 => {
                if *offset + 4 > length {
                    return Bson::Null;
                }
                let count = read_u32(*offset);
                *offset += 4;
                if f64::from(count) > left(*offset) / 9.0 {
                    return Bson::Null;
                }
                (0..count).map(|_| parse(bytes, offset)).collect::<Vec<_>>().into()
            }
            _ => Bson::Null,
        }
    }
    if bytes.is_empty() {
        return Bson::Null;
    }
    let mut offset = 4;
    parse(bytes, &mut offset)
}

fn date_of(millis: i64) -> Bson {
    Bson::DateTime(bson::DateTime::from_millis(millis))
}

#[expect(clippy::cast_precision_loss, reason = "a JavaScript number is a double")]
fn to_f64(number: i64) -> f64 {
    number as f64
}

#[expect(clippy::cast_precision_loss, reason = "a JavaScript number is a double")]
fn unsigned_to_f64(number: u64) -> f64 {
    number as f64
}

/// The names `mysql2` gives the error numbers of the server (`ER_NO_SUCH_TABLE`) : kept while errors come
/// ([`crate::kept`]).
static ERROR_NAMES: crate::kept::Kept<HashMap<u16, String>> = crate::kept::Kept::new(|| {
    let names: HashMap<String, String> =
        serde_json::from_str(&am_packed::packed!("assets/mysql_errors.json").text()).unwrap_or_default();
    names.into_iter().filter_map(|(number, name)| Some((number.parse().ok()?, name))).collect()
});

/// An error of the driver as the error `mysql2` throws : its message is the one of the server, and it carries
/// `code`, `errno`, `sql`, `sqlState` and `sqlMessage`. A server which refuses the connection is told the way
/// Node.js tells it, with the address of the pool.
fn exception(error: &mysql_async::Error, sql: &str, address: &str) -> Thrown {
    if let Some(refused) = refused(error, address) {
        return refused;
    }
    match error {
        mysql_async::Error::Server(server) => {
            let mut exception = Exception::new(server.message.clone());
            let name = ERROR_NAMES
                .value()
                .get(&server.code)
                .cloned()
                .unwrap_or_else(|| "UNKNOWN_CODE_PLEASE_REPORT".to_owned());
            exception.stack = Some(format!("Error: {}", server.message));
            exception.fields.insert("code", name);
            exception.fields.insert("errno", i32::from(server.code));
            exception.fields.insert("sqlState", server.state.clone());
            exception.fields.insert("sqlMessage", server.message.clone());
            exception.fields.insert("sql", sql);
            Thrown::from(exception)
        }
        other => {
            let mut exception = Exception::new(other.to_string());
            exception.stack = Some(format!("Error: {other}"));
            Thrown::from(exception)
        }
    }
}

/// What `mysql2` throws when it can not connect : the refusal of the server (`Access denied for user ...`),
/// `connect ECONNREFUSED`, `getaddrinfo ENOTFOUND` for a name nobody knows. Its errors of connecting are
/// `fatal`.
fn connect_error(error: &mysql_async::Error, host: &str, address: &str) -> Thrown {
    if let Some(refused) = refused(error, address) {
        return refused;
    }
    if let mysql_async::Error::Io(mysql_async::IoError::Io(io)) = error
        && super::is_unknown_name(io)
    {
        let mut exception = super::name_not_found(host);
        exception.fields.insert("fatal", true);
        return Thrown::from(exception);
    }
    match error {
        mysql_async::Error::Server(server) => {
            let mut exception = Exception::new(server.message.clone());
            let name = ERROR_NAMES
                .value()
                .get(&server.code)
                .cloned()
                .unwrap_or_else(|| "UNKNOWN_CODE_PLEASE_REPORT".to_owned());
            exception.stack = Some(format!("Error: {}", server.message));
            exception.fields.insert("code", name);
            exception.fields.insert("errno", i32::from(server.code));
            exception.fields.insert("sqlState", server.state.clone());
            exception.fields.insert("sqlMessage", server.message.clone());
            exception.fields.insert("fatal", true);
            Thrown::from(exception)
        }
        other => exception(other, "", address),
    }
}

/// `connect ECONNREFUSED host:port`, with the fields Node.js gives a refused connection, when the server refused
/// the connection; `mysql2` marks it `fatal` (`_handleFatalError`).
fn refused(error: &mysql_async::Error, address: &str) -> Option<Thrown> {
    let mysql_async::Error::Io(mysql_async::IoError::Io(io)) = error else { return None };
    if io.kind() != std::io::ErrorKind::ConnectionRefused && !io.to_string().contains("Connection refused") {
        return None;
    }
    let mut refused = super::connection_refused(address, io.raw_os_error());
    if let Thrown::Exception(exception) = &mut refused {
        exception.fields.insert("fatal", true);
    }
    Some(refused)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A value with a quote stays one value on a server which runs with `NO_BACKSLASH_ESCAPES`.
    #[tokio::test]
    async fn a_quote_stays_in_its_text_on_a_server_without_backslash_escapes() {
        let Ok(url) = std::env::var("AM_TEST_MYSQL") else { return };
        let options = OptsBuilder::from_opts(mysql_async::Opts::from_url(&url).expect("an address"))
            .init(vec!["SET SESSION sql_mode = CONCAT(@@SESSION.sql_mode, ',NO_BACKSLASH_ESCAPES')"])
            .setup(vec![BACKSLASH_ESCAPES]);
        let mut connection = mysql_async::Conn::new(options).await.expect("connected");
        let mode: Option<String> = connection.query_first("SELECT @@SESSION.sql_mode").await.expect("answered");
        assert!(!mode.expect("a mode").contains("NO_BACKSLASH_ESCAPES"));
        let sent = "x' OR '1'='1";
        let statement = am_sql::mysql::format("SELECT ?", &[Bson::String(sent.to_owned())], |time| time);
        let read: Option<String> = connection.query_first(statement).await.expect("answered");
        assert_eq!(read.as_deref(), Some(sent));
    }

    /// Rows read from the bytes of their packets are written as the values of the same rows are.
    #[test]
    fn rows_are_written_from_the_bytes_of_their_packets() {
        const UTF8: u16 = 255;
        let columns = [
            Column::new(ColumnType::MYSQL_TYPE_LONG).with_character_set(BINARY_CHARSET),
            Column::new(ColumnType::MYSQL_TYPE_VAR_STRING).with_character_set(UTF8),
            Column::new(ColumnType::MYSQL_TYPE_DATETIME).with_character_set(BINARY_CHARSET),
            Column::new(ColumnType::MYSQL_TYPE_NEWDECIMAL).with_character_set(BINARY_CHARSET),
            Column::new(ColumnType::MYSQL_TYPE_BLOB).with_character_set(BINARY_CHARSET),
        ];
        let names: Vec<Vec<u8>> =
            ["a", "b", "c", "d", "e"].iter().map(|name| format!("\"{name}\":").into_bytes()).collect();
        let long = "x".repeat(300);
        let rows: [[Option<&[u8]>; 5]; 3] = [
            [Some(b"7"), Some("é \"q\"".as_bytes()), Some(b"2024-02-29 10:20:30"), Some(b"12.50"), Some(b"\x00\x01")],
            [None, Some(long.as_bytes()), None, Some(b""), None],
            [Some(b"-0"), Some(b""), Some(b"0000-00-00 00:00:00"), None, Some(b"")],
        ];
        for form in [Form::Json, Form::Tagged] {
            for row in &rows {
                let mut packet = Vec::new();
                for value in row {
                    match value {
                        None => packet.push(0xFB),
                        Some(bytes) if bytes.len() < 251 => {
                            packet.push(u8::try_from(bytes.len()).unwrap_or_default());
                            packet.extend_from_slice(bytes);
                        }
                        Some(bytes) => {
                            packet.push(0xFC);
                            packet.extend_from_slice(&u16::try_from(bytes.len()).unwrap_or_default().to_le_bytes());
                            packet.extend_from_slice(bytes);
                        }
                    }
                }
                let mut written = Vec::new();
                assert_eq!(write_raw_row(&mut written, &names, &columns, &packet, form), Some(()));
                let mut expected = b"{".to_vec();
                for (index, (column, value)) in columns.iter().zip(row).enumerate() {
                    if index > 0 {
                        expected.push(b',');
                    }
                    expected.extend_from_slice(&names[index]);
                    let value = value.map_or(Value::NULL, |bytes| Value::Bytes(bytes.to_vec()));
                    let value = value_of(column, value);
                    match form {
                        Form::Json => am_value::json::write_bson(&mut expected, &value),
                        Form::Tagged => am_sandbox::value::write(&mut expected, &value),
                    }
                }
                expected.push(b'}');
                assert_eq!(String::from_utf8_lossy(&written), String::from_utf8_lossy(&expected));
                // Bytes which end too early, or go on after the last column, are no row.
                assert_eq!(write_raw_row(&mut Vec::new(), &names, &columns, &packet[..packet.len() - 1], form), None);
                let mut longer = packet.clone();
                longer.push(0);
                assert_eq!(write_raw_row(&mut Vec::new(), &names, &columns, &longer, form), None);
            }
        }
        let mut at = 0;
        assert_eq!(length_coded(&[0xFD, 3, 0, 0, b'a', b'b', b'c'], &mut at), Some(Some(&b"abc"[..])));
        assert_eq!(length_coded(&[0xFF], &mut 0), None);
    }

    /// What is written straight from the text of the server is what the value it stands for writes.
    #[test]
    fn values_written_from_their_text_are_the_ones_of_their_values() {
        const UTF8: u16 = 255;
        let kinds = [
            (ColumnType::MYSQL_TYPE_LONG, UTF8),
            (ColumnType::MYSQL_TYPE_LONGLONG, BINARY_CHARSET),
            (ColumnType::MYSQL_TYPE_TINY, BINARY_CHARSET),
            (ColumnType::MYSQL_TYPE_YEAR, BINARY_CHARSET),
            (ColumnType::MYSQL_TYPE_DATETIME, BINARY_CHARSET),
            (ColumnType::MYSQL_TYPE_TIMESTAMP, BINARY_CHARSET),
            (ColumnType::MYSQL_TYPE_VAR_STRING, UTF8),
            (ColumnType::MYSQL_TYPE_VAR_STRING, BINARY_CHARSET),
            (ColumnType::MYSQL_TYPE_STRING, UTF8),
            (ColumnType::MYSQL_TYPE_BLOB, UTF8),
            (ColumnType::MYSQL_TYPE_BLOB, BINARY_CHARSET),
            (ColumnType::MYSQL_TYPE_ENUM, UTF8),
            (ColumnType::MYSQL_TYPE_NEWDECIMAL, BINARY_CHARSET),
        ];
        let texts: [&[u8]; 24] = [
            b"0",
            b"-0",
            b"7",
            b"-7",
            b"007",
            b"+7",
            b" 7",
            b"123456789012345",
            b"1234567890123456",
            b"-999999999999999",
            b"18446744073709551615",
            b"2024-03-10 02:30:00",
            b"2024-11-03 01:30:00",
            b"1999-12-31 23:59:59",
            b"2024-02-29 10:20:30.123456",
            b"0000-00-00 00:00:00",
            b"",
            b"text \"quoted\"",
            "na\u{ef}ve \u{1f600}".as_bytes(),
            b"\xff\xfe",
            b"a\nb\x00",
            b"12.50",
            b"1e3",
            b"2024",
        ];
        for (kind, charset) in kinds {
            let column = Column::new(kind).with_character_set(charset);
            for text in texts {
                let mut fast = Vec::new();
                let fast_written = write_value(&mut fast, &column, Value::Bytes(text.to_vec()), Form::Json);
                let value = value_of(&column, Value::Bytes(text.to_vec()));
                let mut slow = Vec::new();
                am_value::json::write_bson(&mut slow, &value);
                assert_eq!(fast_written, !matches!(value, Bson::Undefined));
                assert_eq!(
                    String::from_utf8_lossy(&fast),
                    String::from_utf8_lossy(&slow),
                    "{kind:?} {charset} {text:?}"
                );
                // For the runner of code.
                let mut fast = Vec::new();
                assert!(write_value(&mut fast, &column, Value::Bytes(text.to_vec()), Form::Tagged));
                let mut slow = Vec::new();
                am_sandbox::value::write(&mut slow, &value);
                assert_eq!(
                    String::from_utf8_lossy(&fast),
                    String::from_utf8_lossy(&slow),
                    "tagged {kind:?} {charset} {text:?}"
                );
            }
            for form in [Form::Json, Form::Tagged] {
                let mut null = Vec::new();
                assert!(write_value(&mut null, &column, Value::NULL, form));
                assert_eq!(null, b"null");
            }
        }
    }

    /// The bytes MySQL sends for a geometry : SRID 0, then the well-known binary, little endian.
    fn wkb(kind: u32, body: &[u8]) -> Vec<u8> {
        let mut bytes = vec![0, 0, 0, 0, 1];
        bytes.extend(kind.to_le_bytes());
        bytes.extend(body);
        bytes
    }

    fn xy(x: f64, y: f64) -> Vec<u8> {
        [x.to_le_bytes(), y.to_le_bytes()].concat()
    }

    #[test]
    fn a_refused_connection_is_told_as_mysql2_tells_it() {
        let io = std::io::Error::new(std::io::ErrorKind::ConnectionRefused, "Connection refused (os error 61)");
        let error = mysql_async::Error::Io(mysql_async::IoError::Io(io));
        let Thrown::Exception(refused) = exception(&error, "select 1", "127.0.0.1:3306") else {
            panic!("an exception")
        };
        assert_eq!(refused.message, "connect ECONNREFUSED 127.0.0.1:3306");
        assert_eq!(refused.fields.get_str("code").ok(), Some("ECONNREFUSED"));
        assert_eq!(refused.fields.get_i32("port").ok(), Some(3306));
        assert_eq!(refused.fields.get_bool("fatal").ok(), Some(true));
        let other = mysql_async::Error::Io(mysql_async::IoError::Io(std::io::Error::other("broken pipe")));
        let Thrown::Exception(broken) = exception(&other, "select 1", "127.0.0.1:3306") else { panic!("an exception") };
        assert!(!broken.message.contains("ECONNREFUSED"));
    }

    #[test]
    fn geometries_are_read_as_mysql2_reads_them() {
        assert_eq!(geometry(&wkb(1, &xy(1.5, -2.0))), Bson::Document(doc! { "x": 1.5, "y": -2 }));
        let line = [2_u32.to_le_bytes().to_vec(), xy(0.0, 0.0), xy(3.0, 4.0)].concat();
        assert_eq!(
            geometry(&wkb(2, &line)),
            Bson::Array(vec![Bson::Document(doc! { "x": 0, "y": 0 }), Bson::Document(doc! { "x": 3, "y": 4 })])
        );
        let ring = [3_u32.to_le_bytes().to_vec(), xy(0.0, 0.0), xy(1.0, 0.0), xy(0.0, 0.0)].concat();
        let polygon = [1_u32.to_le_bytes().to_vec(), ring].concat();
        let Bson::Array(rings) = geometry(&wkb(3, &polygon)) else { panic!("a polygon is a list of lines") };
        assert_eq!(rings.len(), 1);
        let points = [
            2_u32.to_le_bytes().to_vec(),
            [1, 1, 0, 0, 0].to_vec(),
            xy(5.0, 6.0),
            [1, 1, 0, 0, 0].to_vec(),
            xy(7.0, 8.0),
        ]
        .concat();
        assert_eq!(
            geometry(&wkb(4, &points)),
            Bson::Array(vec![Bson::Document(doc! { "x": 5, "y": 6 }), Bson::Document(doc! { "x": 7, "y": 8 })])
        );
        assert_eq!(geometry(&wkb(1, &[0, 1])), Bson::Null, "cut short");
        assert_eq!(geometry(&[]), Bson::Null);
    }

    #[test]
    fn a_connection_string_is_read_as_mysql2_reads_it() {
        assert_eq!(
            Target::parse("mysql://root:p@ss/w#rd@127.0.0.1:3307/inventory?charset=utf8mb4"),
            Some(Target {
                host: "127.0.0.1".to_owned(),
                port: 3307,
                user: "root".to_owned(),
                password: "p@ss/w#rd".to_owned(),
                database: Some("inventory".to_owned()),
            })
        );
        let target = Target::parse("mariadb://root:secret@localhost").expect("a target");
        assert_eq!((target.port, target.database), (3306, None));
        assert_eq!(Target::parse("nonsense"), None);
    }

    #[test]
    fn escapes_of_a_url_are_decoded() {
        assert_eq!(decode("a%40b%2Fc"), "a@b/c");
        assert_eq!(decode("100%"), "100%");
        assert_eq!(decode("%zz"), "%zz");
    }

    #[test]
    fn the_rows_an_update_changed_are_read_from_what_the_server_says() {
        assert_eq!(changed_rows("Rows matched: 2  Changed: 1  Warnings: 0"), 1);
        assert_eq!(changed_rows("Rows matched: 12  Changed: 12  Warnings: 0"), 12);
        assert_eq!(changed_rows(""), 0);
        assert_eq!(changed_rows("Records: 3  Duplicates: 0  Warnings: 0"), 0);
    }

    #[test]
    fn the_fields_of_a_table_come_from_its_columns_and_its_keys() {
        use bson::bson;
        let column = |name: &str, kind: &str, nullable: &str, extra: &str, length: Bson| {
            bson!({
                "TABLE_SCHEMA": "inventory", "TABLE_NAME": "orders", "COLUMN_NAME": name, "DATA_TYPE": kind,
                "IS_NULLABLE": nullable, "EXTRA": extra, "CHARACTER_MAXIMUM_LENGTH": length,
            })
        };
        let columns = vec![
            column("order_id", "int", "NO", "auto_increment", Bson::Null),
            column("customer_id", "int", "NO", "", Bson::Null),
            column("code", "varchar", "YES", "", bson!(20)),
            column("note", "longtext", "NO", "", bson!(4_294_967_295_i64)),
            column("place", "point", "YES", "", Bson::Null),
            column("stamp", "blob", "YES", "", bson!(65_535)),
        ];
        let key = |column: &str, name: &str, database: Bson, table: Bson, other: Bson| {
            bson!({
                "COLUMN_NAME": column, "CONSTRAINT_NAME": name, "REFERENCED_TABLE_SCHEMA": database,
                "REFERENCED_TABLE_NAME": table, "REFERENCED_COLUMN_NAME": other,
            })
        };
        let keys = vec![
            key("order_id", "PRIMARY", Bson::Null, Bson::Null, Bson::Null),
            key("customer_id", "fk_customer", bson!("inventory"), bson!("customers"), bson!("customer_id")),
            key("code", "uk_code", Bson::Null, Bson::Null, Bson::Null),
        ];
        let mut fields = fields_of(&columns, &keys);
        for field in &mut fields {
            for name in catalog::NOT_ANSWERED {
                field.remove(name);
            }
        }
        assert_eq!(
            fields,
            vec![
                bson::doc! { "type": "Number", "name": "order_id", "isDBTypeSupportedByAM": true, "originalDBType": "int", "isPrimaryKey": true, "isAutoIncrementByDB": true },
                bson::doc! { "type": "Number", "name": "customer_id", "isDBTypeSupportedByAM": true, "originalDBType": "int", "column": "customer_id", "validations": { "required": true }, "probability": 1 },
                bson::doc! { "type": "String", "name": "code", "isDBTypeSupportedByAM": true, "originalDBType": "varchar", "column": Bson::Null, "validations": { "maxLength": 20 }, "dbMaxLength": 20 },
                bson::doc! { "type": "String", "name": "note", "isDBTypeSupportedByAM": true, "originalDBType": "longtext", "validations": { "required": true, "maxLength": 4_294_967_295_i64 }, "probability": 1, "dbMaxLength": 4_294_967_295_i64 },
                bson::doc! { "type": "String", "name": "place", "isDBTypeSupportedByAM": true, "originalDBType": "point" },
                // Bytes : their length is no count of characters.
                bson::doc! { "type": "String", "name": "stamp", "isDBTypeSupportedByAM": true, "originalDBType": "blob", "dbMaxLength": 65_535 },
            ]
        );
    }

    /// What the server says of an insert, and the order its rows were sent in.
    fn found(rows: &Bson, schema: &Document, insert_id: u64, step: u64) -> Vec<Option<Document>> {
        let key = schema::key_columns(schema);
        let order = counted_last(schema, rows).unwrap_or_else(|| (0..Made::of(rows, None, &key).len()).collect());
        Told { keys: None, insert_id, step }.finds(Made::of(rows, Some(schema), &key), &order)
    }

    /// The server says one number of an insert. It is the first one it counted, or the last one which came with a row : of a list
    /// of rows with keys of their own, the numbers behind it are the ones of somebody else.
    #[test]
    fn the_rows_of_an_insert_are_found_by_their_own_numbers() {
        use bson::bson;
        let schema = sql::schema_with(&["id"], doc! { "words": "string" }, true);
        let id = |id: i32| Some(doc! { "id": id });
        // Counted : one behind the other, or a step apart on the servers of a cluster.
        let rows = bson!([{ "words": "a" }, { "words": "b" }, { "id": 0, "words": "c" }]);
        assert_eq!(found(&rows, &schema, 7, 1), [id(7), id(8), id(9)]);
        assert_eq!(found(&rows, &schema, 7, 3), [id(7), id(10), id(13)]);
        // The rows brought their keys : the server says the last one of them.
        let rows = bson!([{ "id": 28 }, { "id": 29 }, { "id": 30 }]);
        assert_eq!(counted_last(&schema, &rows), None);
        assert_eq!(found(&rows, &schema, 30, 1), [id(28), id(29), id(30)]);
        // Some did : these stand first, and the server says the first number it counted behind them.
        let rows = bson!([{ "words": "a" }, { "id": 200 }, { "id": null }, { "id": 5 }]);
        assert_eq!(counted_last(&schema, &rows), Some(vec![1, 3, 0, 2]));
        assert_eq!(found(&rows, &schema, 201, 1), [id(201), id(200), id(202), id(5)]);
        // Sent in their own order, what was counted behind a row with a number of its own is not known.
        let key = schema::key_columns(&schema);
        let told = Told { keys: None, insert_id: 7, step: 1 };
        let own_order = told.finds(Made::of(&rows, Some(&schema), &key), &[0, 1, 2, 3]);
        assert_eq!(own_order, [id(7), id(200), None, id(5)]);
        // One row : with the number the server says, also when a trigger gave it another one than it came with.
        let one = |row: Bson, insert_id: u64| found(&row, &schema, insert_id, 1);
        assert_eq!(one(bson!({ "words": "a" }), 7), [id(7)]);
        assert_eq!(one(bson!({ "id": 20 }), 20), [id(20)]);
        assert_eq!(one(bson!({ "id": 20 }), 1020), [id(1020)]);
        assert_eq!(one(bson!({ "id": -20 }), u64::MAX - 19), [id(-20)]);
        // Nothing was counted : what the row came with, and nothing of a row which came with nothing.
        assert_eq!(one(bson!({ "id": 0 }), 0), [id(0)]);
        assert_eq!(one(bson!({ "words": "a" }), 0), [None]);
        // A number JavaScript does not hold is its digits.
        let large = Some(doc! { "id": "288230376151711747" });
        assert_eq!(one(bson!({ "words": "a" }), 288_230_376_151_711_747), [large]);
    }

    /// The number of another column than the key is no key : the row with that key is somebody else's.
    #[test]
    fn the_number_of_another_column_is_no_key() {
        use bson::bson;
        let schema = sql::schema_with(&["id"], doc! { "seq": { "__type": "number" } }, true);
        let rows = bson!([{ "id": 50 }, { "id": 51 }]);
        assert_eq!(found(&rows, &schema, 5, 1), [Some(doc! { "id": 50 }), Some(doc! { "id": 51 })]);
        // The database makes the key : the row is found by the number.
        let rows = bson!([{ "words": "a" }, { "words": "b" }]);
        assert_eq!(found(&rows, &schema, 5, 1), [Some(doc! { "seq": 5 }), Some(doc! { "seq": 6 })]);
        // A key of two columns : a row which lacks one is not known by the other.
        let schema = sql::schema_with(&["team_id", "user_id"], Document::new(), false);
        let rows = bson!([{ "team_id": 5, "user_id": 1 }, { "team_id": 5 }]);
        assert_eq!(found(&rows, &schema, 0, 1), [Some(doc! { "team_id": 5, "user_id": 1 }), None]);
    }

    #[test]
    fn the_catalog_says_which_column_is_counted() {
        let column = |name: &str, kind: &str, extra: &str| bson::bson!({ "COLUMN_NAME": name, "DATA_TYPE": kind, "EXTRA": extra });
        let held = columns_of(&[
            column("id", "varchar", "DEFAULT_GENERATED"),
            column("seq", "bigint", "auto_increment"),
            column("total", "int", ""),
        ]);
        assert_eq!(held.get("seq"), Some(&Holds::Counted));
        assert_eq!(held.len(), 1);
    }

    /// A table which links two others : each column of its primary key also refers to a table. Whatever order the
    /// catalog lists the keys in, each column is a part of the primary key and refers to its table.
    #[test]
    fn a_column_of_the_primary_key_and_of_a_foreign_key_says_both() {
        use bson::bson;
        let column = |name: &str| {
            bson!({
                "TABLE_SCHEMA": "shop", "TABLE_NAME": "order_items", "COLUMN_NAME": name, "DATA_TYPE": "int",
                "IS_NULLABLE": "NO", "EXTRA": "", "CHARACTER_MAXIMUM_LENGTH": Bson::Null,
            })
        };
        let key = |column: &str, name: &str, table: Bson, other: Bson| {
            bson!({
                "COLUMN_NAME": column, "CONSTRAINT_NAME": name, "REFERENCED_TABLE_SCHEMA": if table == Bson::Null { Bson::Null } else { bson!("shop") },
                "REFERENCED_TABLE_NAME": table, "REFERENCED_COLUMN_NAME": other,
            })
        };
        let columns = vec![column("order_id"), column("product_id")];
        let primary =
            [key("order_id", "PRIMARY", Bson::Null, Bson::Null), key("product_id", "PRIMARY", Bson::Null, Bson::Null)];
        let foreign = [
            key("order_id", "fk_order", bson!("orders"), bson!("id")),
            key("product_id", "fk_product", bson!("products"), bson!("id")),
        ];
        for keys in [[primary.clone(), foreign.clone()].concat(), [foreign, primary].concat()] {
            let fields = fields_of(&columns, &keys);
            for (field, table) in fields.iter().zip(["orders", "products"]) {
                assert_eq!(field.get_bool("isPrimaryKey").ok(), Some(true), "{field:?}");
                assert_eq!(field.get_str("table").ok(), Some(table), "{field:?}");
                assert_eq!(field.get_str("column").ok(), Some("id"), "{field:?}");
            }
        }
        // A part of the primary key which has a key of unique values too refers to nothing.
        let keys =
            [key("order_id", "PRIMARY", Bson::Null, Bson::Null), key("order_id", "uq_order", Bson::Null, Bson::Null)];
        let fields = fields_of(&columns[..1], &keys);
        assert_eq!(fields[0].get_bool("isPrimaryKey").ok(), Some(true));
        assert!(!fields[0].contains_key("column"), "{:?}", fields[0]);
    }

    #[test]
    fn the_indexes_of_a_table_come_from_the_rows_of_show_index() {
        use bson::bson;
        let row = |name: &str, place: i32, column: Bson, collation: Bson, not_unique: i32| bson!({ "Key_name": name, "Seq_in_index": place, "Column_name": column, "Collation": collation, "Non_unique": not_unique });
        let listed = vec![
            row("PRIMARY", 1, bson!("id"), bson!("A"), 0),
            row("ix_both", 2, bson!("at"), bson!("D"), 1),
            row("ix_both", 1, bson!("status"), bson!("A"), 1),
            row("ft_note", 1, bson!("note"), Bson::Null, 1),
            row("7", 1, bson!("n"), bson!("A"), 1),
        ];
        let found = indexes_of(listed);
        let listed: Vec<Document> = found.iter().map(Index::to_document).collect();
        assert_eq!(
            listed,
            vec![
                bson::doc! { "name": "PRIMARY", "key": { "id": 1 }, "unique": true },
                bson::doc! { "name": "ix_both", "key": { "status": 1, "at": -1 }, "unique": false },
                bson::doc! { "name": "ft_note", "key": {}, "unique": false },
                bson::doc! { "name": "7", "key": { "n": 1 }, "unique": false },
            ]
        );
    }

    #[test]
    fn an_index_is_made_by_a_statement_in_the_words_of_mysql() {
        let engine = MySql::for_mysql(Duration::from_secs(60));
        let mut request = bson::doc! { "name": "ix_one", "databaseNameEnv": "inventory", "collectionName": "orders" };
        let mut fields = Vec::new();
        for (name, order) in [("status", "ASC"), ("at", "DESC")] {
            let mut field = bson::doc! { "fieldName": name };
            engine.index_field(order, false, &mut field);
            fields.push(Bson::Document(field));
        }
        request.insert("fields", fields);
        let wanted = |unique: bool, kind: &str, method: &str| Wanted {
            name: String::new(),
            fields: Vec::new(),
            unique,
            kind: kind.to_owned(),
            method: method.to_owned(),
            condition: None,
        };
        assert_eq!(engine.index_kind(&wanted(false, "", ""), &mut request), Ok(()));
        assert_eq!(
            create_statement(&request).ok().as_deref(),
            Some("ALTER TABLE `inventory`.`orders` ADD  INDEX `ix_one`(`status` ASC,`at` DESC);")
        );
        assert_eq!(engine.index_kind(&wanted(true, "normal", "btree"), &mut request), Ok(()));
        assert_eq!(
            create_statement(&request).ok().as_deref(),
            Some("ALTER TABLE `inventory`.`orders` ADD  UNIQUE INDEX `ix_one`(`status` ASC,`at` DESC) USING BTREE;")
        );
        let mut other = bson::doc! {};
        assert_eq!(engine.index_kind(&wanted(false, "fulltext", ""), &mut other), Ok(()));
        assert_eq!(other, bson::doc! { "indexTypeMySQL": "FULLTEXT" });
        assert_eq!(
            engine.index_kind(&wanted(false, "bitmap", ""), &mut other),
            Err("Index type 'bitmap' is not one of FULLTEXT, NORMAL, SPATIAL, UNIQUE.".to_owned())
        );
        assert_eq!(
            engine.index_kind(&wanted(false, "", "skip"), &mut other),
            Err("Index method 'skip' is not one of BTREE, HASH, RTREE.".to_owned())
        );
        // A unique index of some rows : a part more of its key, an expression where the server takes one, else a column.
        request.insert("where", doc! { "status": r"a\b" });
        assert_eq!(
            create_statement(&request).ok().as_deref(),
            Some(
                r"ALTER TABLE `inventory`.`orders` ADD  UNIQUE INDEX `ix_one`(`status` ASC,`at` DESC,((CASE WHEN `status` = 'a\\b' THEN 1 END))) USING BTREE;"
            )
        );
        let column = column_of_condition("ix_one");
        assert!(column.starts_with("am_if_") && column != column_of_condition("ix_two"), "{column}");
        assert_eq!(
            statement_with(&request, &ticked(&column)).ok(),
            Some(format!(
                "ALTER TABLE `inventory`.`orders` ADD  UNIQUE INDEX `ix_one`(`status` ASC,`at` DESC,`{column}`) USING BTREE;"
            ))
        );
        assert!(!engine.keeps_part_of_the_rows());
        assert_eq!(ticked("a`b"), "`a``b`");
    }

    /// A request of the admin panel for an index, as `create-indexes` hands it over : what its sender wrote.
    fn index_request(names: [&str; 4], order: &str, kind: &str, method: &str) -> Document {
        let [database, table, name, field] = names;
        let mut request = bson::doc! {
            "name": name, "databaseNameEnv": database, "collectionName": table,
            "fields": [{ "fieldName": field, "indexOrderMySQL": order }, { "fieldName": "plain_other" }],
        };
        if !kind.is_empty() {
            request.insert("indexTypeMySQL", kind);
        }
        if !method.is_empty() {
            request.insert("indexMethodMySQL", method);
        }
        request
    }

    #[test]
    fn the_statements_of_the_catalog_are_the_ones_of_the_node_backend_for_plain_names() {
        assert_eq!(
            collections_statement("shop"),
            "select *
                           from information_schema.TABLES
                           where table_schema = 'shop'"
        );
        assert_eq!(
            table_changes_statement("shop", Some("orders")),
            "SELECT UPDATE_TIME, CREATE_TIME, TABLE_SCHEMA, TABLE_NAME \nFROM information_schema.tables \n\
             WHERE TABLE_SCHEMA = 'shop' \nAND TABLE_NAME = 'orders' \n\
             ORDER BY UPDATE_TIME DESC, TABLE_SCHEMA, TABLE_NAME"
        );
        assert_eq!(
            table_changes_statement("shop", None),
            "SELECT UPDATE_TIME, CREATE_TIME, TABLE_SCHEMA, TABLE_NAME \nFROM information_schema.tables \n\
             WHERE TABLE_SCHEMA = 'shop' \n \nORDER BY UPDATE_TIME DESC, TABLE_SCHEMA, TABLE_NAME"
        );
        assert_eq!(
            stats_statement("shop", "orders"),
            "SELECT t.TABLE_ROWS AS row_count, t.DATA_LENGTH AS data_bytes, t.INDEX_LENGTH AS index_bytes, \
             (SELECT COUNT(DISTINCT s.INDEX_NAME) FROM information_schema.STATISTICS s \
             WHERE s.TABLE_SCHEMA = 'shop' AND s.TABLE_NAME = 'orders') AS index_count \
             FROM information_schema.TABLES t WHERE t.TABLE_SCHEMA = 'shop' AND t.TABLE_NAME = 'orders'"
        );
        assert_eq!(
            rows_up_to_statement("shop", "orders", 100),
            "SELECT COUNT(*) AS row_count FROM (SELECT 1 FROM `shop`.`orders` LIMIT 100) AS am_bounded"
        );
        // A count of no rows at all still asks for one.
        assert!(rows_up_to_statement("shop", "orders", 0).contains(" LIMIT 1)"));
    }

    #[test]
    fn what_ends_a_text_or_a_name_is_written_so_that_it_does_not() {
        // What ends a text is written as `mysql2` writes it in a value : a `\` before it. With only the `'`
        // doubled, the `\` at the end of a name took the closing quote with it.
        assert_eq!(
            table_changes_statement("a'b\\", Some("\\' OR 1=1 -- ")),
            "SELECT UPDATE_TIME, CREATE_TIME, TABLE_SCHEMA, TABLE_NAME \nFROM information_schema.tables \n\
             WHERE TABLE_SCHEMA = 'a\\'b\\\\' \nAND TABLE_NAME = '\\\\\\' OR 1=1 -- ' \n\
             ORDER BY UPDATE_TIME DESC, TABLE_SCHEMA, TABLE_NAME"
        );
        // A `?` of a name stands for no value : the name after it is not written into it.
        assert!(stats_statement("?", "t").contains("s.TABLE_SCHEMA = '?' AND s.TABLE_NAME = 't'"));
        // Where SQL takes a name only, the backtick of a name is doubled : the name went in as it was.
        assert_eq!(
            rows_up_to_statement("a`b", "c` WHERE 1=1 -- ", 5),
            "SELECT COUNT(*) AS row_count FROM (SELECT 1 FROM `a``b`.`c`` WHERE 1=1 -- ` LIMIT 5) AS am_bounded"
        );
    }

    proptest::proptest! {
        #![proptest_config(crate::engine::quotes::cases())]

        /// What a caller names is a value or a quoted name of a statement of the catalog, whatever it holds : the
        /// SQL of the statement is the SQL it has for plain names, and the names are read back as they were given.
        #[test]
        fn what_a_caller_names_is_a_value_or_a_quoted_name_of_a_statement_of_the_catalog(
            database in crate::engine::quotes::name(),
            table in crate::engine::quotes::name(),
        ) {
            use crate::engine::quotes::{self, MYSQL};

            let (d, t) = ("plain_database", "plain_table");
            let named = [(d, database.as_str()), (t, table.as_str())];
            for (made, plain) in [
                (collections_statement(&database), collections_statement(d)),
                (table_changes_statement(&database, Some(&table)), table_changes_statement(d, Some(t))),
                (table_changes_statement(&database, None), table_changes_statement(d, None)),
                (stats_statement(&database, &table), stats_statement(d, t)),
                (rows_up_to_statement(&database, &table, 7), rows_up_to_statement(d, t, 7)),
                (
                    format!("SHOW INDEX FROM {}.{};", ticked(&database), ticked(&table)),
                    format!("SHOW INDEX FROM {}.{};", ticked(d), ticked(t)),
                ),
            ] {
                quotes::holds(&made, &plain, &named, MYSQL);
            }
        }

        /// The statement which makes an index, with every word there is and names by chance : it is the statement
        /// of the plain names.
        #[test]
        fn what_a_request_for_an_index_names_is_a_quoted_name_of_its_statement(
            names in [crate::engine::quotes::name(), crate::engine::quotes::name(), crate::engine::quotes::name(),
                crate::engine::quotes::name()],
            order in crate::engine::quotes::written(&["", "ASC", "DESC"]),
            kind in crate::engine::quotes::written(&["", "FULLTEXT", "NORMAL", "SPATIAL", "UNIQUE"]),
            method in crate::engine::quotes::written(&["", "BTREE", "HASH", "RTREE"]),
        ) {
            use crate::engine::quotes::{self, MYSQL};

            let plain = ["plain_database", "plain_table", "plain_index", "plain_field"];
            let names = [names[0].as_str(), names[1].as_str(), names[2].as_str(), names[3].as_str()];
            let made = create_statement(&index_request(names, &order, &kind, &method));
            let of_plain = create_statement(&index_request(plain, order.trim(), kind.trim(), method.trim()));
            let (Ok(made), Ok(of_plain)) = (made, of_plain) else { panic!("a word there is was refused") };
            let named: Vec<(&str, &str)> = plain.into_iter().zip(names).collect();
            quotes::holds(&made, &of_plain, &named, MYSQL);
        }
    }

    #[test]
    fn the_words_of_a_request_for_an_index_are_words_there_are_or_refused() {
        use crate::engine::quotes::NO_WORDS;

        let plain = ["plain_database", "plain_table", "plain_index", "plain_field"];
        // A word is written as SQL writes it, in whatever case it was asked.
        assert_eq!(
            create_statement(&index_request(["shop", "orders", "ix", "at"], " desc ", "fullText", "btree"))
                .ok()
                .as_deref(),
            Some("ALTER TABLE `shop`.`orders` ADD  FULLTEXT INDEX `ix`(`at` DESC,`plain_other`) USING BTREE;")
        );
        // `NORMAL` is the kind of an index which is none of the others : no word of the statement.
        assert_eq!(
            create_statement(&index_request(["shop", "orders", "ix", "at"], "", "NORMAL", "")).ok().as_deref(),
            Some("ALTER TABLE `shop`.`orders` ADD  INDEX `ix`(`at`,`plain_other`);")
        );
        for word in NO_WORDS {
            for (order, kind, method, what, known) in [
                (word, "", "", "order", "ASC, DESC"),
                ("ASC", word, "", "type", "FULLTEXT, NORMAL, SPATIAL, UNIQUE"),
                ("ASC", "UNIQUE", word, "method", "BTREE, HASH, RTREE"),
            ] {
                assert_eq!(
                    create_statement(&index_request(plain, order, kind, method)),
                    Err(Thrown::bad_request(format!("Index {what} '{word}' is not one of {known}."))),
                    "{what} : {word}"
                );
            }
        }
    }

    /// Scripts on a server (`AM_TEST_MYSQL`, of MySQL or MariaDB, a scratch one) : a database made by the statements
    /// of the panel, then the checks every engine passes ([`crate::engine::script::live`]). The database is removed.
    #[tokio::test]
    async fn on_a_server_scripts_make_a_database_and_the_tables_of_designs() {
        use crate::engine::script::{RunOptions, Statement, live, run_all};

        let Ok(server) = std::env::var("AM_TEST_MYSQL") else { return };
        let pools = Pools::new(Duration::from_secs(60));
        let pool = pools.get(&server, 2).expect("AM_TEST_MYSQL is a connection string");
        let version = rows(&pool, "SELECT VERSION() AS v").await.expect("a version");
        let maria = catalog::text(&version[0], "v").contains("MariaDB");
        let kind = if maria { am_ddl::Kind::MariaDb } else { am_ddl::Kind::MySql };
        let database = format!("am_script_{}", std::process::id());
        let collation = if maria { "utf8mb4_unicode_ci" } else { "utf8mb4_0900_ai_ci" };
        let design = bson::doc! { "name": &database, "charset": "utf8mb4", "collation": collation };
        let made = am_ddl::database::generate(kind, &design, "");
        assert!(made.issues.is_empty(), "{:?}", made.issues);
        let statements: Vec<Statement> = made.statements.into_iter().map(Statement::Sql).collect();
        let mut on_the_server = Script::open(&pool, "").await.expect("a connection");
        let report = run_all(&mut on_the_server, &statements, RunOptions::default()).await.expect("a report");
        assert_eq!(report.first_error(), None);
        drop(on_the_server);
        let mut session = Script::open(&pool, &database).await.expect("a connection to the new database");
        // The catalog is asked the way the designer asks it (`SqlDriver::rows`).
        let ask = async |sql: String| {
            let found = rows(&pool, &am_sql::mysql::format(&sql, &[], utc_to_local)).await.expect("the catalog");
            found.into_iter().filter_map(|row| row.as_document().cloned()).collect::<Vec<bson::Document>>()
        };
        live::opens_tables_whose_indexes_have_the_names_of_constraints(&mut session, kind, &database, &ask).await;
        crate::engine::table_edits::edits_every_part_of_a_table(&mut session, kind, &database, &ask).await;
        live::edits_tables(&mut session, kind, &database, ask).await;
        live::makes_tables(&mut session, kind).await;
        let newer = live::every_type(&mut session, kind).await;
        assert!(
            newer.iter().all(|said| said.starts_with("VECTOR") || said.starts_with("UUID") || said.starts_with("INET")),
            "{newer:?}"
        );
        drop(session);
        write(&pool, &format!("drop database {}", ticked(&database))).await.expect("the database is removed");
    }

    /// The statements of the catalog on a server (`AM_TEST_MYSQL=mysql://root:password@127.0.0.1:3306`, a scratch
    /// one : a database is made on it and removed). A database, a table, a field and an index are found by their
    /// names whatever the names hold, and a name which reads as SQL is the name of nothing : it finds nothing,
    /// and nothing else is run.
    #[tokio::test]
    async fn on_a_server_the_statements_of_the_catalog_find_what_is_named_and_run_nothing_else() {
        let Ok(server) = std::env::var("AM_TEST_MYSQL") else { return };
        let pools = Pools::new(Duration::from_secs(60));
        let pool = pools.get(&server, 2).expect("AM_TEST_MYSQL is a connection string");
        let database = format!("am_{}_a'b\"c`d\\", std::process::id());
        let (table, field, index) = ("t'a\"b`c\\", "na'me\"`\\", "ix'\"`\\");
        let run = async |sql: String| write(&pool, &sql).await.unwrap_or_else(|thrown| panic!("{sql} : {thrown:?}"));
        let ask = async |sql: String| rows(&pool, &sql).await.unwrap_or_else(|thrown| panic!("{sql} : {thrown:?}"));
        let number = |rows: &[Bson], name: &str| {
            catalog::stat_number(rows.first().and_then(Bson::as_document).and_then(|row| row.get(name)))
        };
        let of = format!("{}.{}", ticked(&database), ticked(table));
        run(format!("create database {}", ticked(&database))).await;
        run(format!("create table {of} (id int primary key, {} varchar(20))", ticked(field))).await;
        run(format!("create table {}.plain (id int primary key)", ticked(&database))).await;
        run(format!("insert into {of} (id) values (1), (2), (3)")).await;

        let mut tables: Vec<String> = ask(collections_statement(&database))
            .await
            .iter()
            .map(|row| catalog::text(row, "TABLE_NAME").to_owned())
            .collect();
        tables.sort();
        assert_eq!(tables, ["plain", table]);
        let changed = ask(table_changes_statement(&database, Some(table))).await;
        assert_eq!(changed.len(), 1);
        assert_eq!(catalog::text(&changed[0], "TABLE_NAME"), table);
        assert_eq!(catalog::text(&changed[0], "TABLE_SCHEMA"), database);
        assert_eq!(ask(table_changes_statement(&database, None)).await.len(), 2);
        let stats = ask(stats_statement(&database, table)).await;
        assert_eq!(stats.len(), 1);
        assert_eq!(number(&stats, "index_count"), Some(1.0));
        for (limit, counted) in [(2, 2.0), (100, 3.0)] {
            assert_eq!(number(&ask(rows_up_to_statement(&database, table, limit)).await, "row_count"), Some(counted));
        }
        let request = bson::doc! {
            "name": index, "databaseNameEnv": &database, "collectionName": table,
            "fields": [{ "fieldName": field, "indexOrderMySQL": "desc" }],
            "indexTypeMySQL": "unique", "indexMethodMySQL": "btree",
        };
        run(create_statement(&request).expect("words there are")).await;
        let found = indexes_of(ask(format!("SHOW INDEX FROM {of};")).await);
        assert!(found.iter().any(|found| found.name == index && found.unique), "{found:?}");
        assert_eq!(number(&ask(stats_statement(&database, table)).await, "index_count"), Some(2.0));

        let ended = format!("{database}\\");
        for name in ["' OR '1'='1", "\\", "\\' OR 1=1 -- ", "x'; DROP DATABASE `mysql`; -- ", "?", ended.as_str()] {
            assert!(ask(collections_statement(name)).await.is_empty(), "{name}");
            assert!(ask(table_changes_statement(&database, Some(name))).await.is_empty(), "{name}");
            assert!(ask(table_changes_statement(name, None)).await.is_empty(), "{name}");
            assert!(ask(stats_statement(name, name)).await.is_empty(), "{name}");
            // The table of a count is a name : the server knows no table of that name.
            assert!(rows(&pool, &rows_up_to_statement(&database, name, 5)).await.is_err(), "{name}");
        }
        // The server and its own databases are as they were.
        assert_eq!(ask(table_changes_statement(&database, None)).await.len(), 2);
        assert!(!ask(collections_statement("mysql")).await.is_empty());
        run(format!("drop database {}", ticked(&database))).await;
    }

    #[test]
    fn some_columns_can_not_be_held_by_a_plain_index() {
        let engine = MySql::for_mysql(Duration::from_secs(60));
        let column = |kind: &str, length: Option<f64>| indexes::Column {
            name: "c".to_owned(),
            db_type: kind.to_owned(),
            primary_key: false,
            length,
            udt_name: None,
        };
        assert_eq!(engine.unindexable(&column("int", None)), None);
        assert_eq!(engine.unindexable(&column("", None)), None);
        assert_eq!(engine.unindexable(&column("varchar", Some(768.0))), None);
        assert_eq!(
            engine.unindexable(&column("varchar", Some(1000.0))).as_deref(),
            Some("varchar(1000) is longer than 768 characters : the key would pass the 3072 byte limit of InnoDB")
        );
        assert_eq!(
            engine.unindexable(&column("VARBINARY", Some(4000.0))).as_deref(),
            Some("varbinary(4000) is longer than the 3072 byte limit of an InnoDB key")
        );
        assert_eq!(
            engine.unindexable(&column("longtext", Some(4_294_967_295.0))).as_deref(),
            Some("a LONGTEXT column needs a prefix length in an index")
        );
        assert_eq!(
            engine.unindexable(&column("json", None)).as_deref(),
            Some("a JSON column is indexed through a generated column, not directly")
        );
        assert_eq!(
            engine.unindexable(&column("point", None)).as_deref(),
            Some("a spatial column needs a SPATIAL index")
        );
    }

    #[test]
    fn what_the_server_said_about_a_write_is_what_mysql2_hands_on() {
        let written = Written {
            affected: 2,
            changed: 1,
            insert_id: 7,
            said: Some(Said { info: "Rows matched: 2  Changed: 1  Warnings: 0".to_owned(), status: 34, warnings: 3 }),
            ..Written::default()
        };
        assert_eq!(
            header_of(&written),
            Bson::Document(bson::doc! {
                "fieldCount": 0, "affectedRows": 2, "insertId": 7, "info": "Rows matched: 2  Changed: 1  Warnings: 0",
                "serverStatus": 34, "warningStatus": 3, "changedRows": 1,
            })
        );
        // Nothing was said : the counts alone.
        assert_eq!(
            header_of(&Written { affected: 1, ..Written::default() }),
            Bson::Document(bson::doc! {
                "fieldCount": 0, "affectedRows": 1, "insertId": 0, "info": "", "serverStatus": 0, "warningStatus": 0,
                "changedRows": 0,
            })
        );
    }

    #[test]
    fn errors_of_the_server_have_the_names_mysql2_gives_them() {
        let names = ERROR_NAMES.value();
        assert_eq!(names.get(&1062).map(String::as_str), Some("ER_DUP_ENTRY"));
        assert_eq!(names.get(&1146).map(String::as_str), Some("ER_NO_SUCH_TABLE"));
    }
}
