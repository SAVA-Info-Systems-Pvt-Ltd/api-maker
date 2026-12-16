//! What a run of a migration script does with each recorded change, from what the server holds : the decisions,
//! without the server. [`super::state`] reads what the server holds into a [`Snapshot`] ; [`super::apply`] runs what
//! is decided.
//!
//! A script is safe to run again and again. What a change makes (a table, a column, an index, a schema, a database)
//! is made when it is not there, whatever the notes of the server say : a table removed by hand is made again by the
//! next run, with what the changes after it did to it. What is there already is left as it is. What a change removes
//! is removed once : a table which came back after its removal ran here was made on purpose, and stays.
//!
//! A change made before (its note says so) is not made again for something a later change of the list removes or
//! renames : the list says what the server ends with. A change the server never made runs as it was recorded, but
//! what it makes and is there already is left out.

use std::collections::{HashMap, HashSet};

use am_ddl::Kind;

use super::effects::{Effect, Name};

/// Where a change works : its instance, and the kind of database of the instance.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Place {
    /// The instance, by its name.
    pub instance: String,
    /// The kind of database.
    pub kind: Kind,
}

impl Place {
    /// A name as this database compares it : MySQL and MariaDB do not tell capitals from small letters.
    #[must_use]
    pub fn fold(&self, name: &str) -> String {
        match self.kind {
            Kind::MySql | Kind::MariaDb => name.to_lowercase(),
            _ => name.to_owned(),
        }
    }

    /// The name of a database as this database compares it.
    #[must_use]
    pub fn fold_database(&self, name: &str) -> String {
        self.fold(name)
    }
}

/// A table of the server, as the snapshot knows it : names folded the way the database compares them.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TableKey {
    /// Its place.
    pub place: Place,
    /// Its database.
    pub database: String,
    /// Its schema (PostgreSQL), empty for the others.
    pub schema: String,
    /// Its name.
    pub table: String,
}

/// A table as a run reads it from the server : the key to compare, and the names its catalog is asked with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spot {
    /// The key.
    pub key: TableKey,
    /// The database the catalog is asked in, as written.
    pub database: String,
    /// The table as the catalog is asked for it : `schema.table` where tables are in schemas.
    pub table: String,
}

impl Spot {
    /// The table a statement names, in the database of its change on this server (`database`).
    #[must_use]
    pub fn of(place: &Place, database: &str, name: &Name) -> Self {
        let (database, schema) = match place.kind {
            Kind::MySql | Kind::MariaDb => {
                (name.qualifier.clone().unwrap_or_else(|| database.to_owned()), String::new())
            }
            Kind::PostgreSql => (database.to_owned(), name.qualifier.clone().unwrap_or_else(|| "public".to_owned())),
            Kind::MongoDb => (database.to_owned(), String::new()),
        };
        let table = if schema.is_empty() { name.name.clone() } else { format!("{schema}.{}", name.name) };
        let key = TableKey {
            place: place.clone(),
            database: place.fold_database(&database),
            schema: place.fold(&schema),
            table: place.fold(&name.name),
        };
        Self { key, database, table }
    }

    /// The table a change names (`table` of a change : `schema.table` as the catalog names it), in its database.
    #[must_use]
    pub fn of_change(place: &Place, database: &str, table: &str) -> Self {
        let name = match table.split_once('.') {
            Some((qualifier, name)) if !matches!(place.kind, Kind::MongoDb) => Name::qualified(qualifier, name),
            _ => Name::plain(table),
        };
        Self::of(place, database, &name)
    }
}

/// A database of a place, by its name as the database compares it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DatabaseKey {
    /// Its place.
    pub place: Place,
    /// Its name.
    pub name: String,
    /// As written.
    pub written: String,
}

impl DatabaseKey {
    /// A database of a place.
    #[must_use]
    pub fn of(place: &Place, name: &str) -> Self {
        Self { place: place.clone(), name: place.fold_database(name), written: name.to_owned() }
    }
}

/// A schema of a database (PostgreSQL).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SchemaKey {
    /// Its place.
    pub place: Place,
    /// Its database, folded.
    pub database: String,
    /// Its name, folded.
    pub schema: String,
    /// The database as written, to ask the catalog in.
    pub in_database: String,
    /// The schema as written.
    pub written: String,
}

impl SchemaKey {
    /// A schema of a database of a place.
    #[must_use]
    pub fn of(place: &Place, database: &str, schema: &str) -> Self {
        Self {
            place: place.clone(),
            database: place.fold_database(database),
            schema: place.fold(schema),
            in_database: database.to_owned(),
            written: schema.to_owned(),
        }
    }
}

/// What a statement does, with its names as keys of the server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Act {
    /// Makes a table.
    MakeTable(Spot),
    /// Removes a table.
    RemoveTable(Spot),
    /// Renames a table.
    RenameTable(Spot, Spot),
    /// Adds a column (folded).
    AddColumn(Spot, String),
    /// Removes a column.
    RemoveColumn(Spot, String),
    /// Renames a column.
    RenameColumn(Spot, String, String),
    /// Makes an index (named, folded).
    MakeIndex(Spot, String),
    /// Removes an index, of a table when it is named.
    RemoveIndex(Option<Spot>, String),
    /// Renames an index (from, to), of a table when it is named.
    RenameIndex(Option<Spot>, String, String),
    /// Makes a schema.
    MakeSchema(SchemaKey),
    /// Removes a schema.
    RemoveSchema(SchemaKey),
    /// Makes a database.
    MakeDatabase(DatabaseKey),
    /// Removes a database.
    RemoveDatabase(DatabaseKey),
    /// Renames a database.
    RenameDatabase(DatabaseKey, DatabaseKey),
    /// Changes a database (its options).
    ChangeDatabase(DatabaseKey),
    /// Changes a table some other way.
    Change(Spot),
    /// Nothing named.
    Unknown,
}

