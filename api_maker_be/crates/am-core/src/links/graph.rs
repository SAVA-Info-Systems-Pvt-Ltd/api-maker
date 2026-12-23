//! What a write of a table reaches besides its own rows ([`Graph::follow`]), as far as the database does it by itself : the
//! views which show the table, the tables its triggers write, the ones its foreign keys change or empty with it, and
//! whatever these reach in turn.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use am_ddl::Kind;
use parking_lot::RwLock;

use super::sql::{Columns, Defined, Does, Event, Name, On};
use crate::FastMap;
use crate::cache::counters::{in_small_letters, one_name};

/// A table or a view : its database, and its one name there ([`one_name`]).
pub(crate) type Table = (String, String);

/// Where a statement runs when nobody can tell in which database. (No name is like that.)
pub(crate) const NOWHERE: &str = "\0";

/// A name as the catalog of a database says it, as this module knows it. `schema` is empty where tables are in none.
pub(crate) fn table(database: &str, schema: &str, name: &str) -> Table {
    let name = if schema.is_empty() { name.to_owned() } else { format!("{schema}.{name}") };
    (in_small_letters(database.to_owned()), one_name(&name))
}

/// A routine of a database : what its catalog knows it by, and the database it is in.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct RoutineId {
    pub(super) database: String,
    /// Its number (PostgreSQL), or its name with its schema, as the catalog writes them.
    pub(super) id: String,
}

/// What runs when rows of a table are written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Trigger {
    pub(super) table: Table,
    /// The database and the schema its names are looked for in, when they say none.
    pub(super) home: (String, String),
    pub(super) on: BTreeSet<Event>,
    pub(super) runs: Runs,
    /// It can run at the end of the transaction (PostgreSQL, `DEFERRABLE`).
    pub(super) can_wait: bool,
}

/// What a trigger runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Runs {
    /// These statements. `None` : the database does not tell which.
    Text(Option<String>),
    Routine(RoutineId),
}

/// What a foreign key does with the rows which refer to a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Action {
    Nothing,
    /// They go with it, or take its new key.
    Cascade,
    /// Their columns are emptied.
    Empty,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Reference {
    pub(super) child: Table,
    /// In small letters. None : any.
    pub(super) columns: BTreeSet<String>,
    pub(super) parent: Table,
    pub(super) parent_columns: BTreeSet<String>,
    pub(super) on_delete: Action,
    pub(super) on_update: Action,
}

/// What a view shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Shows {
    /// The rows of this one. `through` : a write of the view writes it.
    Table { table: Table, through: bool },
    /// What a function reads.
    Routine(RoutineId),
    /// What this query reads. `None` : the database does not tell it.
    Text(Option<String>),
}

/// What a database says of its tables.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(super) struct Facts {
    pub(super) databases: BTreeSet<String>,
    /// Every table and every view.
    pub(super) tables: BTreeSet<Table>,
    pub(super) shows: Vec<(Table, Shows)>,
    pub(super) triggers: Vec<Trigger>,
    pub(super) references: Vec<Reference>,
    /// Every routine somebody made, by its schema (empty where there is none) and its name.
    pub(super) routines: Vec<(RoutineId, String, String)>,
    /// What the routines do which run by themselves, and the ones they call. `None` : the database does not tell.
    pub(super) texts: BTreeMap<RoutineId, Option<String>>,
    /// The routines which statements of somebody called : what they do is asked for too.
    pub(super) called: BTreeSet<RoutineId>,
    /// The routines the database lets write nothing themselves, whatever their text says. (The ones they call can.)
    pub(super) only_read: BTreeSet<RoutineId>,
}

impl Facts {
    pub(super) fn extend(&mut self, other: Self) {
        self.databases.extend(other.databases);
        self.tables.extend(other.tables);
        self.shows.extend(other.shows);
        self.triggers.extend(other.triggers);
        self.references.extend(other.references);
        self.routines.extend(other.routines);
        self.texts.extend(other.texts);
        self.called.extend(other.called);
        self.only_read.extend(other.only_read);
    }
}

/// The number of a table in its graph.
type Node = u32;

/// The tables a text names which a graph does not have, and the databases it has nothing of. Their numbers go on where the ones
/// of the graph end.
#[derive(Debug, Default)]
struct New {
    tables: Vec<Table>,
    outside: BTreeSet<String>,
    /// A name which is known nowhere is a table all the same : somebody made it since. (In what a view or a trigger does it is
    /// what a `WITH` names, or a temporary one.)
    takes_any: bool,
}

/// What a text does, by the tables of the graph.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct Effects {
    writes: BTreeSet<(Node, Event)>,
    starting: BTreeSet<Table>,
    /// It writes tables of its database nobody can tell.
    unknown: bool,
    reads: BTreeSet<Node>,
    reads_unknown: bool,
    calls: BTreeSet<RoutineId>,
    /// The columns it gives values in the row it runs for.
    own: Option<Columns>,
    /// The tables and views it makes, changes or removes.
    changed: BTreeMap<Node, Defined>,
    /// It changes something else tables hang together by, or tables nobody can tell ([`Does::changes_tables`]).
    defines: bool,
    /// It does something no row shows ([`Does::acts`]).
    acts: bool,
}

