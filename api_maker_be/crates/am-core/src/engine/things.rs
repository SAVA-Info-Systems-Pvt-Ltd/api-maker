//! What the statements somebody wrote left on a connection and is there on no other one : tables of the session (`CREATE TEMP
//! TABLE`), its locks, the statements it was told to prepare, its cursors, a context nobody can carry to another one.
//!
//! A pool lends a connection for one statement. Whoever got one next would find what somebody else left there : their table
//! hides the one with the same name, a second `PREPARE` of a name fails, and a lock nobody gives back keeps everybody else out.
//! And whoever left it would look for it on another connection. So such a connection waits apart from the others of its pool
//! ([`Kept`]) :
//!
//! - The next statements of the same request run on it. One which needs what is there waits until no other one runs on it.
//! - A statement of anybody else runs on another connection. When the pool can have no more of them, it runs on one where
//!   nothing is in its way, and else waits for a while until a request is over.
//! - Once the request is over, what it left is taken off the connection ([`Lends::cleans`]), which is there for anybody then.
//! - All the people who use an application can be one outside caller here, and nobody hears when they are done : what they left
//!   stays for their next statements for a while, or until others need the connection.
//!
//! As long as nobody leaves anything, this costs a statement one look at a flag.

use std::borrow::Cow;
use std::cell::{LazyCell, OnceCell};
use std::collections::BTreeSet;
use std::hash::Hash;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use am_ddl::Kind;
use bson::Bson;
use parking_lot::Mutex;
use tokio::runtime::Handle;
use tokio::sync::{Notify, Semaphore, SemaphorePermit};

use super::Used;
use super::held::{self, Who};
use super::places::Away;
use crate::error::{Outcome, Thrown};
use crate::links::sql::{Token, tokens};
use crate::request::Sender;
use crate::rows::{self, Bunches};

/// How long a statement waits at the most for a connection where nothing of others is in its way. (It gets a new one then, one
/// more than the pool has.)
const WAITS: Duration = Duration::from_secs(5);
/// How long one waits for the connection which has what it needs, while another statement runs there.
const WAITS_FOR_ITS_OWN: Duration = Duration::from_secs(60);
/// How often it is looked again meanwhile, should nobody say that anything changed.
const LOOKS: Duration = Duration::from_millis(20);
/// How long what a request left waits for its next statement, where nobody hears when the request is over.
const LINGERS: Duration = Duration::from_secs(60);

/// Tables (views, functions, types) of the session. One of them hides a table of the database with the same name.
pub(super) const TABLES: u8 = 1;
/// Locks which are held until somebody gives them back.
pub(super) const LOCKS: u8 = 1 << 1;
/// Statements which are prepared by a name.
pub(super) const STATEMENTS: u8 = 1 << 2;
/// Cursors which stay open.
pub(super) const CURSORS: u8 = 1 << 3;
/// What the answer to any statement can hang on, and no text says so : the context of the session.
pub(super) const CONTEXT: u8 = 1 << 4;
/// Whatever does nothing to the statements of others, and goes with the rest.
pub(super) const OTHERS: u8 = 1 << 5;
/// Any of these.
pub(super) const ANYTHING: u8 = TABLES | LOCKS | STATEMENTS | CURSORS | CONTEXT | OTHERS;

/// Things on a connection.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Things {
    /// [`TABLES`], [`LOCKS`]…
    pub(super) kinds: u8,
    /// The names of the tables, in small letters.
    pub(super) names: BTreeSet<String>,
    /// There can be tables whose names nobody knows.
    pub(super) has_unknown: bool,
}

impl Things {
    pub(super) fn is_nothing(&self) -> bool {
        self.kinds == 0
    }

    pub(super) fn add(&mut self, others: &Self) {
        self.kinds |= others.kinds;
        self.names.extend(others.names.iter().cloned());
        self.has_unknown |= others.has_unknown;
    }
}

/// What a text does with the things of its connection.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Does {
    /// What it makes.
    pub(super) makes: Things,
    /// What of it is still there after the text, when nothing failed in it.
    pub(super) leaves: Things,
}

