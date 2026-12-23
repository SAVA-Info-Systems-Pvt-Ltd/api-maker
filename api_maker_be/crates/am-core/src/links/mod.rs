//! What a database does by itself with the rows of its tables : a view shows the ones of other tables, a trigger writes them,
//! a foreign key changes or removes them with the rows it refers to. Whoever keeps answers has to know that : a write of one
//! table makes the kept answers of others old ([`crate::cache`]).
//!
//! The catalog of a database says it. It is read in the background ([`Links::of`]), once somebody asks for it, and now and then
//! again when tables are written : no request waits for it. As long as it was not read, nobody knows what a write reaches, and
//! whoever asks takes it for every table. The same for a database whose catalog can not be read.
//!
//! What is changed through API Maker is read again at once ([`changed`]). What somebody changes with a tool of his own is seen
//! with a later reading, and everything which was kept of that database until then is dropped.

mod catalog;
#[cfg(test)]
mod catalog_tests;
pub(crate) mod commands;
mod graph;
#[cfg(test)]
mod keeper_tests;
mod mongo;
mod mysql;
mod postgres;
mod servers;
pub(crate) mod sql;
#[cfg(test)]
mod words_tests;

use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use am_ddl::Kind;
use bson::{Document, doc};
use parking_lot::{Mutex, RwLock};
use tokio::sync::watch;

use graph::{Facts, RoutineId};
pub(crate) use graph::{Graph, NOWHERE, Reached, Table, table};
use servers::{Connects, Instances};
pub(crate) use servers::{Instance, TableOf, Together};

use crate::FastMap;
use crate::app::{App, collection};
use crate::cache::{ONCE_MORE_AFTER, Place};
use crate::error::{Outcome, Thrown};
use crate::instance::written;
use crate::request::{AmData, Common};

/// How long a database may take to say how its tables hang together.
const PATIENCE: Duration = Duration::from_secs(30);
/// How long a request which wrote waits for what is being read for the first time. (It takes some milliseconds, and as long as
/// nobody knows what a write reaches, everything which is kept of the database goes with it : nobody has to wait for more.)
const WAIT: Duration = Duration::from_millis(100);
/// How old what is known may be when a table is written : it is read again behind that write.
const OLD: Duration = Duration::from_secs(60);
/// How much longer than it takes to read everything this process knows it has to be left alone : a server of many tables is not
/// asked all the time.
const PAUSE: u32 = 200;
/// How long after they were read the tables of a database are read again for one nobody knows.
const FOR_A_NEW_ONE: Duration = Duration::from_secs(5);
/// After how long a database which could not be read is asked again.
const RETRY: Duration = Duration::from_secs(60);
/// How long after a change the tables are read again, when nobody asked for them until then : a script changes many, one after
/// the other.
const SOON: Duration = Duration::from_millis(300);
/// How long after it was used what was known of a database is read again after a change without anybody asking.
const IN_USE: Duration = Duration::from_secs(600);
/// How many databases a process knows. (They come from requests.)
const MOST: usize = 10_000;

/// What the key of the event starts with which tells the other servers that the tables of an instance were changed.
const EVENT: &str = "links:";

/// What a graph is of : an instance, and the database where the connections are to one.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Of {
    place: Place,
    database: String,
}

impl Of {
    fn new(place: Place, kind: Kind, database: &str) -> Self {
        Self { place, database: if is_one(kind) { database.to_lowercase() } else { String::new() } }
    }
}

impl Held {
    /// The graph, when it says something of every database somebody asks for.
    fn covers(&self) -> Option<&Arc<Graph>> {
        self.graph.as_ref().filter(|graph| self.wanted.is_subset(&graph.databases))
    }
}

/// What is known of one.
#[derive(Debug, Default)]
struct Held {
    graph: Option<Arc<Graph>>,
    /// What the graph was made of, where connections reach every database of a server : one more is read besides these.
    facts: Arc<Facts>,
    /// The databases somebody asks for, in small letters.
    wanted: BTreeSet<String>,
    /// When all of it was read last, and how long that took.
    read: Option<(Instant, Duration)>,
    failed: Option<Instant>,
    is_being_read: bool,
    /// Told at the end of each reading.
    done: watch::Sender<()>,
    /// Something changed while it was read : it is read again.
    is_old: bool,
    /// Somebody wrote since it was read, and was told what it said ([`Links::look_again`]).
    wrote: bool,
    used: Option<Instant>,
    /// Routines which statements of somebody called : what they do is asked for with the rest.
    called: BTreeSet<RoutineId>,
    /// Functions with the name of one every database has, which statements called while nobody knew whether somebody made one
    /// more of that name ([`Links::calls_somebody`]).
    called_so: BTreeSet<sql::Name>,
    /// What it is read with.
    reach: Option<(Kind, Reach)>,
    /// When it was forgotten last, while it waits for being read again ([`SOON`]).
    forgotten: Option<Instant>,
    /// A table nobody knows which was asked for while something was read ([`Links::meet`]).
    looked_for: Option<Table>,
}