/// A routine, and what it does once its text was read.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Routine {
    schema: String,
    name: String,
    /// [`Facts::only_read`]
    only_reads: bool,
    effects: Option<Arc<Effects>>,
}

/// A trigger of a table, with what it does.
#[derive(Debug, Clone)]
struct Running {
    on: BTreeSet<Event>,
    effects: Arc<Effects>,
    /// [`Trigger::can_wait`]
    can_wait: bool,
}

/// What a write reaches.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct Reached {
    /// The tables and views whose rows can be others now.
    pub(crate) tables: BTreeSet<Table>,
    /// Tables nobody knows the whole name of : what it starts with.
    pub(crate) starting: BTreeSet<Table>,
    /// Databases of which nobody knows which tables.
    pub(crate) databases: BTreeSet<String>,
    /// Tables and views which are made, changed or removed with it.
    pub(crate) changed: BTreeSet<Table>,
    /// Something else tables hang together by is changed with it, or tables nobody can tell.
    pub(crate) defines: bool,
    /// Something is done no row shows.
    pub(crate) acts: bool,
    /// Routines which run with it whose texts were not read yet.
    pub(super) unread: BTreeSet<RoutineId>,
    /// Databases a statement names of which nothing is known.
    pub(super) outside: BTreeSet<String>,
    /// What a statement reads, and whether it reads what nobody can tell. (Not said of a write.)
    pub(crate) reads: BTreeSet<Table>,
    pub(crate) reads_unknown: bool,
}

/// How the tables of the databases of a server hang together.
#[derive(Debug)]
pub(crate) struct Graph {
    kind: Kind,
    pub(super) databases: BTreeSet<String>,
    names: Vec<Table>,
    /// How many of them the database has. (The ones after these are named by a text.)
    there: usize,
    nodes: FastMap<Table, Node>,
    /// The tables of a database by the last part of their names, for a name which says no schema.
    by_last: FastMap<Table, Vec<Node>>,
    /// Which ones show rows of a table.
    shown_in: FastMap<Node, BTreeSet<Node>>,
    /// The ones which show what nobody knows, by their databases.
    show_anything: BTreeMap<String, BTreeSet<Node>>,
    /// What a write of a view writes.
    through: FastMap<Node, BTreeSet<Node>>,
    triggers: FastMap<Node, Vec<Running>>,
    references: FastMap<Node, Vec<Reference>>,
    routines: BTreeMap<RoutineId, Routine>,
    routines_by_name: FastMap<String, Vec<RoutineId>>,
    /// The routines which run by themselves whose texts were not read yet.
    pub(super) unread: BTreeSet<RoutineId>,
    /// The databases somebody writes or shows tables of which this graph knows nothing about.
    pub(super) outside: BTreeSet<String>,
    /// What was followed before.
    followed: RwLock<FastMap<(Node, Event), Arc<Reached>>>,
}

/// How many writes a graph remembers the reach of.
const MOST_FOLLOWED: usize = 10_000;

impl Graph {
    pub(super) fn of(kind: Kind, facts: &Facts) -> Self {
        let mut graph = Self {
            kind,
            databases: facts.databases.clone(),
            names: Vec::with_capacity(facts.tables.len()),
            there: facts.tables.len(),
            nodes: FastMap::default(),
            by_last: FastMap::default(),
            shown_in: FastMap::default(),
            show_anything: BTreeMap::new(),
            through: FastMap::default(),
            triggers: FastMap::default(),
            references: FastMap::default(),
            routines: BTreeMap::new(),
            routines_by_name: FastMap::default(),
            unread: BTreeSet::new(),
            outside: BTreeSet::new(),
            followed: RwLock::default(),
        };
        for table in &facts.tables {
            graph.node(table);
        }
        for (id, schema, name) in &facts.routines {
            let (schema, name) = (in_small_letters(schema.clone()), in_small_letters(name.clone()));
            graph.routines_by_name.entry(name.clone()).or_default().push(id.clone());
            let only_reads = facts.only_read.contains(id);
            graph.routines.insert(id.clone(), Routine { schema, name, only_reads, effects: None });
        }
        graph.read_routines(&facts.texts);
        for (view, shows) in &facts.shows {
            let view = graph.node(view);
            graph.shows(view, shows);
        }
        for trigger in &facts.triggers {
            let effects = match &trigger.runs {
                Runs::Text(text) => {
                    let on = On { schema: schema_of(&trigger.table), table: last_of(&trigger.table.1) };
                    let effects = text.as_deref().map(|text| graph.effects_of(text, &trigger.home, Some(on)));
                    effects.unwrap_or(Effects { unknown: true, ..Effects::default() })
                }
                Runs::Routine(routine) => Effects { calls: BTreeSet::from([routine.clone()]), ..Effects::default() },
            };
            let node = graph.node(&trigger.table);
            graph.will_run(&effects);
            let (on, can_wait) = (trigger.on.clone(), trigger.can_wait);
            graph.triggers.entry(node).or_default().push(Running { on, effects: Arc::new(effects), can_wait });
        }
        for reference in &facts.references {
            graph.node(&reference.child);
            let parent = graph.node(&reference.parent);
            graph.references.entry(parent).or_default().push(reference.clone());
        }
        for (database, _) in facts.references.iter().map(|reference| &reference.child) {
            graph.is_of(database);
        }
        graph.will_run(&Effects { calls: facts.called.clone(), ..Effects::default() });
        graph
    }

