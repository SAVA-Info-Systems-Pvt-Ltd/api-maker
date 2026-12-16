//! What the server holds, read for a run of a migration script ([`super::plan::Snapshot`]) : whether each table a
//! change makes, renames or removes is there, its columns, its indexes, the schemas and the databases.
//!
//! The columns of a table are read the way `g.sys.system.getTableMeta` reads them, from the catalog of its database
//! ([`crate::engine::catalog::Catalog::fields`]) : a table of SQL with no column is not there. A collection of MongoDB
//! is there when its database lists it. What is read once is kept for the run ; [`super::apply`] forgets what a change
//! ran on, so the change after it reads it again.

use std::collections::HashMap;
use std::sync::Arc;

use am_ddl::Kind;
use bson::Document;

use super::plan::{
    Act, DatabaseKey, Fate, Place, SchemaKey, Snapshot, Spot, Table, column_fate, database_fate, index_fate, table_fate,
};
use crate::app::App;
use crate::engine::Engine;
use crate::engine::script::{Ran, RunOptions, Statement};
use crate::request::AmData;

/// An instance of this server a change works on.
#[derive(Debug, Clone)]
pub struct Placed {
    /// The place.
    pub place: Place,
    /// The instance.
    pub instance: Arc<Document>,
}

/// A request to a database of an instance, and its engine.
type Reached = (Arc<AmData>, Arc<dyn Engine>);

/// What reads the server for a run : the requests made for each database are kept for the run.
pub struct Live<'a> {
    app: &'a Arc<App>,
    user: &'a Arc<Document>,
    /// What is known of the server.
    pub known: Snapshot,
    reached: HashMap<(Place, String), Reached>,
    /// The collections of each database of MongoDB, and the databases of each instance (under the database `""`).
    listed: HashMap<(Place, String), Result<Vec<String>, String>>,
}

impl std::fmt::Debug for Live<'_> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Live").field("known", &self.known).finish_non_exhaustive()
    }
}

/// The words of what was thrown.
fn said(thrown: &crate::error::Thrown) -> String {
    crate::system::indexes::said(thrown)
}

impl<'a> Live<'a> {
    /// Nothing read yet.
    #[must_use]
    pub fn new(app: &'a Arc<App>, user: &'a Arc<Document>) -> Self {
        Self { app, user, known: Snapshot::default(), reached: HashMap::new(), listed: HashMap::new() }
    }

    /// Reads what deciding these acts needs : the tables they are about (and the names later acts give them), their
    /// columns and their indexes, the schemas and the databases.
    pub async fn look(&mut self, placed: &Placed, acts: &[&Act], later: &[&Act]) {
        for act in acts {
            for spot in act.looks_at() {
                self.table(placed, spot, act.needs_indexes()).await;
            }
            match act {
                Act::MakeTable(spot) => {
                    if let Fate::Lives(last) = table_fate(spot, later)
                        && last.key != spot.key
                    {
                        self.table(placed, &last, false).await;
                    }
                }
                Act::MakeIndex(spot, index) => {
                    if let Fate::Lives((table, _)) = index_fate(spot, index, later)
                        && table.key != spot.key
                    {
                        self.table(placed, &table, true).await;
                    }
                }
                Act::AddColumn(spot, column) => {
                    if let Fate::Lives((table, _)) = column_fate(spot, column, later)
                        && table.key != spot.key
                    {
                        self.table(placed, &table, false).await;
                    }
                }
                Act::MakeSchema(schema) | Act::RemoveSchema(schema) => self.schema(placed, schema).await,
                Act::MakeDatabase(database) => {
                    self.database(placed, database).await;
                    if let Fate::Lives(last) = database_fate(database, later)
                        && last != *database
                    {
                        self.database(placed, &last).await;
                    }
                }
                Act::RemoveDatabase(database) | Act::ChangeDatabase(database) => self.database(placed, database).await,
                Act::RenameDatabase(from, to) => {
                    self.database(placed, from).await;
                    self.database(placed, to).await;
                }
                _ => {}
            }
        }
    }

    /// A request to a database of the instance, made once for the run.
    async fn reach(&mut self, placed: &Placed, database: &str) -> Result<Reached, String> {
        let key = (placed.place.clone(), database.to_owned());
        if let Some((am, engine)) = self.reached.get(&key) {
            return Ok((Arc::clone(am), Arc::clone(engine)));
        }
        let (am, engine) =
            crate::sites::instances::reach(self.app, self.user, Arc::clone(&placed.instance), database, "")
                .await
                .map_err(|thrown| said(&thrown))?;
        let reached = (Arc::new(am), engine);
        self.reached.insert(key, (Arc::clone(&reached.0), Arc::clone(&reached.1)));
        Ok(reached)
    }