impl Does {
    /// It leaves things of these kinds, and more is not known of them.
    pub(super) fn some(kinds: u8) -> Self {
        let things = Things { kinds, names: BTreeSet::new(), has_unknown: kinds & TABLES != 0 };
        Self { makes: things.clone(), leaves: things }
    }

    pub(super) fn add(&mut self, others: &Self) {
        self.makes.add(&others.makes);
        self.leaves.add(&others.leaves);
    }
}

/// What a text makes, as it is gone through, and takes off again.
#[derive(Debug, Default)]
pub(super) struct Book {
    makes: Things,
    /// The things which are there, by their kind and what they are called.
    open: BTreeSet<(u8, String)>,
}

impl Book {
    /// A thing of a kind, by its name in small letters.
    pub(super) fn makes(&mut self, kind: u8, name: &str) {
        self.makes.kinds |= kind;
        if kind == TABLES {
            self.makes.names.insert(name.to_owned());
        }
        self.open.insert((kind, name.to_owned()));
    }

    /// Tables whose names nobody knows.
    pub(super) fn makes_some_tables(&mut self) {
        self.makes.kinds |= TABLES;
        self.makes.has_unknown = true;
    }

    pub(super) fn takes_off(&mut self, kind: u8, name: &str) {
        self.open.remove(&(kind, name.to_owned()));
    }

    pub(super) fn takes_all_off(&mut self, kinds: u8) {
        self.open.retain(|(kind, _)| kind & kinds == 0);
    }

    /// `None` : it makes nothing.
    pub(super) fn does(self) -> Option<Does> {
        if self.makes.is_nothing() {
            return None;
        }
        let mut leaves = Things { has_unknown: self.makes.has_unknown, ..Things::default() };
        leaves.kinds = if leaves.has_unknown { TABLES } else { 0 };
        for (kind, name) in self.open {
            leaves.kinds |= kind;
            if kind == TABLES {
                leaves.names.insert(name);
            }
        }
        Some(Does { makes: self.makes, leaves })
    }
}

/// A text somebody wrote.
#[derive(Debug, Clone, Copy)]
pub(super) struct Written<'a> {
    pub(super) text: &'a str,
    /// `None` : it makes nothing which could stay.
    pub(super) does: Option<&'a Does>,
    /// The kinds of things which what it calls needs, and which were left before it. (Its own words say what else it needs.)
    pub(super) needs: u8,
}

/// What such a text needs, and what is in its way.
struct Asks<'a> {
    kind: Kind,
    written: Written<'a>,
    /// The kinds of things it needs which were left before.
    needs: u8,
    /// Every name in it, in small letters : once something is there which has a name.
    names: OnceCell<BTreeSet<Cow<'a, str>>>,
}

impl<'a> Asks<'a> {
    fn of<P: Lends>(written: Written<'a>) -> Self {
        let needs = P::needed_by(written.text) | written.needs;
        Self { kind: P::KIND, written, needs, names: OnceCell::new() }
    }

    fn names(&self) -> &BTreeSet<Cow<'a, str>> {
        self.names.get_or_init(|| {
            let named = tokens(self.kind, self.written.text).into_iter().filter_map(|token| match token {
                Token::Word(name, _) => Some(name.to_lowercase().into()),
                Token::Name { name, .. } => Some(name.to_lowercase().into()),
                _ => None,
            });
            named.collect()
        })
    }

    fn makes(&self) -> u8 {
        self.written.does.map_or(0, |does| does.makes.kinds)
    }

    /// Whether it names one of these tables. (One it makes itself is no other one.)
    fn names_one_of(&self, things: &Things, with_its_own: bool) -> bool {
        let makes = self.written.does.filter(|_| !with_its_own).map(|does| &does.makes.names);
        let is_its_own = |name: &str| makes.is_some_and(|names| names.contains(name));
        !things.names.is_empty() && self.names().iter().any(|name| things.names.contains(&**name) && !is_its_own(name))
    }
}