    /// Something of a database is written or shown.
    fn is_of(&mut self, database: &str) {
        if !self.databases.contains(database) {
            self.outside.insert(database.to_owned());
        }
    }

    /// Notes the routines which run with a text and were not read : the ones it calls, and the ones these call.
    fn will_run(&mut self, effects: &Effects) {
        let mut waiting: Vec<RoutineId> = effects.calls.iter().cloned().collect();
        let mut met = BTreeSet::new();
        while let Some(call) = waiting.pop() {
            if !met.insert(call.clone()) {
                continue;
            }
            match self.routines.get(&call).map(|routine| routine.effects.as_deref()) {
                Some(Some(effects)) => waiting.extend(effects.calls.iter().cloned()),
                Some(None) => drop(self.unread.insert(call)),
                None => {}
            }
        }
    }

    /// This graph, with what more routines do.
    pub(super) fn with(&self, texts: &BTreeMap<RoutineId, Option<String>>) -> Self {
        let mut graph = Self {
            kind: self.kind,
            databases: self.databases.clone(),
            names: self.names.clone(),
            there: self.there,
            nodes: self.nodes.clone(),
            by_last: self.by_last.clone(),
            shown_in: self.shown_in.clone(),
            show_anything: self.show_anything.clone(),
            through: self.through.clone(),
            triggers: self.triggers.clone(),
            references: self.references.clone(),
            routines: self.routines.clone(),
            routines_by_name: self.routines_by_name.clone(),
            unread: BTreeSet::new(),
            outside: self.outside.clone(),
            followed: RwLock::default(),
        };
        graph.read_routines(texts);
        graph
    }