    /// The collections of a database of MongoDB, read once for the run.
    async fn collections(&mut self, placed: &Placed, database: &str) -> Result<Vec<String>, String> {
        let key = (placed.place.clone(), database.to_owned());
        if let Some(listed) = self.listed.get(&key) {
            return listed.clone();
        }
        let listed = match self.reach(placed, database).await {
            Ok((am, engine)) => engine.catalog().tables(self.app, &am, database).await.map_err(|thrown| said(&thrown)),
            Err(error) => Err(error),
        };
        self.listed.insert(key, listed.clone());
        listed
    }

    /// Reads a table which is not known yet : whether it is there, its columns, its indexes when they are needed.
    async fn table(&mut self, placed: &Placed, spot: &Spot, indexes: bool) {
        if self.known.unread.contains_key(&spot.key) {
            return;
        }
        let known = self.known.tables.get(&spot.key);
        // What this run made, or would make, is not read : it is as the run left it.
        let wants_indexes = indexes && known.is_some_and(|table| table.read && table.there && table.indexes.is_none());
        if known.is_some() && !wants_indexes {
            return;
        }
        match self.read(placed, spot, indexes).await {
            Ok(table) => {
                self.known.tables.insert(spot.key.clone(), table);
            }
            Err(error) => {
                tracing::warn!(table = %spot.table, %error, "a run of recorded changes could not read a table");
                self.known.unread.insert(spot.key.clone(), format!("{} could not be read : {error}", spot.table));
            }
        }
    }

    async fn read(&mut self, placed: &Placed, spot: &Spot, indexes: bool) -> Result<Table, String> {
        let fold = |name: &str| placed.place.fold(name);
        let (there, columns) = if placed.place.kind == Kind::MongoDb {
            let names = self.collections(placed, &spot.database).await?;
            (names.contains(&spot.table), None)
        } else {
            let (am, engine) = self.reach(placed, &spot.database).await?;
            let fields = engine
                .catalog()
                .fields(self.app, &am, &spot.database, &spot.table)
                .await
                .map_err(|thrown| said(&thrown))?;
            let columns: Vec<String> = fields.iter().filter_map(|field| field.get_str("name").ok()).map(fold).collect();
            (!columns.is_empty(), Some(columns))
        };
        let indexes = if indexes && there {
            let (am, engine) = self.reach(placed, &spot.database).await?;
            let found = engine
                .catalog()
                .indexes(self.app, &am, &spot.database, &spot.table)
                .await
                .map_err(|thrown| said(&thrown))?;
            Some(found.iter().map(|index| fold(&index.name)).collect())
        } else {
            None
        };
        Ok(Table { there, columns, indexes, read: true })
    }

    /// Whether a schema is there.
    async fn schema(&mut self, placed: &Placed, schema: &SchemaKey) {
        if self.known.schemas.contains_key(schema) {
            return;
        }
        let quoted = schema.written.replace('\'', "''");
        let sql = match placed.place.kind {
            Kind::PostgreSql => {
                format!("SELECT 1 AS found FROM information_schema.schemata WHERE schema_name = '{quoted}'")
            }
            _ => return,
        };
        let found = match self.reach(placed, &schema.in_database).await {
            Ok((am, engine)) => {
                let statements = [Statement::Sql(sql)];
                let options = RunOptions { stop_on_error: true, atomic: false };
                match engine.catalog().run_script(self.app, &am, &schema.in_database, &statements, options).await {
                    Ok(report) => match report.ran.first() {
                        Some(Ran::Done { answer, .. }) => Some(answer.row_count > 0),
                        _ => None,
                    },
                    Err(_) => None,
                }
            }
            Err(_) => None,
        };
        if let Some(found) = found {
            self.known.schemas.insert(schema.clone(), found);
        }
    }

    /// Whether a database of the instance is there.
    async fn database(&mut self, placed: &Placed, database: &DatabaseKey) {
        if self.known.databases.contains_key(database) {
            return;
        }
        let key = (placed.place.clone(), String::new());
        let listed = match self.listed.get(&key) {
            Some(listed) => listed.clone(),
            None => {
                let listed = match self.reach(placed, "").await {
                    Ok((am, engine)) => engine.catalog().databases(self.app, &am).await.map_err(|thrown| said(&thrown)),
                    Err(error) => Err(error),
                };
                self.listed.insert(key, listed.clone());
                listed
            }
        };
        if let Ok(names) = listed {
            let there = names.iter().any(|name| placed.place.fold_database(name) == database.name);
            self.known.databases.insert(database.clone(), there);
        }
    }

    /// Forgets the databases of an instance : a change made, renamed or removed one.
    pub fn forget_databases(&mut self, place: &Place) {
        self.listed.remove(&(place.clone(), String::new()));
        self.known.databases.retain(|database, _| database.place != *place);
        // A request to a database which was removed or renamed holds no connection worth keeping.
        self.reached.retain(|(reached, _), _| reached != place);
    }

    /// Forgets the collections of a database of MongoDB : a change made, renamed or removed one.
    pub fn forget_collections(&mut self, place: &Place, database: &str) {
        self.listed.remove(&(place.clone(), database.to_owned()));
    }
}