/// A pool on whose connections somebody can leave something.
pub(super) trait Lends: Sized + Send + Sync + 'static {
    /// One connection.
    type Connection: Send + 'static;
    /// The kind of database.
    const KIND: Kind;

    /// The connections which have something of somebody on them, of this pool and of the ones it was made anew after.
    fn kept(&self) -> &Arc<Kept<Self>>;

    /// The places for the statements which run at the same time.
    fn permits(&self) -> &Semaphore;

    /// A connection which waits and which nobody has anything on.
    fn takes_idle(&self) -> Option<Self::Connection>;

    /// Whether a connection which waited can take a statement. (The server can have closed it meanwhile.)
    fn is_usable(_connection: &Self::Connection) -> bool {
        true
    }

    /// What is on a connection.
    fn carried(connection: &mut Self::Connection) -> &mut Carried;

    /// The kinds of things a text needs which were left before it : a lock it gives back, a cursor it reads.
    fn needed_by(text: &str) -> u8;

    /// Takes what a connection carries off it while nobody waits for it, and gives it to the pool, which can lend it to anybody
    /// then. One on which that fails is closed. `runtime` : where the connection was used.
    fn cleans(self: Arc<Self>, connection: Self::Connection, runtime: Option<Handle>, done: Cleaned<Self>);

    /// Closes a connection.
    fn closes(connection: Self::Connection);
}

/// Somebody who left something.
#[derive(Debug)]
struct Owner {
    who: Who,
    /// What they left, for each connection something of it is on. (Statements which ran at the same time can have left it on more
    /// than one.)
    left: Mutex<Vec<(usize, Things)>>,
    /// The number of the next one of these connections.
    next: AtomicUsize,
    /// Nothing of the request runs any more.
    is_over: AtomicBool,
    /// Nobody can say whether more of the request comes ([`Kept::can_be_over`]).
    can_be_over: AtomicBool,
    /// When a statement ran last which left something, or needed it.
    used: Used,
    /// A statement waits for what they left, while another one runs there.
    is_wanted: AtomicBool,
    wanted: Notify,
    /// What they read is not what others read, once a table of theirs can hide another one.
    is_away: OnceLock<Away>,
}

impl Owner {
    fn new(who: Who) -> Self {
        Self {
            who,
            left: Mutex::default(),
            next: AtomicUsize::new(0),
            is_over: AtomicBool::new(false),
            can_be_over: AtomicBool::new(false),
            used: Used::now_used(),
            is_wanted: AtomicBool::new(false),
            wanted: Notify::new(),
            is_away: OnceLock::new(),
        }
    }

    fn is_used(&self) {
        self.used.now();
        self.can_be_over.store(false, Ordering::Relaxed);
    }

    /// Whether what they left can go when others need the connection : more of theirs may never come.
    fn gives_way(&self) -> bool {
        matches!(self.who, Who::Caller(_)) || self.can_be_over.load(Ordering::Relaxed)
    }

    /// Whether a statement of theirs needs any of what they left. `asks` : of one somebody wrote.
    fn is_needed_by(&self, asks: Option<&Asks<'_>>) -> bool {
        self.left.lock().iter().any(|(_, things)| self.needs(things, asks))
    }

    /// Whether a statement of theirs needs these things.
    fn needs(&self, things: &Things, asks: Option<&Asks<'_>>) -> bool {
        let is_request = matches!(self.who, Who::Request(_));
        // (An outside caller can be many people : one of them does not wait for what another one of them left, unless the text
        // says that it needs it.)
        if is_request && things.kinds & CONTEXT != 0 {
            return true;
        }
        let Some(asks) = asks else { return false };
        let needs = if is_request { asks.needs | asks.makes() & LOCKS } else { asks.needs & !asks.makes() };
        things.kinds & needs & !TABLES != 0 || is_request && things.has_unknown || asks.names_one_of(things, false)
    }
}

/// Something of somebody is on a connection, as long as this is there.
#[derive(Debug)]
struct Owned {
    owner: Arc<Owner>,
    /// The number of the connection among the ones of its owner.
    at: usize,
}