/// What is known of how the tables of the databases of the accounts hang together.
#[derive(Debug)]
pub struct Links {
    /// [`WAIT`], in microseconds.
    wait: AtomicU64,
    /// Counts how often something else became known, or was forgotten.
    version: AtomicU64,
    held: RwLock<FastMap<Of, Arc<Mutex<Held>>>>,
    /// How long it took to read all which is held, in microseconds.
    took: AtomicU64,
    /// What follows from the instances.
    instances: Instances,
    /// Counts the changes of instances and secrets : others can be on the server of an instance after one.
    changes: AtomicU64,
    /// The databases statements went to (`USE two`), by the connection string : the connections stay there, and are used again.
    went: RwLock<FastMap<u64, BTreeSet<String>>>,
    /// What is told once more ([`ONCE_MORE_AFTER`]).
    again: Mutex<FastMap<Place, Again>>,
}

impl Default for Links {
    fn default() -> Self {
        Self {
            // (A computer which is busy with other tests reads slowly, too.)
            wait: AtomicU64::new(micros(if cfg!(test) { Duration::from_secs(10) } else { WAIT })),
            version: AtomicU64::default(),
            held: RwLock::default(),
            took: AtomicU64::default(),
            instances: Instances::default(),
            changes: AtomicU64::default(),
            went: RwLock::default(),
            again: Mutex::default(),
        }
    }
}

/// What of an instance is told once more.
#[derive(Debug)]
struct Again {
    /// When the first and the last change were.
    first: Instant,
    last: Instant,
    /// Everything.
    all: bool,
    /// Everything of these databases.
    databases: BTreeSet<String>,
    /// These tables and views, and what shows them.
    tables: BTreeSet<Table>,
}

impl Again {
    fn since(now: Instant) -> Self {
        Self { first: now, last: now, all: false, databases: BTreeSet::new(), tables: BTreeSet::new() }
    }
}

/// What a database is reached with, for work no request waits for.
#[derive(Debug, Clone)]
struct Reach {
    user: Arc<Document>,
    instance: Arc<Document>,
    database: String,
}

impl Links {
    /// An instance or a secret changed : an instance can be on another server.
    pub(crate) fn forget_servers(&self) {
        self.changes.fetch_add(1, Ordering::AcqRel);
    }

    /// What follows from the instance of a request.
    pub(crate) fn instance(&self, app: &App, am: &AmData) -> Arc<Instance> {
        self.instances.of(app, &am.common, &am.instance)
    }

    /// Where the tables of a request are.
    pub(crate) fn place(&self, app: &App, am: &AmData) -> Place {
        self.instance(app, am).place.clone()
    }

    /// A table of the instance of a request, as the request names it.
    pub(crate) fn table(&self, app: &App, am: &AmData, database: &str, name: &str) -> Arc<TableOf> {
        let instance = self.instance(app, am);
        instance.table(database, name)
    }

    /// The table a request is for.
    pub(crate) fn own_table(&self, app: &App, am: &AmData) -> Arc<TableOf> {
        self.table(app, am, am.common.base_param("dbUser"), am.common.base_param("collection"))
    }

    /// Another number once something else is known than before, or something was forgotten.
    pub(crate) fn version(&self) -> u64 {
        self.version.load(Ordering::Acquire)
    }

    /// A request which wrote waits as long for what is being read for the first time as it does outside tests.
    #[cfg(test)]
    pub(crate) fn wait_as_in_use(&self) {
        self.wait.store(micros(WAIT), Ordering::Relaxed);
    }

    /// Knows nothing any more, as a server which starts. For tests which make tables with a tool of their own.
    #[cfg(test)]
    pub(crate) fn start_anew(&self) {
        self.held.write().clear();
        self.version.fetch_add(1, Ordering::AcqRel);
    }

    /// As if everything had been read too long ago.
    #[cfg(test)]
    pub(crate) fn grow_old(&self) {
        let all = Duration::from_micros(self.took.load(Ordering::Relaxed));
        for known in self.held.read().values() {
            let mut held = known.lock();
            let Some((at, took)) = held.read else { continue };
            let by = OLD.max(took.max(all) * PAUSE) + Duration::from_secs(1);
            held.read = Some((at.checked_sub(by).expect("a computer which runs for longer"), took));
        }
    }

    /// Whether the tables of a database are asked for with the ones of the instance of a request.
    #[cfg(test)]
    pub(crate) fn is_asked_for(&self, app: &App, am: &AmData, database: &str) -> bool {
        let place = self.place(app, am);
        self.held.read().iter().any(|(of, held)| of.place == place && held.lock().wanted.contains(database))
    }

    /// Whether nobody asked for a database.
    #[cfg(test)]
    pub(crate) fn was_never_asked(&self) -> bool {
        self.held.read().is_empty()
    }

