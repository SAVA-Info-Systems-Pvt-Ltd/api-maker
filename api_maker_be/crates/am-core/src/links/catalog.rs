//! What a database says of its tables ([`Facts`]), asked of its catalog as each kind of database keeps it.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use am_ddl::Kind;
use am_sql::Built;
use am_value::js::value::to_text;
use bson::{Bson, Document};

use super::graph::{Facts, Graph, RoutineId};
use super::{mongo, mysql, postgres};
use crate::app::App;
use crate::error::{Outcome, Thrown};
use crate::request::AmData;

/// The most databases of a server which are read because one shows or writes tables of the other, besides the ones somebody asks
/// for.
pub(super) const MOST_DATABASES: usize = 64;

/// A database which is asked : the request which connects to it.
pub(super) struct Asked<'a> {
    pub(super) app: &'a App,
    pub(super) am: &'a AmData,
}

/// A row of a catalog.
pub(super) struct Row(Document);

impl Row {
    /// What a column holds. Empty when it holds nothing.
    pub(super) fn text(&self, name: &str) -> String {
        self.text_or_none(name).unwrap_or_default()
    }

    pub(super) fn text_or_none(&self, name: &str) -> Option<String> {
        self.0.get(name).filter(|value| !matches!(value, Bson::Null | Bson::Undefined)).map(to_text)
    }

    pub(super) fn is(&self, name: &str) -> bool {
        self.0.get(name).is_some_and(am_value::js::value::is_truthy)
    }

    /// Names which a column holds one below the other, in small letters.
    pub(super) fn names(&self, name: &str) -> BTreeSet<String> {
        self.text(name).lines().filter(|name| !name.is_empty()).map(str::to_lowercase).collect()
    }
}

impl Asked<'_> {
    /// The rows of a statement.
    pub(super) async fn rows(&self, sql: impl Into<String>, values: &[&str]) -> Outcome<Vec<Row>> {
        let engine = Arc::clone(&self.am.engine);
        let Some(driver) = engine.sql() else {
            return Err(Thrown::exception(format!("A database of kind '{}' is not asked in SQL.", engine.name())));
        };
        let values = values.iter().map(|value| Bson::String((*value).to_owned())).collect();
        let rows = driver.rows(self.app, self.am, &Built { sql: sql.into(), values, ..Built::default() }).await?;
        Ok(rows
            .into_iter()
            .filter_map(|row| if let Bson::Document(row) = row { Some(Row(row)) } else { None })
            .collect())
    }

    /// [`Self::rows`] of something a server can be without : it came with a later version, or a server which speaks as another
    /// one leaves it out. `None` for one which does not know it.
    pub(super) async fn rows_if_known(&self, sql: impl Into<String>, values: &[&str]) -> Outcome<Option<Vec<Row>>> {
        match self.rows(sql, values).await {
            Ok(rows) => Ok(Some(rows)),
            Err(thrown) if is_unknown(&thrown) => Ok(None),
            Err(thrown) => Err(thrown),
        }
    }
}

/// Whether a server refused a statement because it does not know a table, a column, a function or a type of it.
fn is_unknown(thrown: &Thrown) -> bool {
    const POSTGRESQL: [&str; 5] = ["42P01", "42703", "42883", "42704", "0A000"];
    const MYSQL: [&str; 3] = ["ER_BAD_FIELD_ERROR", "ER_NO_SUCH_TABLE", "ER_UNKNOWN_TABLE"];
    let Thrown::Exception(exception) = thrown else { return false };
    let is_one =
        |known: &[&str]| exception.fields.get("code").map(to_text).is_some_and(|said| known.contains(&said.as_str()));
    is_one(&POSTGRESQL) || is_one(&MYSQL)
}

/// The names of `databases` (in small letters) as their server writes them.
pub(super) fn as_the_server_writes(names: Vec<Row>, databases: &BTreeSet<String>) -> Vec<String> {
    let names = names.into_iter().map(|row| row.text("name"));
    names.filter(|name| databases.contains(&name.to_lowercase())).collect()
}

/// How the tables of `databases` (in small letters) hang together, with the ones of the other databases of the server they
/// show or write, and what they say of them. `facts` : what was read before.
pub(super) async fn read(
    asked: &Asked<'_>,
    kind: Kind,
    databases: &BTreeSet<String>,
    mut facts: Facts,
) -> Outcome<(Graph, Facts)> {
    let mut wanted: BTreeSet<String> = databases.union(&facts.databases).cloned().collect();
    loop {
        let new: BTreeSet<String> = wanted.difference(&facts.databases).cloned().collect();
        if wanted.difference(databases).count() > MOST_DATABASES {
            return Err(Thrown::exception(format!(
                "More than {MOST_DATABASES} databases show or write tables of each other."
            )));
        }
        facts.extend(facts_of(asked, kind, &new).await?);
        facts.databases.extend(new);
        let graph = loop {
            let graph = Graph::of(kind, &facts);
            if graph.unread.is_empty() {
                break graph;
            }
            let texts = texts_of(asked, kind, &graph.unread).await?;
            // (A routine the catalog gives no text of.)
            let without =
                graph.unread.iter().filter(|routine| !texts.contains_key(routine)).map(|id| (id.clone(), None));
            facts.texts.extend(without.collect::<Vec<_>>());
            facts.texts.extend(texts);
        };
        wanted.extend(graph.outside.iter().filter(|database| !is_of_the_server(kind, database)).cloned());
        if wanted.is_subset(&facts.databases) {
            return Ok((graph, facts));
        }
    }
}

async fn facts_of(asked: &Asked<'_>, kind: Kind, databases: &BTreeSet<String>) -> Outcome<Facts> {
    match kind {
        Kind::PostgreSql => postgres::facts(asked, databases).await,
        Kind::MySql | Kind::MariaDb => mysql::facts(asked, databases).await,
        Kind::MongoDb => mongo::facts(asked, databases).await,
    }
}

/// What routines do, as the statements which made them or their bodies. `None` when the database does not tell.
pub(super) async fn texts_of(
    asked: &Asked<'_>,
    kind: Kind,
    routines: &BTreeSet<RoutineId>,
) -> Outcome<BTreeMap<RoutineId, Option<String>>> {
    match kind {
        Kind::PostgreSql => postgres::texts(asked, routines).await,
        Kind::MySql | Kind::MariaDb => mysql::texts(asked, routines).await,
        Kind::MongoDb => Ok(BTreeMap::new()),
    }
}

/// A database a server keeps for itself.
pub(super) fn is_of_the_server(kind: Kind, database: &str) -> bool {
    kind.is_mysql() && matches!(database, "mysql" | "information_schema" | "performance_schema" | "sys")
}

/// The routines of each database.
pub(super) fn by_database(routines: &BTreeSet<RoutineId>) -> BTreeMap<&str, Vec<&RoutineId>> {
    let mut by_database: BTreeMap<&str, Vec<&RoutineId>> = BTreeMap::new();
    for routine in routines {
        by_database.entry(&routine.database).or_default().push(routine);
    }
    by_database
}