impl Owned {
    fn by(owner: &Arc<Owner>) -> Self {
        let at = owner.next.fetch_add(1, Ordering::Relaxed);
        owner.left.lock().push((at, Things::default()));
        held::one_more();
        Self { owner: Arc::clone(owner), at }
    }

    /// Looks at what is here.
    fn things<T>(&self, look: impl FnOnce(&mut Things) -> T) -> Option<T> {
        self.owner.left.lock().iter_mut().find(|(at, _)| *at == self.at).map(|(_, things)| look(things))
    }

    /// Whether what is here can go when others need the connection.
    fn gives_way(&self) -> bool {
        self.owner.gives_way()
    }

    /// Whether a statement of its owner needs what is here.
    fn is_needed_by(&self, asks: Option<&Asks<'_>>) -> bool {
        self.things(|things| self.owner.needs(things, asks)).unwrap_or(false)
    }

    /// Whether what is here is in the way of a statement of somebody else.
    fn is_in_the_way_of(&self, asks: Option<&Asks<'_>>) -> bool {
        let is_in_the_way = |things: &mut Things| {
            things.kinds & CONTEXT != 0
                || asks.is_some_and(|asks| {
                    // (What it makes itself would be on a connection with the things of others.)
                    asks.written.does.is_some()
                        || things.kinds & asks.needs & !TABLES != 0
                        || things.has_unknown
                        || asks.names_one_of(things, true)
                })
        };
        self.things(is_in_the_way).unwrap_or(false)
    }
}

impl Drop for Owned {
    fn drop(&mut self) {
        self.owner.left.lock().retain(|(at, _)| *at != self.at);
        held::fewer(1);
    }
}

/// What is on a connection, and whose it is.
#[derive(Debug, Default)]
pub(super) struct Carried {
    /// The kinds of all which was left, also of what nobody asks for any more.
    kinds: u8,
    owners: Vec<Owned>,
}

impl Carried {
    pub(super) fn is_nothing(&self) -> bool {
        self.kinds == 0
    }

    pub(super) fn kinds(&self) -> u8 {
        self.kinds
    }

    /// The way to hear that a statement of `sender` waits for this connection. `None` : none does, as nothing of theirs is here
    /// which it could need without a word of it.
    pub(super) fn wanted(&self, sender: Option<Sender>) -> Option<Wanted> {
        let whose = whose(sender);
        let is_theirs = |owned: &&Owned| whose.contains(&Some(owned.owner.who)) && owned.is_needed_by(None);
        self.owners.iter().find(is_theirs).map(|owned| Wanted(Arc::clone(&owned.owner)))
    }
}

/// A connection somebody left something on, which a statement of theirs can wait for.
#[derive(Debug)]
pub(super) struct Wanted(Arc<Owner>);

/// Something which others can wait for.
pub(super) trait IsWanted: Send + Sync + 'static {
    /// Waits until somebody does.
    fn is_wanted(&self) -> impl Future<Output = ()> + Send;
}

impl IsWanted for Wanted {
    async fn is_wanted(&self) {
        loop {
            let wanted = self.0.wanted.notified();
            if self.0.is_wanted.load(Ordering::Acquire) {
                return;
            }
            wanted.await;
        }
    }
}

/// Whose statement it is : of its request, and of the outside caller who wrote it.
fn whose(sender: Option<Sender>) -> [Option<Who>; 2] {
    [sender.map(|sender| Who::Request(sender.request)), sender.and_then(|sender| sender.caller).map(Who::Caller)]
}

struct Waiting<P: Lends> {
    since: Instant,
    pool: Arc<P>,
    connection: P::Connection,
    runtime: Option<Handle>,
}

struct State<P: Lends> {
    owners: crate::FastMap<Who, Arc<Owner>>,
    /// The connections no statement runs on. The last one was used last.
    waiting: Vec<Waiting<P>>,
    /// From how many connections something is taken off at the moment.
    cleaned: usize,
}