    /// Forgets what nothing used for a while. (Once it is asked for again, nobody knows it : [`Self::of`].)
    pub(crate) fn sweep(&self, unused: Duration) {
        let mut took = Duration::ZERO;
        self.held.write().retain(|_, held| {
            let held = held.lock();
            let stays = held.is_being_read || held.used.is_some_and(|used| used.elapsed() < unused);
            took += held.read.filter(|_| stays).map_or(Duration::ZERO, |(_, took)| took);
            stays
        });
        self.took.store(micros(took), Ordering::Relaxed);
    }

    /// Reads again what somebody went by who wrote, once it is old : another tool can have changed the tables before that.
    /// ([`Self::of`] does so with the next write. There can be none for a long time.)
    pub(crate) fn look_again(&self, app: &App) {
        for known in self.held.read().values() {
            let mut held = known.lock();
            if held.wrote && !held.is_being_read && held.read.is_some_and(|read| !self.is_fresh(read)) {
                start(app, known, &mut held);
            }
        }
    }

    /// Whether what was read then is not to be read again yet.
    fn is_fresh(&self, (at, took): (Instant, Duration)) -> bool {
        let all = Duration::from_micros(self.took.load(Ordering::Relaxed));
        at.elapsed() <= OLD.max(took.max(all) * PAUSE)
    }

    /// What is held of the database a request asks for.
    fn held(&self, of: Of) -> Arc<Mutex<Held>> {
        if let Some(known) = self.held.read().get(&of) {
            return Arc::clone(known);
        }
        let mut held = self.held.write();
        if held.len() >= MOST {
            held.clear();
        }
        Arc::clone(held.entry(of).or_default())
    }

    /// How the tables of the database of a request hang together, `database` being the one its tables are in
    /// ([`Self::database`]). `None` when nobody knows (yet) : it is read in the background then, if it can be.
    ///
    /// `also` : other databases of the server whose tables are asked for. `writes` : the request writes, so it matters that
    /// what is known is not old.
    pub(crate) fn of(
        &self,
        app: &App,
        am: &AmData,
        database: &str,
        also: &BTreeSet<String>,
        writes: bool,
    ) -> Option<Arc<Graph>> {
        let kind = Kind::of(am.engine.name())?;
        let known = self.held(Of::new(self.place(app, am), kind, database));
        let mut held = known.lock();
        held.used = Some(Instant::now());
        held.wrote |= writes;
        if !database.is_empty() && !held.wanted.contains(database) {
            held.wanted.insert(database.to_lowercase());
        }
        if !is_one(kind) && !also.is_subset(&held.wanted) {
            held.wanted.extend(also.iter().cloned());
        }
        let graph = held.covers().cloned();
        let is_due = match held.read {
            Some(read) if graph.is_some() => writes && !self.is_fresh(read),
            _ => true,
        };
        if is_due && !held.is_being_read && held.failed.is_none_or(|at| at.elapsed() > RETRY) {
            held.reach = Some((kind, Reach::of(am)));
            start(app, &known, &mut held);
        }
        graph
    }

    /// What is known of a database is read again, unless that was done a moment ago. (Something is kept of it from now on :
    /// until now nobody told of the changes of its tables.)
    pub(crate) fn renew(&self, app: &App, am: &AmData, database: &str, also: &BTreeSet<String>) {
        self.of(app, am, database, also, false);
        let Some(kind) = Kind::of(am.engine.name()) else { return };
        let known = self.held(Of::new(self.place(app, am), kind, database));
        let mut held = known.lock();
        if !held.is_being_read && held.read.is_some_and(|(at, took)| at.elapsed() > SOON.max(took)) {
            held.facts = Arc::default();
            held.reach = Some((kind, Reach::of(am)));
            start(app, &known, &mut held);
        }
    }

    /// [`Self::of`] for a request which wrote : what is being read for the first time is waited for, a moment.
    pub(crate) async fn known(
        &self,
        app: &App,
        am: &AmData,
        database: &str,
        also: &BTreeSet<String>,
    ) -> Option<Arc<Graph>> {
        let until = tokio::time::Instant::now() + Duration::from_micros(self.wait.load(Ordering::Relaxed));
        loop {
            if let Some(graph) = self.of(app, am, database, also, true) {
                return Some(graph);
            }
            let known = self.held(Of::new(self.place(app, am), Kind::of(am.engine.name())?, database));
            let mut done = {
                let held = known.lock();
                // (One which could not be read before is not waited for.)
                if held.failed.is_some() || !held.is_being_read && held.covers().is_none() {
                    return None;
                }
                held.done.subscribe()
            };
            if self.of(app, am, database, also, true).is_none() {
                tokio::time::timeout_at(until, done.changed()).await.ok()?.ok()?;
            }
        }
    }