impl Act {
    /// What an effect of a statement does in a database of a place.
    #[must_use]
    pub fn of(place: &Place, database: &str, effect: &Effect) -> Self {
        let spot = |name: &Name| Spot::of(place, database, name);
        let fold = |name: &str| place.fold(name);
        match effect {
            Effect::MakesTable(name) => Self::MakeTable(spot(name)),
            Effect::RemovesTable(name) => Self::RemoveTable(spot(name)),
            Effect::RenamesTable { from, to } => Self::RenameTable(spot(from), spot(to)),
            Effect::AddsColumn { table, column } => Self::AddColumn(spot(table), fold(column)),
            Effect::RemovesColumn { table, column } => Self::RemoveColumn(spot(table), fold(column)),
            Effect::RenamesColumn { table, from, to } => Self::RenameColumn(spot(table), fold(from), fold(to)),
            Effect::MakesIndex { table, index } => Self::MakeIndex(spot(table), fold(index)),
            Effect::RemovesIndex { table, index } => Self::RemoveIndex(table.as_ref().map(spot), fold(index)),
            Effect::RenamesIndex { table, from, to } => {
                Self::RenameIndex(table.as_ref().map(spot), fold(from), fold(to))
            }
            Effect::MakesSchema(schema) => Self::MakeSchema(SchemaKey::of(place, database, schema)),
            Effect::RemovesSchema(schema) => Self::RemoveSchema(SchemaKey::of(place, database, schema)),
            Effect::MakesDatabase(name) => Self::MakeDatabase(DatabaseKey::of(place, name)),
            Effect::RemovesDatabase(name) => Self::RemoveDatabase(DatabaseKey::of(place, name)),
            Effect::Changes(name) => Self::Change(spot(name)),
            Effect::Unknown => Self::Unknown,
        }
    }

    /// The tables the act is about : what is known of them is read again once it ran.
    #[must_use]
    pub fn tables(&self) -> Vec<&Spot> {
        match self {
            Self::MakeTable(spot)
            | Self::RemoveTable(spot)
            | Self::AddColumn(spot, _)
            | Self::RemoveColumn(spot, _)
            | Self::RenameColumn(spot, _, _)
            | Self::MakeIndex(spot, _)
            | Self::Change(spot) => vec![spot],
            Self::RenameTable(from, to) => vec![from, to],
            Self::RemoveIndex(Some(spot), _) | Self::RenameIndex(Some(spot), _, _) => vec![spot],
            _ => Vec::new(),
        }
    }

    /// The tables a run reads before it decides about the act : a change of a table some other way runs by the notes
    /// alone.
    #[must_use]
    pub fn looks_at(&self) -> Vec<&Spot> {
        if matches!(self, Self::Change(_)) { Vec::new() } else { self.tables() }
    }

    /// Whether the act needs the indexes of its table.
    #[must_use]
    pub fn needs_indexes(&self) -> bool {
        matches!(self, Self::MakeIndex(..) | Self::RemoveIndex(Some(_), _) | Self::RenameIndex(Some(_), _, _))
    }
}

/// A table as the server holds it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Table {
    /// It is there.
    pub there: bool,
    /// Its columns (folded), when they are known : a table this run made has columns nobody read yet.
    pub columns: Option<Vec<String>>,
    /// Its indexes (folded), when they were read.
    pub indexes: Option<Vec<String>>,
    /// It was read from the server : else it is what this run made of it.
    pub read: bool,
}

/// What a run knows of what the server holds. What is not in it was not read, or could not be : the reason is kept.
#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    /// The tables read.
    pub tables: HashMap<TableKey, Table>,
    /// The databases read : whether each is there.
    pub databases: HashMap<DatabaseKey, bool>,
    /// The schemas read.
    pub schemas: HashMap<SchemaKey, bool>,
    /// What could not be read, and why.
    pub unread: HashMap<TableKey, String>,
}

impl Snapshot {
    /// Whether a table is there : `None` when it was not read.
    #[must_use]
    pub fn there(&self, spot: &Spot) -> Option<bool> {
        self.tables.get(&spot.key).map(|table| table.there)
    }

    /// Whether a table has a column : `None` when its columns are not known.
    #[must_use]
    pub fn has_column(&self, spot: &Spot, column: &str) -> Option<bool> {
        let table = self.tables.get(&spot.key)?;
        if !table.there {
            return Some(false);
        }
        table.columns.as_ref().map(|columns| columns.iter().any(|found| found == column))
    }

    /// Whether a table has an index : `None` when its indexes are not known.
    #[must_use]
    pub fn has_index(&self, spot: &Spot, index: &str) -> Option<bool> {
        let table = self.tables.get(&spot.key)?;
        if !table.there {
            return Some(false);
        }
        table.indexes.as_ref().map(|indexes| indexes.iter().any(|found| found == index))
    }