/// The connections with something of somebody on them, of the pools which are found by the same.
pub(super) struct Kept<P: Lends> {
    state: Mutex<State<P>>,
    /// Whether there are any. (Nobody waits for the others then.)
    any: AtomicBool,
    /// One of them waits again, or is there for anybody.
    changed: Notify,
}

impl<P: Lends> std::fmt::Debug for Kept<P> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Kept").field("waiting", &self.state.lock().waiting.len()).finish_non_exhaustive()
    }
}

impl<P: Lends> Default for Kept<P> {
    fn default() -> Self {
        let state = State { owners: crate::FastMap::default(), waiting: Vec::new(), cleaned: 0 };
        Self { state: Mutex::new(state), any: AtomicBool::new(false), changed: Notify::new() }
    }
}

/// A connection with something of somebody on it, for a statement.
#[derive(Debug)]
pub(super) enum Found<C> {
    /// As it is.
    One(C),
    /// Once everything is taken off.
    ToClean(C),
}

/// What a statement which has its place in the pool runs on.
pub(super) enum Taken<C> {
    /// `None` : one nobody has anything on, or a new one.
    This(Option<Box<Found<C>>>),
    /// None is there for it yet.
    Waits,
}

impl<P: Lends> Kept<P> {
    /// Whether any connection has something of somebody on it.
    pub(super) fn any(&self) -> bool {
        self.any.load(Ordering::Acquire)
    }

    fn note(&self, state: &State<P>) {
        self.any.store(!state.owners.is_empty() || !state.waiting.is_empty() || state.cleaned != 0, Ordering::Release);
    }

    /// A text of `sender` ran on a connection, and can have left something there. `is_done` : nothing failed in it. (What a text
    /// of nobody left is taken off once the connection is given back.)
    pub(super) fn left(&self, carried: &mut Carried, sender: Option<Sender>, does: &Does, is_done: bool) {
        let things = if is_done { &does.leaves } else { &does.makes };
        if things.is_nothing() {
            return;
        }
        carried.kinds |= things.kinds;
        let Some(sender) = sender else { return };
        let who = Who::of(sender);
        let mut state = self.state.lock();
        let owner = state.owners.entry(who).or_insert_with(|| Arc::new(Owner::new(who)));
        owner.is_used();
        if things.kinds & (TABLES | CONTEXT) != 0 {
            owner.is_away.get_or_init(|| Away::new(who.number()));
        }
        if !carried.owners.iter().any(|owned| Arc::ptr_eq(&owned.owner, owner)) {
            carried.owners.push(Owned::by(owner));
        }
        for owned in carried.owners.iter().filter(|owned| Arc::ptr_eq(&owned.owner, owner)) {
            owned.things(|there| there.add(things));
        }
        self.note(&state);
    }

    /// The connection for a statement of `sender` which has its place in the pool. `is_long` : it is taken for as long as
    /// somebody reads the rows. `since` : it waits since then.
    fn takes(
        &self,
        pool: &P,
        sender: Option<Sender>,
        written: Option<Written<'_>>,
        is_long: bool,
        since: &Used,
    ) -> Taken<P::Connection> {
        let this = |found: Found<P::Connection>| Taken::This(Some(Box::new(found)));
        let whose = whose(sender);
        let asks = LazyCell::new(|| written.map(Asks::of::<P>));
        let mut state = self.state.lock();
        let theirs = whose.iter().flatten().filter_map(|who| state.owners.get(who));
        let needed: Vec<Arc<Owner>> = theirs.filter(|owner| owner.is_needed_by(asks.as_ref())).cloned().collect();
        // (What its request left comes first. And another statement of theirs can need what is there, while the rows are read.)
        if (!is_long || !needed.is_empty())
            && let Some(connection) = state.theirs(whose, needed.first().map(|owner| owner.who), || asks.as_ref())
        {
            needed.iter().for_each(|owner| owner.is_used());
            return this(Found::One(connection));
        }
        if !needed.is_empty() && !since.unused_for(WAITS_FOR_ITS_OWN) {
            for owner in needed {
                owner.is_wanted.store(true, Ordering::Release);
                owner.wanted.notify_waiters();
            }
            return Taken::Waits;
        }
        if let Some(connection) = pool.takes_idle() {
            return this(Found::One(connection));
        }
        // (The place of this statement is taken already.)
        if state.waiting.len() + state.cleaned <= pool.permits().available_permits() {
            return Taken::This(None);
        }
        let found = state.theirs(whose, None, || asks.as_ref()).map(Found::One);
        match found.or_else(|| state.of_others(asks.as_ref())) {
            Some(found) => this(found),
            None if !since.unused_for(WAITS) => Taken::Waits,
            None => Taken::This(None),
        }
    }