    /// A table is asked for ([`Self::of`] was, too). When nobody knows it, it is new, or it was made by somebody else than API
    /// Maker : what is known is read again.
    pub(crate) fn meet(&self, app: &App, am: &AmData, of: &TableOf) {
        let Some(kind) = Kind::of(am.engine.name()) else { return };
        let known = self.held(Of::new(of.place.clone(), kind, &of.database));
        let mut held = known.lock();
        // (As long as nothing is known, everything goes with each write.)
        if held.graph.as_ref().is_none_or(|graph| graph.has(&of.table)) {
            return;
        }
        // (One which is not there at all is not looked for with each request.)
        if held.read.is_some_and(|(at, took)| at.elapsed() <= FOR_A_NEW_ONE.max(took * PAUSE)) {
            return;
        }
        if held.is_being_read {
            held.looked_for = Some(of.table.clone());
        } else {
            held.facts = Arc::default();
            held.reach = Some((kind, Reach::of(am)));
            start(app, &known, &mut held);
        }
    }

    /// Forgets how the tables of instances hang together (`is_it`), or the ones of one database where each is known by itself.
    /// What is in use is read again soon : whoever writes next does not have to wait for it.
    fn forget(&self, app: &App, database: Option<&str>, is_it: impl Fn(&Place) -> bool) {
        let database = database.map(str::to_lowercase);
        let is_one = |of: &Of| {
            is_it(&of.place) && (of.database.is_empty() || database.as_ref().is_none_or(|one| *one == of.database))
        };
        for (_, known) in self.held.read().iter().filter(|(of, _)| is_one(of)) {
            let mut held = known.lock();
            (held.graph, held.failed, held.is_old) = (None, None, true);
            self.version.fetch_add(1, Ordering::AcqRel);
            held.facts = Arc::default();
            if held.used.is_none_or(|used| used.elapsed() > IN_USE) || held.reach.is_none() {
                continue;
            }
            if let (Some(app), Ok(runtime)) = (app.me(), tokio::runtime::Handle::try_current())
                && held.forgotten.replace(Instant::now()).is_none()
            {
                runtime.spawn(read_soon(app, Arc::clone(known)));
            }
        }
    }

    /// Another server says that the tables of an instance were changed. Whether `key` says so.
    pub(crate) fn heard(&self, app: &App, key: &str) -> bool {
        let Some(of) = key.strip_prefix(EVENT) else { return false };
        let (instance, database) = of.split_once('\n').unwrap_or((of, ""));
        self.forget(app, Some(database).filter(|name| !name.is_empty()), |place| place.instance() == instance);
        true
    }

    /// The databases a statement somebody wrote can run in, for what it names without one : where its connection is to, first,
    /// and where statements before it went. ([`NOWHERE`] when nobody can tell.)
    pub(crate) async fn homes(&self, app: &App, am: &AmData, asked: &str) -> Vec<String> {
        let nowhere = || NOWHERE.to_owned();
        let Some(kind) = Kind::of(am.engine.name()) else { return vec![nowhere()] };
        if kind == Kind::PostgreSql {
            return vec![self.database(app, am, asked)];
        }
        if kind == Kind::MongoDb && !asked.is_empty() {
            return vec![asked.to_owned()];
        }
        let Some(connects) = self.connects(app, am, kind).await else { return vec![nowhere()] };
        let home = match kind {
            Kind::PostgreSql => Some(connects.database.unwrap_or_else(|| asked.to_owned())),
            // (Without one, a table has to be named with its database.)
            Kind::MySql | Kind::MariaDb => Some(connects.database.unwrap_or_default()),
            Kind::MongoDb => connects.database,
        };
        let mut homes = vec![home.unwrap_or_else(nowhere)];
        for database in self.went.read().get(&connects.number).into_iter().flatten() {
            if !homes[0].eq_ignore_ascii_case(database) {
                homes.push(database.clone());
            }
        }
        homes
    }

    /// Statements went to these databases.
    pub(crate) async fn go(&self, app: &App, am: &AmData, databases: &BTreeSet<String>) {
        let Some(kind) = Kind::of(am.engine.name()) else { return };
        if let Some(connects) = self.connects(app, am, kind).await {
            let mut went = self.went.write();
            if went.len() >= MOST {
                went.clear();
            }
            went.entry(connects.number).or_default().extend(databases.iter().cloned());
        }
    }

    /// What the connections of a request are made with. `None` when nobody knows that.
    async fn connects(&self, app: &App, am: &AmData, kind: Kind) -> Option<Connects> {
        let instance = self.instance(app, am);
        if let Some(known) = instance.connects.get() {
            return Some(known.clone());
        }
        let named = crate::engine::connection_string(app, am).await.ok()?;
        let database = match kind {
            Kind::MongoDb => crate::engine::mongo::database_named_by(&named).await,
            Kind::PostgreSql => crate::engine::postgres::database_named_by(&named),
            Kind::MySql | Kind::MariaDb => crate::engine::mysql::database_named_by(&named),
        };
        let connects = Connects { number: hash_of(&named), database };
        Some(instance.connects.get_or_init(|| connects).clone())
    }