    /// What a run makes of the server once an act ran (or would run, in a run which only looks) : what it made is
    /// there, what it removed is not.
    pub fn after(&mut self, act: &Act) {
        match act {
            Act::MakeTable(spot) => {
                self.tables.insert(spot.key.clone(), Table { there: true, columns: None, indexes: None, read: false });
            }
            Act::RemoveTable(spot) => {
                self.tables.insert(spot.key.clone(), Table::default());
            }
            Act::RenameTable(from, to) => {
                let moved = self.tables.remove(&from.key).unwrap_or_default();
                self.tables.insert(from.key.clone(), Table::default());
                self.tables.insert(to.key.clone(), Table { there: true, read: false, ..moved });
            }
            Act::AddColumn(spot, column) => self.columns(spot, |columns| columns.push(column.clone())),
            Act::RemoveColumn(spot, column) => self.columns(spot, |columns| columns.retain(|found| found != column)),
            Act::RenameColumn(spot, from, to) => self.columns(spot, |columns| {
                for found in columns.iter_mut().filter(|found| found.as_str() == from.as_str()) {
                    found.clone_from(to);
                }
            }),
            Act::MakeIndex(spot, index) => self.indexes(spot, |indexes| indexes.push(index.clone())),
            Act::RemoveIndex(Some(spot), index) => self.indexes(spot, |indexes| indexes.retain(|found| found != index)),
            Act::RenameIndex(Some(spot), from, to) => self.indexes(spot, |indexes| {
                for found in indexes.iter_mut().filter(|found| found.as_str() == from.as_str()) {
                    found.clone_from(to);
                }
            }),
            Act::MakeSchema(schema) => {
                self.schemas.insert(schema.clone(), true);
            }
            Act::RemoveSchema(schema) => {
                self.schemas.insert(schema.clone(), false);
            }
            Act::MakeDatabase(database) => {
                self.databases.insert(database.clone(), true);
            }
            Act::RemoveDatabase(database) => {
                self.databases.insert(database.clone(), false);
            }
            Act::RenameDatabase(from, to) => {
                self.databases.insert(from.clone(), false);
                self.databases.insert(to.clone(), true);
            }
            // What else a statement did to a table is not known : its columns are read again when they are needed.
            Act::Change(spot) => {
                if let Some(table) = self.tables.get_mut(&spot.key).filter(|table| table.there) {
                    table.columns = None;
                    table.indexes = None;
                }
            }
            Act::RemoveIndex(None, _) | Act::RenameIndex(None, ..) | Act::ChangeDatabase(_) | Act::Unknown => {}
        }
    }

    fn columns(&mut self, spot: &Spot, change: impl FnOnce(&mut Vec<String>)) {
        let table = self.tables.entry(spot.key.clone()).or_insert(Table {
            there: true,
            columns: None,
            indexes: None,
            read: false,
        });
        if let Some(columns) = table.columns.as_mut() {
            change(columns);
        }
    }

    fn indexes(&mut self, spot: &Spot, change: impl FnOnce(&mut Vec<String>)) {
        let table = self.tables.entry(spot.key.clone()).or_insert(Table {
            there: true,
            columns: None,
            indexes: None,
            read: false,
        });
        if let Some(indexes) = table.indexes.as_mut() {
            change(indexes);
        }
    }

    /// Forgets what is known of a table : it is read again when it is needed (a statement changed it).
    pub fn forget(&mut self, key: &TableKey) {
        self.tables.remove(key);
        self.unread.remove(key);
    }
}

/// What became of something a change makes, by the end of the list : still there (under the name it ends with), or
/// removed by a later change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fate<T> {
    /// It ends with this name.
    Lives(T),
    /// A later change removes it.
    Gone,
}

/// Whether a later act is about the database (or schema) a table is in, and removes or moves it.
fn takes_away(act: &Act, key: &TableKey) -> bool {
    match act {
        Act::RemoveDatabase(database) | Act::RenameDatabase(database, _) => {
            database.place == key.place && database.name == key.database
        }
        Act::RemoveSchema(schema) => {
            schema.place == key.place && schema.database == key.database && schema.schema == key.schema
        }
        _ => false,
    }
}

/// What becomes of a table through the acts after the one which makes it.
#[must_use]
pub fn table_fate(spot: &Spot, later: &[&Act]) -> Fate<Spot> {
    let mut name = spot.clone();
    for act in later {
        match act {
            Act::RemoveTable(removed) if removed.key == name.key => return Fate::Gone,
            Act::RenameTable(from, to) if from.key == name.key => name = to.clone(),
            _ if takes_away(act, &name.key) => return Fate::Gone,
            _ => {}
        }
    }
    Fate::Lives(name)
}

/// What becomes of a column through the acts after the one which adds it.
#[must_use]
pub fn column_fate(spot: &Spot, column: &str, later: &[&Act]) -> Fate<(Spot, String)> {
    let (mut table, mut name) = (spot.clone(), column.to_owned());
    for act in later {
        match act {
            Act::RemoveTable(removed) if removed.key == table.key => return Fate::Gone,
            Act::RenameTable(from, to) if from.key == table.key => table = to.clone(),
            Act::RemoveColumn(of, removed) if of.key == table.key && *removed == name => return Fate::Gone,
            Act::RenameColumn(of, from, to) if of.key == table.key && *from == name => name.clone_from(to),
            _ if takes_away(act, &table.key) => return Fate::Gone,
            _ => {}
        }
    }
    Fate::Lives((table, name))
}

/// What becomes of an index through the acts after the one which makes it : its table and its name at the end. An
/// index removed or renamed without its table named is taken as this one when the names are the same.
#[must_use]
pub fn index_fate(spot: &Spot, index: &str, later: &[&Act]) -> Fate<(Spot, String)> {
    let (mut table, mut name) = (spot.clone(), index.to_owned());
    for act in later {
        match act {
            Act::RemoveTable(removed) if removed.key == table.key => return Fate::Gone,
            Act::RenameTable(from, to) if from.key == table.key => table = to.clone(),
            Act::RemoveIndex(Some(of), removed) if of.key == table.key && *removed == name => return Fate::Gone,
            Act::RemoveIndex(None, removed) if *removed == name => return Fate::Gone,
            Act::RenameIndex(of, from, to) if *from == name && of.as_ref().is_none_or(|of| of.key == table.key) => {
                name.clone_from(to);
            }
            _ if takes_away(act, &table.key) => return Fate::Gone,
            _ => {}
        }
    }
    Fate::Lives((table, name))
}