    /// A connection with something on it waits for the next statement of whoever left it. What belongs to nobody any more is
    /// taken off.
    pub(super) fn give(self: &Arc<Self>, pool: &Arc<P>, mut connection: P::Connection) {
        let mut state = self.state.lock();
        for owned in &P::carried(&mut connection).owners {
            owned.owner.is_wanted.store(false, Ordering::Release);
        }
        let (since, runtime) = (Instant::now(), Handle::try_current().ok());
        state.waiting.push(Waiting { since, pool: Arc::clone(pool), connection, runtime });
        self.clean_free(&mut state, |owner| owner.is_over.load(Ordering::Acquire));
        self.note(&state);
        drop(state);
        self.changed.notify_waiters();
    }

    /// Takes everything off the connections which wait and on which nothing is any more whose owner goes on. `is_over` : of one
    /// who does not.
    fn clean_free(self: &Arc<Self>, state: &mut State<P>, is_over: impl Fn(&Owner) -> bool) {
        let mut at = 0;
        while at < state.waiting.len() {
            let carried = P::carried(&mut state.waiting[at].connection);
            carried.owners.retain(|owned| !is_over(&owned.owner));
            if !carried.owners.is_empty() {
                at += 1;
                continue;
            }
            let Waiting { pool, connection, runtime, .. } = state.waiting.remove(at);
            state.cleaned += 1;
            pool.cleans(connection, runtime, Cleaned(Arc::clone(self)));
        }
    }

    /// The request with this number was answered, and nothing of it runs any more : what it left goes.
    pub(super) fn over(self: &Arc<Self>, request: u64) {
        if !self.any() {
            return;
        }
        let mut state = self.state.lock();
        let Some(owner) = state.owners.remove(&Who::Request(request)) else { return };
        owner.is_over.store(true, Ordering::Release);
        self.clean_free(&mut state, |one| std::ptr::eq(one, &raw const *owner));
        self.note(&state);
    }

    /// Code of the request with this number ended, in a process which may not hear when the request is over. Gives whether it
    /// left anything.
    fn can_be_over(&self, request: u64) -> bool {
        if !self.any() {
            return false;
        }
        let state = self.state.lock();
        let Some(owner) = state.owners.get(&Who::Request(request)) else { return false };
        owner.used.now();
        owner.can_be_over.store(true, Ordering::Relaxed);
        true
    }

    /// Closes the connections nothing used for `unused`, and takes off what nobody comes back for. Gives whether any is left.
    fn sweep(self: &Arc<Self>, unused: Duration) -> bool {
        if !self.any() {
            return false;
        }
        let is_old = |one: &mut Waiting<P>| one.since.elapsed() >= unused;
        let old: Vec<Waiting<P>> = self.state.lock().waiting.extract_if(.., is_old).collect();
        old.into_iter().for_each(|one| P::closes(one.connection));
        let mut state = self.state.lock();
        self.clean_free(&mut state, |owner| {
            owner.used.unused_for(if owner.can_be_over.load(Ordering::Relaxed) { LINGERS.min(unused) } else { unused })
        });
        // (The connections of some are lost.)
        state.owners.retain(|_, owner| !owner.left.lock().is_empty());
        self.note(&state);
        drop(state);
        self.any()
    }