    /// What a statement somebody wrote reaches which runs in one of `homes` ([`Self::homes`]), and what it reads. `None` when
    /// nobody knows how the tables hang together, or what it calls. `named` : it ran, and what is read for the first time is
    /// waited for, together with these databases. (One which is run next waits for nothing.)
    ///
    /// With the graph which says so. (For a command of MongoDB which names other databases there are more of them.)
    pub(crate) async fn followed(
        &self,
        app: &App,
        am: &AmData,
        homes: &[String],
        does: &sql::Does,
        named: Option<&BTreeSet<String>>,
    ) -> Option<(Reached, Arc<Graph>)> {
        /// How often databases can come which a routine of the one before names.
        const ROUNDS: usize = 4;
        let kind = Kind::of(am.engine.name())?;
        let (home, mut also) = asked_for(homes, named);
        for _ in 0..ROUNDS {
            let mut graph = self.asked(app, am, &home, &also, named.is_some()).await?;
            let follow = |graph: &Graph| {
                let mut reached = Reached::default();
                homes.iter().for_each(|home| reached.extend(&graph.follow_text(does, home)));
                reached
            };
            let mut reached = follow(&graph);
            if !reached.is_followed() {
                graph = self.with_routines_of(app, am, &home, &graph, &reached).await?;
                reached = follow(&graph);
            }
            let is_new = |database: &&String| {
                !also.contains(*database) && *database != NOWHERE && !catalog::is_of_the_server(kind, database)
            };
            let outside: BTreeSet<String> = reached.outside.iter().filter(is_new).cloned().collect();
            if named.is_none() {
                // (Tables of another database are noted by their names. What a routine of one does nobody knows.)
                let is_known = outside.is_empty() || does.calls.is_empty();
                return is_known.then_some((reached, graph));
            }
            if outside.is_empty() {
                return Some((reached, graph));
            }
            if is_one(kind) {
                // (A command of MongoDB can name collections of other databases. What hangs together with these is known there.)
                for database in outside.iter().filter(|_| kind == Kind::MongoDb) {
                    let other = self.asked(app, am, database, &also, true).await?;
                    reached.extend(&other.follow_text(does, &homes[0]));
                }
                return Some((reached, graph));
            }
            also.to_mut().extend(outside);
        }
        None
    }

    /// The graph [`Self::followed`] begins with, for a statement which ran in one of `homes` : as long as it is the one which
    /// said what the statement reaches, it says the same. (Nobody waits for it here.)
    pub(crate) fn now(&self, app: &App, am: &AmData, homes: &[String], named: &BTreeSet<String>) -> Option<Arc<Graph>> {
        // (Nearly every statement runs in one database, whose tables are asked for already.)
        if let [home] = homes
            && named.contains(home)
        {
            return self.of(app, am, home, named, true);
        }
        let (home, also) = asked_for(homes, Some(named));
        self.of(app, am, &home, &also, true)
    }

    async fn asked(
        &self,
        app: &App,
        am: &AmData,
        database: &str,
        also: &BTreeSet<String>,
        waits: bool,
    ) -> Option<Arc<Graph>> {
        if waits { self.known(app, am, database, also).await } else { self.of(app, am, database, also, false) }
    }

    /// Whether a statement which ran in one of `homes` calls a function somebody made with the name of one every database has
    /// ([`sql::Does::maybe_calls`]). It asks nobody, and waits for nothing : while what is there is not known, it is taken for the
    /// one of the database. When it was another one, everything goes once that is known ([`read`]).
    pub(crate) fn calls_somebody(&self, app: &App, am: &AmData, homes: &[String], does: &sql::Does) -> bool {
        let Some(kind) = Kind::of(am.engine.name()).filter(|_| !does.maybe_calls.is_empty()) else { return false };
        let place = self.place(app, am);
        homes.iter().any(|home| {
            // (Whoever keeps something of a database asks for it at the same time : he can come later than this. One nobody asks
            // for is forgotten with the next sweep.)
            let known = self.held(Of::new(place.clone(), kind, home));
            let mut held = known.lock();
            match held.covers() {
                Some(graph) => graph.has_routine_named(&does.maybe_calls, home),
                None => {
                    held.called_so.extend(does.maybe_calls.iter().cloned());
                    false
                }
            }
        })
    }