/// What becomes of a database through the acts after the one which makes it.
#[must_use]
pub fn database_fate(key: &DatabaseKey, later: &[&Act]) -> Fate<DatabaseKey> {
    let mut name = key.clone();
    for act in later {
        match act {
            Act::RemoveDatabase(database) if *database == name => return Fate::Gone,
            Act::RenameDatabase(from, to) if *from == name => name = to.clone(),
            _ => {}
        }
    }
    Fate::Lives(name)
}

/// What becomes of a schema through the acts after the one which makes it.
#[must_use]
pub fn schema_fate(key: &SchemaKey, later: &[&Act]) -> Fate<SchemaKey> {
    for act in later {
        match act {
            Act::RemoveSchema(schema) if schema == key => return Fate::Gone,
            Act::RemoveDatabase(database) | Act::RenameDatabase(database, _)
                if database.place == key.place && database.name == key.database =>
            {
                return Fate::Gone;
            }
            _ => {}
        }
    }
    Fate::Lives(key.clone())
}

/// Why a statement does not run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Skip {
    /// What it makes is there : `the table public.items`.
    There(String),
    /// What it removes is not there.
    Gone(String),
    /// It ran here before, and what it does is not missing (or came back on purpose).
    MadeBefore,
    /// A later change removes what it makes.
    Later,
    /// What it is about could not be read : a change made before is taken as made.
    Unchecked(String),
}

/// What a run does with a statement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// It runs. For a change made before : why (`the table public.items was not there`).
    Run(Option<String>),
    /// It does not.
    Skip(Skip),
}

/// The tables and databases this run made (or would make) : the changes made before which are about them run again,
/// as they did when the change which makes them first ran.
#[derive(Debug, Clone, Default)]
pub struct Remade {
    /// The tables.
    pub tables: HashSet<TableKey>,
    /// The databases.
    pub databases: HashSet<DatabaseKey>,
    /// The indexes, by their names (folded) : a statement which renames one does not always name its table.
    pub indexes: HashSet<String>,
}

impl Remade {
    /// What the run made once an act ran.
    pub fn after(&mut self, act: &Act) {
        match act {
            Act::MakeTable(spot) => {
                self.tables.insert(spot.key.clone());
            }
            Act::RenameTable(from, to) => {
                if self.tables.remove(&from.key) {
                    self.tables.insert(to.key.clone());
                }
            }
            Act::RemoveTable(spot) => {
                self.tables.remove(&spot.key);
            }
            Act::MakeIndex(_, index) => {
                self.indexes.insert(index.clone());
            }
            Act::RenameIndex(_, from, to) => {
                if self.indexes.remove(from) {
                    self.indexes.insert(to.clone());
                }
            }
            Act::RemoveIndex(_, index) => {
                self.indexes.remove(index);
            }
            Act::MakeDatabase(database) => {
                self.databases.insert(database.clone());
            }
            Act::RenameDatabase(from, to) => {
                if self.databases.remove(from) {
                    self.databases.insert(to.clone());
                }
            }
            Act::RemoveDatabase(database) => {
                self.databases.remove(database);
            }
            _ => {}
        }
    }

    fn has(&self, spot: &Spot) -> bool {
        self.tables.contains(&spot.key)
    }
}

/// How a table is named in what a person reads.
fn shown(spot: &Spot) -> String {
    spot.table.clone()
}

/// What a table is called on its database : a collection of MongoDB.
fn noun(spot: &Spot) -> &'static str {
    if spot.key.place.kind == Kind::MongoDb { "collection" } else { "table" }
}

/// A statement which runs as it was recorded.
const FRESH: Verdict = Verdict::Run(None);