    /// Closes the connections which wait and of which this says so. (It is told whether what is on one can go at any time.)
    pub(super) fn close(&self, goes: impl Fn(&P::Connection, bool) -> bool) {
        if !self.any() {
            return;
        }
        let mut state = self.state.lock();
        let gone: Vec<Waiting<P>> = state
            .waiting
            .extract_if(.., |one| {
                let gives_way = P::carried(&mut one.connection).owners.iter().all(Owned::gives_way);
                goes(&one.connection, gives_way)
            })
            .collect();
        self.note(&state);
        drop(state);
        gone.into_iter().for_each(|one| P::closes(one.connection));
    }
}

impl<P: Lends> State<P> {
    /// The connection which has something of theirs on it, and nothing which is in the way of the statement. `by` : what the
    /// statement needs is of this one.
    fn theirs<'a, 'b: 'a>(
        &mut self,
        whose: [Option<Who>; 2],
        by: Option<Who>,
        asks: impl Fn() -> Option<&'a Asks<'b>>,
    ) -> Option<P::Connection> {
        loop {
            let at = self.waiting.iter_mut().rposition(|one| {
                let is_theirs = |owned: &&Owned| whose.contains(&Some(owned.owner.who));
                let (theirs, others): (Vec<&Owned>, _) =
                    P::carried(&mut one.connection).owners.iter().partition(is_theirs);
                let has_it = |who| theirs.iter().any(|owned| owned.owner.who == who && owned.is_needed_by(asks()));
                by.map_or(!theirs.is_empty(), has_it) && !others.iter().any(|owned| owned.is_in_the_way_of(asks()))
            })?;
            let connection = self.waiting.remove(at).connection;
            if P::is_usable(&connection) {
                return Some(connection);
            }
        }
    }

    /// The one of others for a statement for which there is no other connection. (The first one was not used for the longest time.)
    fn of_others(&mut self, asks: Option<&Asks<'_>>) -> Option<Found<P::Connection>> {
        let in_the_way = |one: &mut Waiting<P>, can_stay: fn(&Owned) -> bool| {
            P::carried(&mut one.connection).owners.iter().any(|owned| !can_stay(owned) && owned.is_in_the_way_of(asks))
        };
        loop {
            let mut find = |can_stay| self.waiting.iter_mut().position(|one| !in_the_way(one, can_stay));
            let (at, is_clean) = match find(|_| false) {
                Some(at) => (at, true),
                None => (find(Owned::gives_way)?, false),
            };
            let connection = self.waiting.remove(at).connection;
            if P::is_usable(&connection) {
                return Some(if is_clean { Found::One(connection) } else { Found::ToClean(connection) });
            }
        }
    }
}

/// The connection a statement of `sender` runs on which has its place in the pool. See [`Kept::takes`].
pub(super) fn takes<P: Lends>(
    pool: &P,
    sender: Option<Sender>,
    written: Option<Written<'_>>,
    is_long: bool,
    since: &Used,
) -> Taken<P::Connection> {
    let kept = pool.kept();
    if kept.any() { kept.takes(pool, sender, written, is_long, since) } else { Taken::This(None) }
}

/// Waits for a moment, or until something changed on the connections of a pool since `changed` was made.
pub(super) async fn changes(changed: impl Future<Output = ()>) {
    let _ = tokio::time::timeout(LOOKS, changed).await;
}

/// See [`changes`].
pub(super) fn changed<P: Lends>(pool: &P) -> impl Future<Output = ()> {
    pool.kept().changed.notified()
}

/// A place in a pool for a statement which is in no transaction of its sender, and the connection it runs on there ([`Taken`]).
///
/// # Errors
///
/// The pool is closed.
pub(super) async fn place<'a, P: Lends>(
    pool: &'a P,
    sender: Option<Sender>,
    written: Option<Written<'_>>,
) -> Outcome<(SemaphorePermit<'a>, Option<Box<Found<P::Connection>>>)> {
    let since = Used::now_used();
    loop {
        let place = pool.permits().acquire().await.map_err(|_| is_closed())?;
        let changed = changed(pool);
        if let Taken::This(found) = takes(pool, sender, written, false, &since) {
            return Ok((place, found));
        }
        // (Whoever has what it waits for needs a place as well.)
        drop(place);
        changes(changed).await;
    }
}