    /// A graph with what routines do whose texts were not read yet ([`Reached::unread`]) : a statement somebody wrote calls
    /// them. They are asked for with everything else from now on.
    async fn with_routines_of(
        &self,
        app: &App,
        am: &AmData,
        database: &str,
        graph: &Arc<Graph>,
        reached: &Reached,
    ) -> Option<Arc<Graph>> {
        let kind = Kind::of(am.engine.name())?;
        let mut larger = graph.with(&std::collections::BTreeMap::new());
        let mut unread = reached.unread.clone();
        let mut read = std::collections::BTreeMap::new();
        let asked = catalog::Asked { app, am };
        while !unread.is_empty() {
            let mut texts = catalog::texts_of(&asked, kind, &unread).await.ok()?;
            for routine in unread {
                texts.entry(routine).or_default();
            }
            larger = larger.with(&texts);
            unread = larger.called_by(texts.keys());
            read.extend(texts);
        }
        let larger = Arc::new(larger);
        let known = self.held(Of::new(self.place(app, am), kind, database));
        let mut held = known.lock();
        held.called.extend(read.keys().cloned());
        if held.graph.as_ref().is_some_and(|now| Arc::ptr_eq(now, graph)) {
            held.graph = Some(Arc::clone(&larger));
            if !is_one(kind) {
                Arc::make_mut(&mut held.facts).texts.extend(read);
            }
        }
        Some(larger)
    }

    /// The database the tables of a request are in which asks for `asked` : a connection string of PostgreSQL can name another
    /// one, and that one is it for every request.
    pub(crate) fn database(&self, app: &App, am: &AmData, asked: &str) -> String {
        self.instance(app, am).server.database(asked).to_owned()
    }

    /// [`Self::database`] of an instance of an account, for whoever sends nothing to it : no driver is loaded for that.
    pub(crate) fn database_of(&self, app: &App, common: &Common, instance: &Arc<Document>, asked: &str) -> String {
        self.instances.of(app, common, instance).server.database(asked).to_owned()
    }

    /// The instances of the account which are on the server of the one of a request, this one first.
    pub(crate) async fn together(&self, app: &App, am: &AmData) -> Together {
        // (Counted before the instances are read : one which changes meanwhile is looked for again.)
        let changes = self.changes.load(Ordering::Acquire);
        if let Some(together) = self.known_together(app, am) {
            return together;
        }
        let of = self.instance(app, am);
        let own = (am.instance.get_str("name").unwrap_or_default().to_owned(), self.place(app, am));
        let mut together = vec![own.clone()];
        let Some(user) = am.common.user_id() else { return Arc::from(together) };
        let instances = app.find(collection::INSTANCES, doc! { "user": user }).await;
        let is_whole = instances.is_ok();
        for instance in instances.iter().flat_map(|instances| instances.iter()) {
            let name = instance.get_str("name").unwrap_or_default();
            if name == own.0 || name.is_empty() {
                continue;
            }
            let reached = crate::sites::instances::reach(app, &am.common.user, Arc::clone(instance), "", "").await;
            let there = reached.ok().map(|(there, _)| self.instance(app, &there));
            if let Some(there) = there.filter(|there| there.server.is(&of.server)) {
                together.push((name.to_owned(), there.place.clone()));
            }
        }
        let together: Together = Arc::from(together);
        if is_whole {
            *of.together.lock() = Some((changes, Arc::clone(&together)));
        }
        together
    }

    /// [`Self::together`], when that is known : nobody waits for it.
    pub(crate) fn known_together(&self, app: &App, am: &AmData) -> Option<Together> {
        let changes = self.changes.load(Ordering::Acquire);
        let of = self.instance(app, am);
        let known = of.together.lock();
        known.as_ref().filter(|(then, _)| *then == changes).map(|(_, together)| Arc::clone(together))
    }
}

impl Reach {
    /// What the database of a request is reached with.
    fn of(am: &AmData) -> Self {
        Self {
            user: Arc::clone(&am.common.user),
            instance: Arc::clone(&am.instance),
            database: am.common.base_param("dbUser").to_owned(),
        }
    }
}

/// Reads the catalog in the background, with what is needed to reach it.
fn start(app: &App, known: &Arc<Mutex<Held>>, held: &mut Held) {
    let (Some(app), Ok(runtime)) = (app.me(), tokio::runtime::Handle::try_current()) else { return };
    let Some((kind, reach)) = held.reach.clone() else { return };
    held.is_being_read = true;
    let known = Arc::clone(known);
    runtime.spawn(async move {
        // (Whatever happens, it can be read again.)
        struct Reading(Arc<Mutex<Held>>);
        impl Drop for Reading {
            fn drop(&mut self) {
                let mut held = self.0.lock();
                held.is_being_read = false;
                held.done.send_replace(());
            }
        }
        let reading = Reading(Arc::clone(&known));
        while read(&app, &reach, kind, &known).await {}
        drop(reading);
    });
}

/// Reads again what was forgotten, once nothing changed for a moment, unless somebody asked for it meanwhile.
async fn read_soon(app: Arc<App>, known: Arc<Mutex<Held>>) {
    loop {
        tokio::time::sleep(SOON).await;
        let mut held = known.lock();
        if held.forgotten.is_some_and(|at| at.elapsed() < SOON) {
            continue;
        }
        held.forgotten = None;
        if held.graph.is_none() && !held.is_being_read {
            start(&app, &known, &mut held);
        }
        return;
    }
}