    /// The routines these ones call which were not read yet.
    pub(super) fn called_by<'a>(&self, routines: impl Iterator<Item = &'a RoutineId>) -> BTreeSet<RoutineId> {
        let effects = routines.filter_map(|routine| self.routines.get(routine)?.effects.as_ref());
        let is_unread = |id: &&RoutineId| self.routines.get(*id).is_some_and(|routine| routine.effects.is_none());
        effects.flat_map(|effects| &effects.calls).filter(is_unread).cloned().collect()
    }

    /// Whether a graph which was read later says the same of the same tables.
    pub(super) fn is_as(&self, other: &Self) -> bool {
        self.databases == other.databases
            && self.nodes.len() == other.nodes.len()
            && self.nodes.keys().all(|table| other.nodes.contains_key(table))
            && self.links_as(other)
    }

    /// Whether a graph which was read later says the same of what a write reaches, and a routine : it can have tables more,
    /// which nothing hangs together with. (A catalog says what it knows in any order.)
    pub(super) fn links_as(&self, other: &Self) -> bool {
        let links = |graph: &Self| {
            let name = |node: &Node| graph.names[*node as usize].clone();
            let names = |nodes: &BTreeSet<Node>| nodes.iter().map(name).collect::<BTreeSet<_>>();
            let shown: BTreeMap<_, _> = graph.shown_in.iter().map(|(node, by)| (name(node), names(by))).collect();
            let through: BTreeMap<_, _> = graph.through.iter().map(|(node, to)| (name(node), names(to))).collect();
            let anything: BTreeMap<_, _> =
                graph.show_anything.iter().map(|(database, by)| (database.clone(), names(by))).collect();
            let effects = |effects: &Effects| {
                let writes: BTreeSet<_> =
                    effects.writes.iter().map(|(node, event)| (name(node), event.clone())).collect();
                let changed: BTreeSet<_> = effects.changed.iter().map(|(node, how)| (name(node), *how)).collect();
                let reads = (names(&effects.reads), effects.reads_unknown);
                let does = (effects.unknown, effects.defines, effects.acts, changed);
                (writes, effects.starting.clone(), effects.calls.clone(), effects.own.clone(), reads, does)
            };
            let triggers: BTreeMap<_, BTreeSet<_>> = graph
                .triggers
                .iter()
                .map(|(node, triggers)| {
                    let says = |trigger: &Running| (trigger.on.clone(), effects(&trigger.effects), trigger.can_wait);
                    (name(node), triggers.iter().map(says).collect())
                })
                .collect();
            let routines: BTreeMap<_, _> = graph
                .routines
                .iter()
                .map(|(id, routine)| {
                    let is = (routine.schema.clone(), routine.name.clone(), routine.only_reads);
                    (id.clone(), (is, routine.effects.as_ref().map(|does| effects(does))))
                })
                .collect();
            ((shown, through, anything, triggers), routines)
        };
        let references =
            |graph: &Self| -> BTreeSet<Reference> { graph.references.values().flatten().cloned().collect() };
        let ((links_of_own, own), (links_of_other, others)) = (links(self), links(other));
        // (A statement which calls a routine nobody knows is taken for one which calls a function every database has.)
        links_of_own == links_of_other
            && references(self) == references(other)
            && own.len() == others.len()
            && own.iter().all(|(id, (is, does))| {
                others.get(id).is_some_and(|(other, does_there)| {
                    // (Nobody asked what it does : it can have been anything.)
                    is == other && (does.is_none() || does == does_there)
                })
            })
    }

    /// Whether the database has a table or a view of this name, as far as this graph knows.
    pub(crate) fn has(&self, table: &Table) -> bool {
        self.nodes.contains_key(table)
    }

    /// The number of a table, which is one of the graph from now on.
    fn node(&mut self, table: &Table) -> Node {
        if let Some(node) = self.nodes.get(table) {
            return *node;
        }
        let node = Node::try_from(self.names.len()).unwrap_or(Node::MAX);
        self.names.push(table.clone());
        self.nodes.insert(table.clone(), node);
        self.by_last.entry((table.0.clone(), last_of(&table.1).to_owned())).or_default().push(node);
        node
    }

    fn read_routines(&mut self, texts: &BTreeMap<RoutineId, Option<String>>) {
        for (id, text) in texts {
            let known = self.routines.get(id).map(|routine| (routine.schema.clone(), routine.only_reads));
            let Some((schema, only_reads)) = known else { continue };
            let home = (id.database.clone(), schema);
            let mut effects = match text {
                Some(text) => self.effects_of(text, &home, None),
                None => Effects { unknown: true, reads_unknown: true, ..Effects::default() },
            };
            if only_reads {
                let Effects { reads, reads_unknown, calls, own, acts, .. } = effects;
                effects = Effects { reads, reads_unknown, calls, own, acts, ..Effects::default() };
            }
            if let Some(routine) = self.routines.get_mut(id) {
                routine.effects = Some(Arc::new(effects));
            }
        }
    }

    fn shows(&mut self, view: Node, shows: &Shows) {
        match shows {
            Shows::Table { table, through } => {
                self.is_of(&table.0);
                let shown = self.node(table);
                self.shown_in.entry(shown).or_default().insert(view);
                if *through {
                    self.through.entry(view).or_default().insert(shown);
                }
            }
            Shows::Text(text) => {
                let name = self.names[view as usize].clone();
                let home = (name.0.clone(), schema_of(&name).to_owned());
                let effects = match text {
                    Some(text) => self.effects_of(text, &home, None),
                    None => Effects { reads_unknown: true, ..Effects::default() },
                };
                for shown in &effects.reads {
                    self.shown_in.entry(*shown).or_default().insert(view);
                    self.through.entry(view).or_default().insert(*shown);
                }
                self.shows_what_it_reads(view, &effects);
            }
            Shows::Routine(routine) => {
                let calls = Effects { calls: BTreeSet::from([routine.clone()]), ..Effects::default() };
                self.shows_what_it_reads(view, &calls);
            }
        }
    }

    /// A view shows what a text reads, and the routines it calls.
    fn shows_what_it_reads(&mut self, view: Node, effects: &Effects) {
        self.will_run(effects);
        let mut waiting = vec![effects.clone()];
        let mut met = BTreeSet::new();
        while let Some(effects) = waiting.pop() {
            for shown in &effects.reads {
                if *shown != view {
                    self.shown_in.entry(*shown).or_default().insert(view);
                }
            }
            if effects.reads_unknown {
                let database = self.names[view as usize].0.clone();
                self.show_anything.entry(database).or_default().insert(view);
            }
            for call in effects.calls {
                if met.insert(call.clone())
                    && let Some(routine) = self.routines.get(&call)
                {
                    let unread = || Effects { reads_unknown: true, ..Effects::default() };
                    waiting.push(routine.effects.as_deref().cloned().unwrap_or_else(unread));
                }
            }
        }
    }

    /// The tables a name of a text stands for, in a text whose names are looked for in `home` when they say no more : none for
    /// one nobody knows.
    fn tables_named(&self, name: &Name, home: &(String, String)) -> Named {
        let (database, parts) = self.whole(name, &home.0);
        let one = |schema: &str, table: &str| Named::One(self::table(&database, schema, table));
        let any = |table: &str| {
            let found = self.by_last.get(&(database.clone(), table.to_owned())).cloned().unwrap_or_default();
            Named::Any(found)
        };
        match (self.kind, parts.as_slice()) {
            // Whoever runs the text says in which schemas it is looked for : it can be in any.
            (Kind::PostgreSql, [table]) => any(table),
            (Kind::PostgreSql, [.., schema, table]) => one(schema, table),
            (_, [table]) if !name_is_whole(name) => {
                Named::Any(self.nodes.get(&(database.clone(), table.clone())).copied().into_iter().collect())
            }
            (_, [.., table]) => one("", table),
            (_, []) => Named::Any(Vec::new()),
        }
    }

    /// The database a name says it is in (`home` when it says none), and the rest of it.
    fn whole(&self, name: &Name, home: &str) -> (String, Vec<String>) {
        let parts = &name.0;
        match self.kind {
            // (The name of a collection can have points : what commands name is in parts already.)
            Kind::MongoDb if parts.len() > 1 => (parts[0].clone(), parts[1..].to_vec()),
            Kind::MySql | Kind::MariaDb if parts.len() > 1 => {
                (parts[parts.len() - 2].clone(), parts[parts.len() - 1..].to_vec())
            }
            _ => (home.to_owned(), parts.clone()),
        }
    }

    /// Whether somebody made a routine with one of these names, of the ones a text which runs in `database` can call.
    pub(super) fn has_routine_named<'a>(&self, names: impl IntoIterator<Item = &'a Name>, database: &str) -> bool {
        let home = (in_small_letters(database.to_owned()), String::new());
        names.into_iter().any(|name| !self.routines_named(name, &home).is_empty())
    }

    /// The routines a call can mean : none for a function every database has.
    fn routines_named(&self, name: &Name, home: &(String, String)) -> BTreeSet<RoutineId> {
        let last = name.0.last().map_or("", String::as_str);
        // A schema, or a database (`stock.count_again`).
        let before = name.0.iter().rev().nth(1).filter(|part| !part.is_empty());
        let is_it = |(id, routine): &(&RoutineId, &Routine)| {
            let database = in_small_letters(id.database.clone());
            before.map_or(database == home.0, |one| {
                routine.schema == *one || (routine.schema.is_empty() && database == *one)
            })
        };
        let called_so = self.routines_by_name.get(last).into_iter().flatten();
        called_so.filter_map(|id| self.routines.get_key_value(id)).filter(is_it).map(|(id, _)| id.clone()).collect()
    }

    /// What a text does, whose names are looked for in `home`.
    fn effects_of(&mut self, text: &str, home: &(String, String), on: Option<On<'_>>) -> Effects {
        let does = super::sql::read_made(self.kind, text, on);
        let mut new = New::default();
        let effects = self.effects(&does, home, &mut new);
        for table in &new.tables {
            self.node(table);
        }
        self.outside.extend(new.outside);
        effects
    }

    fn effects(&self, does: &Does, home: &(String, String), new: &mut New) -> Effects {
        let mut effects = Effects {
            // (Whoever changes what tables hang together by can change what any of them shows.)
            unknown: does.writes_unknown || does.changes_tables,
            defines: does.changes_tables,
            acts: does.acts,
            reads_unknown: does.reads_unknown,
            own: does.own.clone(),
            ..Effects::default()
        };
        for write in &does.writes {
            for node in self.nodes_of(&write.table, home, new) {
                effects.writes.insert((node, write.event.clone()));
            }
        }
        for name in &does.reads {
            effects.reads.extend(self.nodes_of(name, home, new));
        }
        // (A table which is made has a name nobody knows yet.)
        let takes_any = std::mem::replace(&mut new.takes_any, true);
        for (name, becomes) in &does.changed {
            for node in self.nodes_of(name, home, new) {
                let noted = effects.changed.entry(node).or_insert(*becomes);
                *noted = (*becomes).max(*noted);
            }
        }
        new.takes_any = takes_any;
        for name in &does.writes_starting {
            let (database, parts) = self.whole(name, &home.0);
            let (schema, start) = match parts.as_slice() {
                [.., schema, start] => (schema.as_str(), start.as_str()),
                [start] => ("", start.as_str()),
                [] => continue,
            };
            if schema.is_empty() && start.is_empty() {
                effects.unknown = true;
                continue;
            }
            // The ones which are there, whose triggers run too, and any other.
            let whole = one_name(&if schema.is_empty() { start.to_owned() } else { format!("{schema}.{start}") });
            let is_one = |(of, table): &&Table| {
                *of == database
                    && if schema.is_empty() { last_of(table).starts_with(start) } else { table.starts_with(&whole) }
            };
            for node in self.names.iter().filter(is_one).filter_map(|table| self.nodes.get(table)) {
                let events = [Event::Insert, Event::Update(Columns::All), Event::Delete];
                effects.writes.extend(events.into_iter().map(|event| (*node, event)));
            }
            effects.starting.insert((database, whole));
        }
        for name in does.calls.iter().chain(&does.maybe_calls) {
            // (`crm.count_again` of a database this graph has nothing of. Elsewhere it is a schema.)
            if self.kind.is_mysql() && name_is_whole(name) {
                self.names_database(&self.whole(name, &home.0).0, new);
            }
            effects.calls.extend(self.routines_named(name, home));
        }
        effects
    }

    /// [`Self::tables_named`], with the one which is named by its whole name whether the graph has it or not.
    fn nodes_of(&self, name: &Name, home: &(String, String), new: &mut New) -> Vec<Node> {
        let table = match self.tables_named(name, home) {
            Named::One(table) => {
                self.names_database(&table.0, new);
                table
            }
            Named::Any(nodes) if nodes.is_empty() && new.takes_any => {
                let (database, parts) = self.whole(name, &home.0);
                self::table(&database, "", parts.last().map_or("", String::as_str))
            }
            Named::Any(nodes) => return nodes,
        };
        if let Some(node) = self.nodes.get(&table) {
            return vec![*node];
        }
        let at = new.tables.iter().position(|known| *known == table).unwrap_or_else(|| {
            new.tables.push(table);
            new.tables.len() - 1
        });
        vec![Node::try_from(self.names.len() + at).unwrap_or(Node::MAX)]
    }

    /// Something of a database is named.
    fn names_database(&self, database: &str, new: &mut New) {
        if !self.databases.contains(database) {
            new.outside.insert(database.to_owned());
        }
    }

    /// The table of a number.
    fn name<'a>(&'a self, node: Node, new: &'a [Table]) -> &'a Table {
        let at = node as usize;
        self.names.get(at).unwrap_or_else(|| &new[at - self.names.len()])
    }

    /// What a write of a table reaches, itself first of all.
    pub(crate) fn follow(&self, table: &Table, events: &[Event]) -> Arc<Reached> {
        let Some(node) = self.nodes.get(table).copied() else {
            // Nothing is known of it : it shows in what shows anything.
            let mut reached = Reached { tables: BTreeSet::from([table.clone()]), ..Reached::default() };
            for view in self.show_anything.get(&table.0).into_iter().flatten() {
                self.is_other(*view, &[], &mut reached.tables, &mut BTreeSet::new());
            }
            return Arc::new(reached);
        };
        if let [event] = events {
            let key = (node, self.as_far_as_it_matters(node, event));
            if let Some(reached) = self.followed.read().get(&key) {
                return Arc::clone(reached);
            }
            let reached = Arc::new(self.walk(vec![Step::Write(node, key.1.clone())], &[]));
            let mut followed = self.followed.write();
            if followed.len() >= MOST_FOLLOWED {
                followed.clear();
            }
            followed.insert(key, Arc::clone(&reached));
            return reached;
        }
        let mut all = Reached::default();
        for event in events {
            let reached = self.follow(table, std::slice::from_ref(event));
            all.extend(&reached);
        }
        Arc::new(all)
    }

    /// Whether a trigger is there for a write of a table : it can run for a statement which changes no row, too.
    pub(crate) fn has_triggers(&self, table: &Table) -> bool {
        self.nodes.get(table).is_some_and(|node| self.node_has_triggers(*node))
    }

    fn node_has_triggers(&self, node: Node) -> bool {
        let mut waiting = vec![node];
        let mut met = BTreeSet::new();
        while let Some(node) = waiting.pop() {
            if self.triggers.contains_key(&node) {
                return true;
            }
            if met.insert(node) {
                waiting.extend(self.through.get(&node).into_iter().flatten());
            }
        }
        false
    }

    /// What a statement somebody wrote reaches, which runs in a database, and what it reads.
    pub(crate) fn follow_text(&self, does: &Does, database: &str) -> Reached {
        let mut new = New { takes_any: true, ..New::default() };
        let database = in_small_letters(database.to_owned());
        let effects = Arc::new(self.effects(does, &(database.clone(), String::new()), &mut new));
        let (reads, reads_unknown) = self.read_by(Arc::clone(&effects), &new.tables);
        let reached = self.walk(vec![Step::Run(database, effects)], &new.tables);
        Reached { outside: new.outside, reads, reads_unknown, ..reached }
    }

    /// Whether a text does nothing to rows when it finds none to write : it writes tables without triggers, and calls no routine
    /// of somebody. (A trigger can run for the statement itself.)
    pub(crate) fn goes_by_rows(&self, does: &Does, database: &str) -> bool {
        let mut new = New { takes_any: true, ..New::default() };
        let effects = self.effects(does, &(in_small_letters(database.to_owned()), String::new()), &mut new);
        !effects.unknown
            && effects.starting.is_empty()
            && effects.calls.is_empty()
            && effects.changed.is_empty()
            && effects.writes.iter().all(|(node, _)| (*node as usize) < self.there && !self.node_has_triggers(*node))
    }

    /// What follows once a connection counted the rows it wrote, which are of these tables : what shows them, and what the
    /// triggers do which run at the end of the transaction. (What the others did is counted.)
    pub(crate) fn counted(&self, tables: &BTreeSet<Table>) -> Reached {
        let mut steps = Vec::new();
        for table in tables {
            let Some(node) = self.nodes.get(table).copied() else { continue };
            let waiting = self.triggers.get(&node).into_iter().flatten().filter(|trigger| trigger.can_wait);
            steps.extend(waiting.map(|trigger| Step::Run(table.0.clone(), Arc::clone(&trigger.effects))));
        }
        let mut reached = self.walk(steps, &[]);
        reached.extend(&self.shown_with(tables));
        reached
    }

    /// What the change of tables and views reaches : themselves, and what shows them.
    pub(crate) fn shown_with(&self, changed: &BTreeSet<Table>) -> Reached {
        let mut reached = Reached::of_tables(changed.clone());
        let mut met = BTreeSet::new();
        for node in changed.iter().filter_map(|table| self.nodes.get(table)) {
            self.is_other(*node, &[], &mut reached.tables, &mut met);
        }
        reached
    }

    /// The tables and views a text reads, and whether it reads others nobody can tell.
    fn read_by(&self, effects: Arc<Effects>, new: &[Table]) -> (BTreeSet<Table>, bool) {
        let mut waiting = vec![effects];
        let (mut tables, mut unknown, mut met) = (BTreeSet::new(), false, BTreeSet::new());
        while let Some(effects) = waiting.pop() {
            tables.extend(effects.reads.iter().map(|node| self.name(*node, new).clone()));
            unknown |= effects.reads_unknown;
            for call in &effects.calls {
                if met.insert(call.clone())
                    && let Some(routine) = self.routines.get(call)
                {
                    match &routine.effects {
                        Some(effects) => waiting.push(Arc::clone(effects)),
                        None => unknown = true,
                    }
                }
            }
        }
        (tables, unknown)
    }

    /// What is done to rows of a table, as far as something of it goes by it. (For MongoDB nothing does : one of them stands for
    /// all.)
    pub(crate) fn told_apart(&self, table: &Table, events: &[Event]) -> Vec<Event> {
        if self.kind == Kind::MongoDb {
            return vec![Event::Insert];
        }
        match self.nodes.get(table) {
            Some(node) => events.iter().map(|event| self.as_far_as_it_matters(*node, event)).collect(),
            None => vec![Event::Insert],
        }
    }

    /// An event as far as something of the table goes by it : of the columns of an update, the ones a foreign key or a trigger
    /// looks at.
    fn as_far_as_it_matters(&self, node: Node, event: &Event) -> Event {
        let Event::Update(Columns::Some(columns)) = event else { return event.clone() };
        let mut looked_at = BTreeSet::new();
        for reference in self.references.get(&node).into_iter().flatten() {
            looked_at.extend(reference.parent_columns.iter());
        }
        for trigger in self.triggers.get(&node).into_iter().flatten() {
            for event in &trigger.on {
                if let Event::Update(Columns::Some(columns)) = event {
                    looked_at.extend(columns.iter());
                }
            }
        }
        Event::Update(Columns::Some(columns.iter().filter(|column| looked_at.contains(column)).cloned().collect()))
    }

    /// The rows of a table are others now : so are the ones of what shows them.
    fn is_other(&self, node: Node, new: &[Table], tables: &mut BTreeSet<Table>, met: &mut BTreeSet<Node>) {
        let mut waiting = vec![node];
        while let Some(node) = waiting.pop() {
            if !met.insert(node) {
                continue;
            }
            let table = self.name(node, new);
            tables.insert(table.clone());
            waiting.extend(self.shown_in.get(&node).into_iter().flatten());
            waiting.extend(self.show_anything.get(&table.0).into_iter().flatten());
        }
    }

    fn walk(&self, mut waiting: Vec<Step>, new: &[Table]) -> Reached {
        let mut reached = Reached::default();
        let (mut met, mut others, mut ran) = (BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
        while let Some(step) = waiting.pop() {
            match step {
                Step::Run(database, effects) => {
                    if effects.unknown {
                        reached.databases.insert(database);
                    }
                    reached.defines |= effects.defines;
                    reached.acts |= effects.acts;
                    for (node, becomes) in &effects.changed {
                        // (One which is there already stays as it is.)
                        if *becomes != Defined::MadeIfMissing || (*node as usize) >= self.there {
                            reached.changed.insert(self.name(*node, new).clone());
                            self.is_other(*node, new, &mut reached.tables, &mut others);
                        }
                    }
                    reached.starting.extend(effects.starting.iter().cloned());
                    waiting.extend(effects.writes.iter().map(|(node, event)| Step::Write(*node, event.clone())));
                    for call in &effects.calls {
                        let Some(routine) = self.routines.get(call).filter(|_| ran.insert(call.clone())) else {
                            continue;
                        };
                        match &routine.effects {
                            Some(effects) => waiting.push(Step::Run(call.database.clone(), Arc::clone(effects))),
                            None => {
                                reached.unread.insert(call.clone());
                                reached.databases.insert(call.database.clone());
                            }
                        }
                    }
                }
                Step::Write(node, event) => {
                    if !met.insert((node, event.clone())) {
                        continue;
                    }
                    self.is_other(node, new, &mut reached.tables, &mut others);
                    waiting.extend(self.with_it(node, &self.with_own_columns(node, &event)));
                    let database = &self.name(node, new).0;
                    for trigger in self.triggers.get(&node).into_iter().flatten() {
                        if trigger.on.iter().any(|on| runs(on, &event)) {
                            waiting.push(Step::Run(database.clone(), Arc::clone(&trigger.effects)));
                        }
                    }
                }
            }
        }
        reached
    }

    /// An event of a table, with the columns its triggers give values before the row is written.
    fn with_own_columns(&self, node: Node, event: &Event) -> Event {
        let Event::Update(Columns::Some(columns)) = event else { return event.clone() };
        let mut all = columns.clone();
        let runs = |trigger: &&Running| trigger.on.iter().any(|on| runs(on, event));
        for trigger in self.triggers.get(&node).into_iter().flatten().filter(runs) {
            let routines = trigger.effects.calls.iter().filter_map(|call| self.routines.get(call)?.effects.as_ref());
            for effects in std::iter::once(&trigger.effects).chain(routines) {
                match &effects.own {
                    // (Nobody knows what it does.)
                    _ if effects.unknown => return Event::Update(Columns::All),
                    Some(Columns::All) => return Event::Update(Columns::All),
                    Some(Columns::Some(own)) => all.extend(own.iter().cloned()),
                    None => {}
                }
            }
        }
        Event::Update(Columns::Some(all))
    }

    /// The writes which are made with a write of a table : the ones of what a view shows, and what the foreign keys do.
    fn with_it(&self, node: Node, event: &Event) -> Vec<Step> {
        let mut writes = Vec::new();
        if *event != Event::Refresh {
            for shown in self.through.get(&node).into_iter().flatten() {
                // (A view can have other names for the columns.)
                let event = if let Event::Update(_) = event { Event::Update(Columns::All) } else { event.clone() };
                writes.push(Step::Write(*shown, event));
            }
        }
        for reference in self.references.get(&node).into_iter().flatten() {
            let Some(child) = self.nodes.get(&reference.child) else { continue };
            let changes = || {
                let columns = &reference.columns;
                Event::Update(if columns.is_empty() { Columns::All } else { Columns::Some(columns.clone()) })
            };
            let done = match event {
                Event::Delete => match reference.on_delete {
                    Action::Nothing => None,
                    Action::Cascade => Some(Event::Delete),
                    Action::Empty => Some(changes()),
                },
                Event::Truncate { cascade: true } => Some(event.clone()),
                Event::Update(columns) if reference.on_update != Action::Nothing => {
                    let is_changed = match columns {
                        Columns::All => true,
                        Columns::Some(columns) => {
                            reference.parent_columns.is_empty() || !columns.is_disjoint(&reference.parent_columns)
                        }
                    };
                    is_changed.then(changes)
                }
                _ => None,
            };
            writes.extend(done.map(|event| Step::Write(*child, event)));
        }
        writes
    }
}