/// What a run does with a statement which does `act`. `noted` : the server made the change before (its note says
/// so). `later` : the acts of the list after this one, in their order.
#[must_use]
pub fn decide(act: &Act, noted: bool, snapshot: &Snapshot, remade: &Remade, later: &[&Act]) -> Verdict {
    let new = !noted;
    let again = |why: String| Verdict::Run(Some(why));
    let unchecked = |spot: &Spot| {
        let why = snapshot.unread.get(&spot.key).cloned().unwrap_or_else(|| format!("{} was not read", shown(spot)));
        Verdict::Skip(Skip::Unchecked(why))
    };
    // A change the server never made runs ; one it made runs again for a table this run made again.
    let made_before = |spot: &Spot| {
        if new {
            FRESH
        } else if remade.has(spot) {
            again(format!("its {} {} was made again", noun(spot), shown(spot)))
        } else {
            Verdict::Skip(Skip::MadeBefore)
        }
    };
    match act {
        Act::MakeTable(spot) => match snapshot.there(spot) {
            Some(true) => Verdict::Skip(Skip::There(format!("the {} {}", noun(spot), shown(spot)))),
            None if new => FRESH,
            None => unchecked(spot),
            Some(false) if new => FRESH,
            Some(false) => match table_fate(spot, later) {
                Fate::Gone => Verdict::Skip(Skip::Later),
                Fate::Lives(last) if last.key != spot.key => {
                    // Renamed by a later change : the table is there under its new name, or is made again.
                    match snapshot.there(&last) {
                        Some(true) => {
                            Verdict::Skip(Skip::There(format!("the {} {} (renamed)", noun(&last), shown(&last))))
                        }
                        Some(false) => again(format!("the {} {} was not there", noun(spot), shown(spot))),
                        None => unchecked(spot),
                    }
                }
                Fate::Lives(_) => again(format!("the {} {} was not there", noun(spot), shown(spot))),
            },
        },
        Act::RemoveTable(spot) => match snapshot.there(spot) {
            Some(false) => Verdict::Skip(Skip::Gone(format!("the {} {}", noun(spot), shown(spot)))),
            Some(true) => made_before(spot),
            None if new => FRESH,
            None => unchecked(spot),
        },
        Act::RenameTable(from, to) => match (snapshot.there(from), snapshot.there(to)) {
            (Some(false), Some(true)) => Verdict::Skip(Skip::There(format!("the {} {}", noun(to), shown(to)))),
            (Some(true), Some(false)) => made_before(from),
            _ if new => FRESH,
            _ => Verdict::Skip(Skip::MadeBefore),
        },
        Act::AddColumn(spot, column) => match (snapshot.there(spot), snapshot.has_column(spot, column)) {
            (Some(false), _) if new => FRESH,
            (Some(false), _) => Verdict::Skip(Skip::Gone(format!("its {} {}", noun(spot), shown(spot)))),
            (_, Some(true)) => Verdict::Skip(Skip::There(format!("the column {column} of {}", shown(spot)))),
            (_, None) if new || remade.has(spot) => made_before(spot),
            (_, None) => unchecked(spot),
            (_, Some(false)) if new || remade.has(spot) => made_before(spot),
            (_, Some(false)) => match column_fate(spot, column, later) {
                Fate::Gone => Verdict::Skip(Skip::Later),
                Fate::Lives((table, name)) if table.key != spot.key || name != *column => {
                    match snapshot.has_column(&table, &name) {
                        Some(true) => Verdict::Skip(Skip::There(format!("the column {name} of {}", shown(&table)))),
                        Some(false) => again(format!("the column {column} of {} was not there", shown(spot))),
                        None => unchecked(spot),
                    }
                }
                Fate::Lives(_) => again(format!("the column {column} of {} was not there", shown(spot))),
            },
        },
        Act::RemoveColumn(spot, column) => match snapshot.has_column(spot, column) {
            Some(false) => Verdict::Skip(Skip::Gone(format!("the column {column} of {}", shown(spot)))),
            Some(true) => made_before(spot),
            None if new || remade.has(spot) => made_before(spot),
            None => unchecked(spot),
        },
        Act::RenameColumn(spot, from, to) => {
            match (snapshot.there(spot), snapshot.has_column(spot, from), snapshot.has_column(spot, to)) {
                (Some(false), ..) if new => FRESH,
                (Some(false), ..) => Verdict::Skip(Skip::Gone(format!("its {} {}", noun(spot), shown(spot)))),
                (_, Some(false), Some(true)) => {
                    Verdict::Skip(Skip::There(format!("the column {to} of {}", shown(spot))))
                }
                (_, Some(true), Some(false)) => made_before(spot),
                _ if new || remade.has(spot) => made_before(spot),
                _ => Verdict::Skip(Skip::MadeBefore),
            }
        }
        Act::MakeIndex(spot, index) => match (snapshot.there(spot), snapshot.has_index(spot, index)) {
            (Some(false), _) if new => FRESH,
            (Some(false), _) => Verdict::Skip(Skip::Gone(format!("its {} {}", noun(spot), shown(spot)))),
            (_, Some(true)) => Verdict::Skip(Skip::There(format!("the index {index} of {}", shown(spot)))),
            (_, None) if new || remade.has(spot) => made_before(spot),
            (_, None) => unchecked(spot),
            (_, Some(false)) if new || remade.has(spot) => made_before(spot),
            (_, Some(false)) => match index_fate(spot, index, later) {
                Fate::Gone => Verdict::Skip(Skip::Later),
                // Renamed by a later change : there under its new name, or made again.
                Fate::Lives((table, name)) if table.key != spot.key || name != *index => {
                    match snapshot.has_index(&table, &name) {
                        Some(true) => Verdict::Skip(Skip::There(format!("the index {name} of {}", shown(&table)))),
                        Some(false) => again(format!("the index {index} of {} was not there", shown(spot))),
                        None => unchecked(spot),
                    }
                }
                Fate::Lives(_) => again(format!("the index {index} of {} was not there", shown(spot))),
            },
        },
        Act::RenameIndex(table, from, to) => {
            // An index this run made again is renamed again, as it was the first time.
            let remade_index = || {
                if new {
                    FRESH
                } else if remade.indexes.contains(from) || table.as_ref().is_some_and(|spot| remade.has(spot)) {
                    again(format!("the index {from} was made again"))
                } else {
                    Verdict::Skip(Skip::MadeBefore)
                }
            };
            match table {
                Some(spot) => match (snapshot.has_index(spot, from), snapshot.has_index(spot, to)) {
                    (Some(false), Some(true)) => {
                        Verdict::Skip(Skip::There(format!("the index {to} of {}", shown(spot))))
                    }
                    (Some(true), Some(false)) => remade_index(),
                    _ if new => FRESH,
                    _ => Verdict::Skip(Skip::MadeBefore),
                },
                None => remade_index(),
            }
        }
        Act::RemoveIndex(Some(spot), index) => match snapshot.has_index(spot, index) {
            Some(false) => Verdict::Skip(Skip::Gone(format!("the index {index} of {}", shown(spot)))),
            Some(true) => made_before(spot),
            None if new => FRESH,
            None => Verdict::Skip(Skip::MadeBefore),
        },
        Act::RemoveIndex(None, _) | Act::Unknown => {
            if new {
                FRESH
            } else {
                Verdict::Skip(Skip::MadeBefore)
            }
        }
        Act::MakeSchema(schema) => match snapshot.schemas.get(schema) {
            Some(true) => Verdict::Skip(Skip::There(format!("the schema {}", schema.written))),
            _ if new => FRESH,
            None => Verdict::Skip(Skip::Unchecked(format!("the schema {} was not read", schema.written))),
            Some(false) => match schema_fate(schema, later) {
                Fate::Gone => Verdict::Skip(Skip::Later),
                Fate::Lives(_) => again(format!("the schema {} was not there", schema.written)),
            },
        },
        Act::RemoveSchema(schema) => match snapshot.schemas.get(schema) {
            Some(false) => Verdict::Skip(Skip::Gone(format!("the schema {}", schema.written))),
            _ if new => FRESH,
            _ => Verdict::Skip(Skip::MadeBefore),
        },
        Act::MakeDatabase(database) => match snapshot.databases.get(database) {
            Some(true) => Verdict::Skip(Skip::There(format!("the database {}", database.written))),
            _ if new => FRESH,
            None => Verdict::Skip(Skip::Unchecked(format!("the database {} was not read", database.written))),
            Some(false) => match database_fate(database, later) {
                Fate::Gone => Verdict::Skip(Skip::Later),
                Fate::Lives(last) if last != *database && snapshot.databases.get(&last) == Some(&true) => {
                    Verdict::Skip(Skip::There(format!("the database {} (renamed)", last.written)))
                }
                Fate::Lives(_) => again(format!("the database {} was not there", database.written)),
            },
        },
        Act::RemoveDatabase(database) => match snapshot.databases.get(database) {
            Some(false) => Verdict::Skip(Skip::Gone(format!("the database {}", database.written))),
            _ if new || remade.databases.contains(database) => {
                if new {
                    FRESH
                } else {
                    again(format!("the database {} was made again", database.written))
                }
            }
            _ => Verdict::Skip(Skip::MadeBefore),
        },
        Act::RenameDatabase(from, to) => match (snapshot.databases.get(from), snapshot.databases.get(to)) {
            (Some(false), Some(true)) => Verdict::Skip(Skip::There(format!("the database {}", to.written))),
            _ if new => FRESH,
            (Some(true), Some(false)) if remade.databases.contains(from) => {
                again(format!("the database {} was made again", from.written))
            }
            _ => Verdict::Skip(Skip::MadeBefore),
        },
        Act::ChangeDatabase(database) => {
            if new {
                FRESH
            } else if remade.databases.contains(database) {
                again(format!("the database {} was made again", database.written))
            } else {
                Verdict::Skip(Skip::MadeBefore)
            }
        }
        Act::Change(spot) => made_before(spot),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place() -> Place {
        Place { instance: "pg".to_owned(), kind: Kind::PostgreSql }
    }

    fn spot(table: &str) -> Spot {
        Spot::of(&place(), "shop", &Name::qualified("public", table))
    }

    fn snapshot(tables: &[(&str, Option<&[&str]>)]) -> Snapshot {
        let mut known = Snapshot::default();
        for (name, columns) in tables {
            let table = Table {
                there: columns.is_some(),
                columns: columns.map(|columns| columns.iter().map(|column| (*column).to_owned()).collect()),
                indexes: Some(Vec::new()),
                read: true,
            };
            known.tables.insert(spot(name).key, table);
        }
        known
    }

    fn run(act: &Act, noted: bool, known: &Snapshot, later: &[Act]) -> Verdict {
        let later: Vec<&Act> = later.iter().collect();
        decide(act, noted, known, &Remade::default(), &later)
    }

    #[test]
    fn a_table_is_named_the_way_each_database_compares_names() {
        let mysql = Place { instance: "m".to_owned(), kind: Kind::MySql };
        let one = Spot::of(&mysql, "Shop", &Name::plain("Orders"));
        let other = Spot::of(&mysql, "shop", &Name::qualified("SHOP", "orders"));
        assert_eq!(one.key, other.key, "MySQL does not tell capitals from small letters");
        assert_eq!((one.database.as_str(), one.table.as_str()), ("Shop", "Orders"), "the catalog is asked as written");
        let pg = Spot::of(&place(), "shop", &Name::plain("Orders"));
        assert_eq!(pg.table, "public.Orders");
        assert_ne!(pg.key, spot("orders").key, "PostgreSQL does");
        assert_eq!(Spot::of_change(&place(), "shop", "public.employees_create"), spot("employees_create"));
        let mongo = Place { instance: "mongo".to_owned(), kind: Kind::MongoDb };
        assert_eq!(Spot::of_change(&mongo, "shop", "a.b").table, "a.b", "a collection may have a dot in its name");
    }

    /// The case of the screenshot : a table made by the panel of this server, removed by hand, is made again.
    #[test]
    fn a_table_made_before_and_removed_by_hand_is_made_again() {
        let made = Act::MakeTable(spot("employees_create"));
        let gone = snapshot(&[("employees_create", None)]);
        assert_eq!(
            run(&made, true, &gone, &[]),
            Verdict::Run(Some("the table public.employees_create was not there".to_owned()))
        );
        // There : left as it is, made before or not.
        let there = snapshot(&[("employees_create", Some(&["id", "name"]))]);
        assert_eq!(
            run(&made, true, &there, &[]),
            Verdict::Skip(Skip::There("the table public.employees_create".to_owned()))
        );
        assert_eq!(
            run(&made, false, &there, &[]),
            Verdict::Skip(Skip::There("the table public.employees_create".to_owned()))
        );
        // Never made here : it runs.
        assert_eq!(run(&made, false, &gone, &[]), Verdict::Run(None));
        // A later change removes it : the list ends without it.
        let removed = Act::RemoveTable(spot("employees_create"));
        assert_eq!(run(&made, true, &gone, &[removed]), Verdict::Skip(Skip::Later));
        // Not read : a change made before is taken as made, one never made runs.
        let mut unread = Snapshot::default();
        unread.unread.insert(spot("employees_create").key, "the server did not answer".to_owned());
        assert_eq!(
            run(&made, true, &unread, &[]),
            Verdict::Skip(Skip::Unchecked("the server did not answer".to_owned()))
        );
        assert_eq!(run(&made, false, &unread, &[]), Verdict::Run(None));
    }

    #[test]
    fn a_table_renamed_later_is_looked_for_under_its_last_name() {
        let made = Act::MakeTable(spot("orders"));
        let renamed = Act::RenameTable(spot("orders"), spot("purchases"));
        let there = snapshot(&[("orders", None), ("purchases", Some(&["id"]))]);
        assert_eq!(
            run(&made, true, &there, std::slice::from_ref(&renamed)),
            Verdict::Skip(Skip::There("the table public.purchases (renamed)".to_owned()))
        );
        let neither = snapshot(&[("orders", None), ("purchases", None)]);
        assert_eq!(
            run(&made, true, &neither, std::slice::from_ref(&renamed)),
            Verdict::Run(Some("the table public.orders was not there".to_owned()))
        );
        // The rename then runs again : the table made again has the old name.
        let mut remade = Remade::default();
        remade.after(&made);
        let mut known = neither;
        known.after(&made);
        assert_eq!(
            decide(&renamed, true, &known, &remade, &[]),
            Verdict::Run(Some("its table public.orders was made again".to_owned()))
        );
        // Renamed here before : nothing to do.
        assert_eq!(
            run(&renamed, true, &there, &[]),
            Verdict::Skip(Skip::There("the table public.purchases".to_owned()))
        );
    }

    #[test]
    fn what_a_change_removes_is_removed_once() {
        let removed = Act::RemoveTable(spot("old"));
        let there = snapshot(&[("old", Some(&["id"]))]);
        assert_eq!(run(&removed, false, &there, &[]), Verdict::Run(None));
        // Removed here before, and made again by somebody since : it stays.
        assert_eq!(run(&removed, true, &there, &[]), Verdict::Skip(Skip::MadeBefore));
        let gone = snapshot(&[("old", None)]);
        assert_eq!(run(&removed, false, &gone, &[]), Verdict::Skip(Skip::Gone("the table public.old".to_owned())));
        // Unless this run made it again from the changes before : then it goes again, as it went the first time.
        let mut remade = Remade::default();
        remade.after(&Act::MakeTable(spot("old")));
        assert_eq!(
            decide(&removed, true, &there, &remade, &[]),
            Verdict::Run(Some("its table public.old was made again".to_owned()))
        );
    }

    #[test]
    fn a_column_removed_by_hand_is_added_again_unless_a_later_change_removes_or_renames_it() {
        let added = Act::AddColumn(spot("items"), "price".to_owned());
        let without = snapshot(&[("items", Some(&["id", "name"]))]);
        assert_eq!(
            run(&added, true, &without, &[]),
            Verdict::Run(Some("the column price of public.items was not there".to_owned()))
        );
        let with = snapshot(&[("items", Some(&["id", "price"]))]);
        assert_eq!(
            run(&added, true, &with, &[]),
            Verdict::Skip(Skip::There("the column price of public.items".to_owned()))
        );
        assert_eq!(
            run(&added, false, &with, &[]),
            Verdict::Skip(Skip::There("the column price of public.items".to_owned()))
        );
        let dropped = Act::RemoveColumn(spot("items"), "price".to_owned());
        assert_eq!(run(&added, true, &without, std::slice::from_ref(&dropped)), Verdict::Skip(Skip::Later));
        let renamed = Act::RenameColumn(spot("items"), "price".to_owned(), "cost".to_owned());
        let renamed_there = snapshot(&[("items", Some(&["id", "cost"]))]);
        assert_eq!(
            run(&added, true, &renamed_there, std::slice::from_ref(&renamed)),
            Verdict::Skip(Skip::There("the column cost of public.items".to_owned()))
        );
        // Its table is not there : a change made before waits for the change which makes the table.
        let no_table = snapshot(&[("items", None)]);
        assert_eq!(run(&added, true, &no_table, &[]), Verdict::Skip(Skip::Gone("its table public.items".to_owned())));
        assert_eq!(run(&added, false, &no_table, &[]), Verdict::Run(None));
        // A column removed here before which is there again : it stays.
        assert_eq!(run(&dropped, true, &with, &[]), Verdict::Skip(Skip::MadeBefore));
        assert_eq!(
            run(&dropped, false, &without, &[]),
            Verdict::Skip(Skip::Gone("the column price of public.items".to_owned()))
        );
    }

    #[test]
    fn a_table_made_again_gets_every_change_made_to_it_after() {
        // The table is made again by this run : what the changes after its making did to it is done again.
        let mut remade = Remade::default();
        let made = Act::MakeTable(spot("items"));
        remade.after(&made);
        let mut known = snapshot(&[("items", None)]);
        known.after(&made);
        let added = Act::AddColumn(spot("items"), "price".to_owned());
        assert_eq!(
            decide(&added, true, &known, &remade, &[]),
            Verdict::Run(Some("its table public.items was made again".to_owned()))
        );
        let changed = Act::Change(spot("items"));
        assert_eq!(
            decide(&changed, true, &known, &remade, &[]),
            Verdict::Run(Some("its table public.items was made again".to_owned()))
        );
        // A change of another table, made before, does not run again.
        assert_eq!(decide(&Act::Change(spot("other")), true, &known, &remade, &[]), Verdict::Skip(Skip::MadeBefore));
        assert_eq!(decide(&Act::Unknown, true, &known, &remade, &[]), Verdict::Skip(Skip::MadeBefore));
        assert_eq!(decide(&Act::Unknown, false, &known, &remade, &[]), Verdict::Run(None));
    }

    #[test]
    fn an_index_removed_by_hand_is_made_again() {
        let made = Act::MakeIndex(spot("items"), "ix_name".to_owned());
        let mut known = snapshot(&[("items", Some(&["id", "name"]))]);
        assert_eq!(
            run(&made, true, &known, &[]),
            Verdict::Run(Some("the index ix_name of public.items was not there".to_owned()))
        );
        assert_eq!(
            run(&made, true, &known, &[Act::RemoveIndex(None, "ix_name".to_owned())]),
            Verdict::Skip(Skip::Later)
        );
        known.after(&made);
        assert_eq!(
            run(&made, true, &known, &[]),
            Verdict::Skip(Skip::There("the index ix_name of public.items".to_owned()))
        );
    }

    #[test]
    fn an_index_renamed_by_a_later_change_is_looked_for_under_its_new_name() {
        let made = Act::MakeIndex(spot("items"), "ix_state".to_owned());
        let renamed = Act::RenameIndex(None, "ix_state".to_owned(), "ix_status".to_owned());
        let mut known = snapshot(&[("items", Some(&["id", "state"]))]);
        if let Some(table) = known.tables.get_mut(&spot("items").key) {
            table.indexes = Some(vec!["ix_status".to_owned()]);
        }
        assert_eq!(
            run(&made, true, &known, std::slice::from_ref(&renamed)),
            Verdict::Skip(Skip::There("the index ix_status of public.items".to_owned()))
        );
        let of_table = Act::RenameIndex(Some(spot("items")), "ix_state".to_owned(), "ix_status".to_owned());
        assert_eq!(
            run(&of_table, true, &known, &[]),
            Verdict::Skip(Skip::There("the index ix_status of public.items".to_owned()))
        );
        // Neither there : made again under its first name, then renamed again.
        if let Some(table) = known.tables.get_mut(&spot("items").key) {
            table.indexes = Some(Vec::new());
        }
        assert_eq!(
            run(&made, true, &known, std::slice::from_ref(&of_table)),
            Verdict::Run(Some("the index ix_state of public.items was not there".to_owned()))
        );
        let mut remade = Remade::default();
        remade.after(&made);
        known.after(&made);
        assert_eq!(
            decide(&of_table, true, &known, &remade, &[]),
            Verdict::Run(Some("the index ix_state was made again".to_owned()))
        );
        // Its table not named (PostgreSQL) : renamed again when this run made it again, else left.
        assert_eq!(
            decide(&renamed, true, &known, &remade, &[]),
            Verdict::Run(Some("the index ix_state was made again".to_owned()))
        );
        assert_eq!(decide(&renamed, true, &known, &Remade::default(), &[]), Verdict::Skip(Skip::MadeBefore));
    }

    #[test]
    fn schemas_and_databases_are_made_again_when_they_are_not_there() {
        let schema = SchemaKey::of(&place(), "shop", "sales");
        let mut known = Snapshot::default();
        known.schemas.insert(schema.clone(), false);
        assert_eq!(
            run(&Act::MakeSchema(schema.clone()), true, &known, &[]),
            Verdict::Run(Some("the schema sales was not there".to_owned()))
        );
        assert_eq!(
            run(&Act::MakeSchema(schema.clone()), true, &known, &[Act::RemoveSchema(schema.clone())]),
            Verdict::Skip(Skip::Later)
        );
        known.schemas.insert(schema.clone(), true);
        assert_eq!(
            run(&Act::MakeSchema(schema), false, &known, &[]),
            Verdict::Skip(Skip::There("the schema sales".to_owned()))
        );
        let database = DatabaseKey::of(&place(), "shop");
        let renamed = DatabaseKey::of(&place(), "store");
        known.databases.insert(database.clone(), false);
        known.databases.insert(renamed.clone(), true);
        let made = Act::MakeDatabase(database.clone());
        assert_eq!(
            run(&made, true, &known, &[Act::RenameDatabase(database.clone(), renamed.clone())]),
            Verdict::Skip(Skip::There("the database store (renamed)".to_owned()))
        );
        known.databases.insert(renamed.clone(), false);
        assert_eq!(
            run(&made, true, &known, &[Act::RenameDatabase(database.clone(), renamed)]),
            Verdict::Run(Some("the database shop was not there".to_owned()))
        );
        assert_eq!(run(&made, true, &known, &[Act::RemoveDatabase(database.clone())]), Verdict::Skip(Skip::Later));
        // A table of a database a later change removes is not made again.
        let table = Act::MakeTable(spot("items"));
        let gone = snapshot(&[("items", None)]);
        assert_eq!(run(&table, true, &gone, &[Act::RemoveDatabase(database)]), Verdict::Skip(Skip::Later));
    }

    #[test]
    fn what_a_run_did_is_what_the_next_statements_see() {
        let mut known = snapshot(&[("a", Some(&["x", "y"]))]);
        known.after(&Act::RenameColumn(spot("a"), "x".to_owned(), "x_renaming".to_owned()));
        known.after(&Act::RenameColumn(spot("a"), "y".to_owned(), "x".to_owned()));
        known.after(&Act::RenameColumn(spot("a"), "x_renaming".to_owned(), "y".to_owned()));
        assert_eq!(
            known.tables.get(&spot("a").key).and_then(|table| table.columns.clone()),
            Some(vec!["y".to_owned(), "x".to_owned()])
        );
        known.after(&Act::RenameTable(spot("a"), spot("b")));
        assert_eq!(known.there(&spot("a")), Some(false));
        assert_eq!(known.has_column(&spot("b"), "y"), Some(true));
        known.after(&Act::Change(spot("b")));
        assert_eq!(known.has_column(&spot("b"), "y"), None, "what else changed is read again");
        known.forget(&spot("b").key);
        assert_eq!(known.there(&spot("b")), None);
    }
}