/// (Two texts which are taken for one : a statement is followed in one database more.)
fn hash_of(text: &str) -> u64 {
    use std::hash::BuildHasher;
    foldhash::fast::FixedState::default().hash_one(text)
}

fn micros(time: Duration) -> u64 {
    u64::try_from(time.as_micros()).unwrap_or(u64::MAX)
}

/// The database a statement is followed in which ran in one of `homes`, and every one which is asked for with it, in small
/// letters.
fn asked_for<'a>(
    homes: &[String],
    named: Option<&'a BTreeSet<String>>,
) -> (String, std::borrow::Cow<'a, BTreeSet<String>>) {
    use std::borrow::Cow;
    let homes: Vec<String> = homes.iter().map(|home| home.to_lowercase()).filter(|home| home != NOWHERE).collect();
    let also = match named {
        Some(named) if homes.iter().all(|home| named.contains(home)) => Cow::Borrowed(named),
        _ => Cow::Owned(named.into_iter().flatten().chain(&homes).cloned().collect()),
    };
    (homes.into_iter().next().unwrap_or_default(), also)
}

/// Whether a connection reaches one database of its server.
fn is_one(kind: Kind) -> bool {
    matches!(kind, Kind::PostgreSql | Kind::MongoDb)
}

/// Reads a catalog. Whether it is to be read once more : something changed meanwhile, or somebody asked for more.
async fn read(app: &Arc<App>, reach: &Reach, kind: Kind, known: &Mutex<Held>) -> bool {
    let (wanted, mut facts) = {
        let mut held = known.lock();
        held.is_old = false;
        // A database nobody asked for before is read besides the ones which were read not long ago.
        let is_more = held.graph.is_some() && held.read.is_some_and(|read| app.links.is_fresh(read));
        held.wrote &= is_more;
        let mut facts = if is_more { (*held.facts).clone() } else { Facts::default() };
        facts.called.extend(held.called.iter().cloned());
        (held.wanted.clone(), facts)
    };
    let is_whole = facts.databases.is_empty();
    let began = Instant::now();
    let found = tokio::time::timeout(PATIENCE, graph_of(app, reach, kind, &wanted, std::mem::take(&mut facts))).await;
    let took = began.elapsed();
    let before = known.lock().graph.clone();
    let mut facts = Arc::new(facts);
    let found = match found {
        Ok(Ok((graph, made_of))) => {
            if !is_one(kind) {
                facts = Arc::new(made_of);
            }
            // (What is as it was stays : whatever was worked out with it is still right.)
            let same = before.as_ref().filter(|before| before.is_as(&graph)).cloned();
            Some(same.unwrap_or_else(|| Arc::new(graph)))
        }
        failed => {
            let error = failed.map_or_else(
                |_| "it took too long".to_owned(),
                |failed| failed.err().map(|thrown| format!("{thrown:?}")).unwrap_or_default(),
            );
            let instance = reach.instance.get_str("name").unwrap_or_default();
            tracing::warn!(
                instance,
                database = reach.database,
                error,
                "it is not known which tables hang together : with each write, every kept answer of the database is dropped"
            );
            None
        }
    };
    let is_other = {
        let mut held = known.lock();
        if held.is_old {
            // What was read can be of before the change.
            return true;
        }
        let Some(graph) = found else {
            held.failed = Some(Instant::now());
            return false;
        };
        // (Until a database was read which somebody asks for, whoever wrote took what it reaches for everything.)
        let is_other =
            is_whole && before.is_some_and(|before| !Arc::ptr_eq(&before, &graph) && !before.links_as(&graph));
        // (What was called meanwhile can have been something somebody made.)
        let called_so = std::mem::take(&mut held.called_so);
        let is_other = is_other || graph.databases.iter().any(|database| graph.has_routine_named(&called_so, database));
        (held.graph, held.facts, held.failed) = (Some(graph), facts, None);
        app.links.version.fetch_add(1, Ordering::AcqRel);
        if is_whole {
            let before = held.read.replace((Instant::now(), took)).map_or(Duration::ZERO, |(_, took)| took);
            app.links.took.fetch_add(micros(took), Ordering::Relaxed);
            app.links.took.fetch_sub(micros(before), Ordering::Relaxed);
        }
        held.done.send_replace(());
        is_other
    };
    if is_other && let Ok((am, _)) = reached(app, reach).await {
        // Somebody changed the tables : a write since then can have reached more than was told.
        let database = is_one(kind).then(|| app.links.database(app, &am, &reach.database));
        written::tell_everything(app, &am, database.as_deref()).await;
    }
    let mut held = known.lock();
    let looked_for = held.looked_for.take().filter(|_| !is_whole);
    if looked_for.is_some_and(|table| held.graph.as_ref().is_some_and(|graph| !graph.has(&table))) {
        // (One database more was read. The table can be in one of the others.)
        held.facts = Arc::default();
        return true;
    }
    held.is_old || held.covers().is_none()
}