/// What a name of a text stands for.
enum Named {
    /// This table : the name says where it is.
    One(Table),
    /// Any of these.
    Any(Vec<Node>),
}

enum Step {
    Write(Node, Event),
    /// Statements run in a database.
    Run(String, Arc<Effects>),
}

/// Whether a trigger which runs on `on` runs with an event.
fn runs(on: &Event, event: &Event) -> bool {
    match (on, event) {
        (Event::Insert, Event::Insert)
        | (Event::Delete, Event::Delete)
        | (Event::Truncate { .. }, Event::Truncate { .. }) => true,
        (Event::Update(Columns::Some(of)), Event::Update(Columns::Some(columns))) => !of.is_disjoint(columns),
        (Event::Update(_), Event::Update(_)) => true,
        _ => false,
    }
}

/// Whether a name says which database it is of.
fn name_is_whole(name: &Name) -> bool {
    name.0.len() > 1
}

/// The last part of the name of a table.
fn last_of(name: &str) -> &str {
    name.rsplit('.').next().unwrap_or(name)
}

/// The schema of a table. (`public` where its name says none : it is there for the code which asks for it.)
fn schema_of((_, name): &Table) -> &str {
    name.rsplit_once('.').map_or("public", |(schema, _)| schema)
}

impl Reached {
    /// These tables and views are others now.
    pub(crate) fn of_tables(tables: BTreeSet<Table>) -> Self {
        Self { tables, ..Self::default() }
    }