/// What a statement is told for which there is no place in its pool any more.
pub(super) fn is_closed() -> Thrown {
    Thrown::exception("The pool of connections is closed.")
}

/// The rows of a statement which runs on a connection its sender needs for other statements as well. Whoever takes the rows can
/// send some for each of them : the rows which are left are read at once then.
pub(super) fn hurried(mut read_ahead: Bunches, later: impl IsWanted) -> Bunches {
    let (feed, bunches) = rows::channel();
    tokio::spawn(async move {
        let mut read: std::collections::VecDeque<Outcome<Vec<Bson>>> = std::collections::VecDeque::new();
        let is_last = |bunch: &Outcome<Vec<Bson>>| bunch.as_ref().map_or(true, |rows| rows.len() < rows::BUNCH);
        loop {
            let place = tokio::select! {
                place = feed.turn() => place,
                () = later.is_wanted(), if !read.back().is_some_and(is_last) => {
                    read.push_back(read_ahead.next().await);
                    continue;
                }
            };
            let Some(place) = place else { return };
            let bunch = match read.pop_front() {
                Some(bunch) => bunch,
                None => read_ahead.next().await,
            };
            let ends = is_last(&bunch);
            match bunch {
                Ok(rows) => place.give(rows),
                Err(thrown) => place.fail(thrown),
            }
            if ends {
                return;
            }
        }
    });
    bunches
}

/// Something is taken off a connection, as long as this is there : the connection counts as one of its pool.
#[derive(Debug)]
pub(super) struct Cleaned<P: Lends>(Arc<Kept<P>>);

impl<P: Lends> Drop for Cleaned<P> {
    fn drop(&mut self) {
        let mut state = self.0.state.lock();
        state.cleaned -= 1;
        self.0.note(&state);
        drop(state);
        self.0.changed.notify_waiters();
    }
}

/// The connections with something of somebody on them, of all the pools to one kind of database, by what a pool is found by.
pub(super) struct KeptOf<K, P: Lends>(Mutex<crate::FastMap<K, Arc<Kept<P>>>>);

impl<K, P: Lends> std::fmt::Debug for KeptOf<K, P> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("KeptOf").field("pools", &self.0.lock().len()).finish_non_exhaustive()
    }
}

impl<K, P: Lends> Default for KeptOf<K, P> {
    fn default() -> Self {
        Self(Mutex::default())
    }
}

impl<K: Eq + Hash, P: Lends> KeptOf<K, P> {
    /// The ones of a pool which is made.
    pub(super) fn of(&self, pool: K) -> Arc<Kept<P>> {
        Arc::clone(self.0.lock().entry(pool).or_default())
    }

    fn all(&self) -> Vec<Arc<Kept<P>>> {
        self.0.lock().values().cloned().collect()
    }

    /// See [`Kept::over`].
    pub(super) fn over(&self, request: u64) {
        self.all().iter().for_each(|kept| kept.over(request));
    }

    /// See [`Kept::can_be_over`].
    pub(super) fn can_be_over(&self, request: u64) -> bool {
        // (Every one of them is told.)
        self.all().iter().filter(|kept| kept.can_be_over(request)).count() != 0
    }

    /// See [`Kept::sweep`].
    pub(super) fn sweep(&self, unused: Duration) {
        self.0.lock().retain(|_, kept| kept.sweep(unused) || Arc::strong_count(kept) > 1);
    }

    /// The pools are made anew : the connections which wait are closed. (A request which still runs goes on with what it left.)
    pub(super) fn retire(&self) {
        self.all().iter().for_each(|kept| kept.close(|_, gives_way| gives_way));
    }
}

#[cfg(test)]
#[path = "things_tests.rs"]
mod tests;