/// A request for a database, as its instance is now : whoever asked for the database can have known the one of before a change.
async fn reached(app: &App, reach: &Reach) -> Outcome<(AmData, Arc<dyn crate::engine::Engine>)> {
    let named = doc! { "name": reach.instance.get("name"), "user": reach.user.get("_id") };
    let now = app.find_one(collection::INSTANCES, named).await.ok().flatten();
    let instance = now.unwrap_or_else(|| Arc::clone(&reach.instance));
    crate::sites::instances::reach(app, &reach.user, instance, &reach.database, "").await
}

/// How the tables of `databases` hang together, some of which are read already.
async fn graph_of(
    app: &App,
    reach: &Reach,
    kind: Kind,
    databases: &BTreeSet<String>,
    read: Facts,
) -> Outcome<(Graph, Facts)> {
    let (am, _) = reached(app, reach).await?;
    // (Where one database is known by itself and where all of them are together, they are held under other names.)
    let Some(now) = Kind::of(am.engine.name()).filter(|now| is_one(*now) == is_one(kind)) else {
        return Err(Thrown::exception(format!("it is a database of kind '{}' now", am.engine.name())));
    };
    catalog::read(&catalog::Asked { app, am: &am }, now, databases, read).await
}

/// The tables of the instance of a request were changed through API Maker, or what they hang together by (of `database`, or
/// nobody knows of which one) : what is known of them is read again, on every server, and every answer which was kept of them is
/// dropped.
pub(crate) async fn changed(app: &App, am: &AmData, database: Option<&str>) {
    let keeps = written::keeps_anything(app, am).await;
    forgotten(app, am, database, keeps).await;
    if keeps {
        written::tell_everything(app, am, database).await;
        again(app, am, |again| match database {
            Some(database) => drop(again.databases.insert(database.to_owned())),
            None => again.all = true,
        });
    }
}

/// A statement made, changed or removed these tables and views. (What was kept of their rows was told already.)
pub(crate) async fn tables_changed(app: &App, am: &AmData, tables: &BTreeSet<Table>) {
    let databases: BTreeSet<&String> = tables.iter().map(|(database, _)| database).collect();
    for database in databases {
        forgotten(app, am, Some(database), true).await;
    }
    again(app, am, |again| again.tables.extend(tables.iter().cloned()));
}

/// What is known of the tables of the instance of a request (of a database of it) is forgotten : by this server, and by the
/// others when something is kept of them.
async fn forgotten(app: &App, am: &AmData, database: Option<&str>, tells_others: bool) {
    let database = database.filter(|_| Kind::of(am.engine.name()).is_some_and(is_one));
    let together = app.links.together(app, am).await;
    let is_changed = |place: &Place| together.iter().any(|(_, changed)| changed.instance() == place.instance());
    app.links.forget(app, database, is_changed);
    for (_, place) in together.iter().filter(|_| tells_others) {
        let of = database.map(|database| format!("\n{database}")).unwrap_or_default();
        app.events.db_tokens_of_table_dropped(&format!("{EVENT}{}{of}", place.instance())).await;
    }
}

/// Notes what is told once more in a while : a server which had not heard of the change yet can have kept an answer, or
/// followed a write as things were before.
fn again(app: &App, am: &AmData, note: impl FnOnce(&mut Again)) {
    let (Some(app), Ok(runtime)) = (app.me(), tokio::runtime::Handle::try_current()) else { return };
    let place = app.links.place(&app, am);
    let now = Instant::now();
    {
        let mut waiting = app.links.again.lock();
        let is_waiting = waiting.contains_key(&place);
        let again = waiting.entry(place.clone()).or_insert_with(|| Again::since(now));
        again.last = now;
        note(again);
        if is_waiting {
            return;
        }
    }
    let reach = Reach::of(am);
    runtime.spawn(async move {
        let mut due = now + ONCE_MORE_AFTER;
        while let Some(left) = due.checked_duration_since(Instant::now()) {
            tokio::time::sleep(left).await;
            // (What changes all the time is told in between.)
            let again = app.links.again.lock();
            due = again
                .get(&place)
                .map_or(due, |again| (again.last + ONCE_MORE_AFTER).min(again.first + 3 * ONCE_MORE_AFTER));
        }
        let what = app.links.again.lock().remove(&place);
        let (Some(what), Ok((am, _))) = (what, reached(&app, &reach).await) else { return };
        if what.all {
            return written::tell_everything(&app, &am, None).await;
        }
        for database in &what.databases {
            written::tell_everything(&app, &am, Some(database)).await;
        }
        if !what.tables.is_empty() {
            written::tell_of_changed(&app, &am, &what.tables).await;
        }
    });
}

/// Indexes of a database were made or removed : what was kept of what its tables are made of is dropped.
pub(crate) async fn indexes_changed(app: &App, am: &AmData, database: &str) {
    written::tell_of_made(app, am, database).await;
}