    /// Whether every routine which runs with it was read.
    pub(crate) fn is_followed(&self) -> bool {
        self.unread.is_empty()
    }

    /// Whether nothing is written, and nothing else done.
    pub(crate) fn is_nothing(&self) -> bool {
        self.tables.is_empty() && self.starting.is_empty() && self.databases.is_empty() && !self.defines && !self.acts
    }

    /// Whether it changes rows, or tables, of a database nobody can tell ([`NOWHERE`]).
    pub(crate) fn is_anywhere(&self) -> bool {
        let of_tables = [&self.tables, &self.starting, &self.changed].into_iter().flatten().map(|(of, _)| of);
        of_tables.chain(&self.databases).any(|database| database == NOWHERE)
    }

    /// Whether nobody can tell which tables it writes : they can be any, or any of a schema.
    pub(crate) fn is_untold(&self) -> bool {
        let is_whole = |(_, start): &Table| start.is_empty() || start.ends_with('.');
        !self.databases.is_empty() || self.starting.iter().any(is_whole)
    }

    pub(crate) fn extend(&mut self, other: &Self) {
        self.defines |= other.defines;
        self.acts |= other.acts;
        self.tables.extend(other.tables.iter().cloned());
        self.starting.extend(other.starting.iter().cloned());
        self.databases.extend(other.databases.iter().cloned());
        self.unread.extend(other.unread.iter().cloned());
        self.outside.extend(other.outside.iter().cloned());
        self.changed.extend(other.changed.iter().cloned());
        self.reads.extend(other.reads.iter().cloned());
        self.reads_unknown |= other.reads_unknown;
    }
}

#[cfg(test)]
#[path = "graph_tests.rs"]
mod tests;
