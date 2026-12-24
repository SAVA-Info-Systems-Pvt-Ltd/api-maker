//! Connections which are somebody's for now : a statement of theirs opened a transaction (`BEGIN` of `executeQuery`) and did not
//! end it.
//!
//! A pool lends a connection for one statement. Whoever got one next which is in the transaction of somebody else would write
//! into that one : their rows are there for nobody until the other one commits, and gone when the other one does not. So such a
//! connection does not go back to its pool. It is kept for whoever opened the transaction ([`Held::keep`]), and their next
//! statements run on it, one after the other ([`place_of`]) :
//!
//! - The code of a request, whatever it runs in (the API, its hooks, the listeners it waits for) : until it ends the
//!   transaction, or until the request is over ([`Held::over`]).
//! - An outside caller. All the people who use an application can be one caller here. So a caller waits for no statement of
//!   another one of theirs, and their transaction gives way : to others who need its connection, and after a while.
//!
//! A transaction nobody ends is rolled back. Whoever sends a statement for one which was rolled back meanwhile is told so, once
//! ([`GivenUp`]) : it would be written alone, without the ones before it.
//!
//! As long as no connection is anybody's, this costs a statement one look at a number ([`anybody`]).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::time::Duration;

use futures_util::future::BoxFuture;
use parking_lot::Mutex;
use tokio::runtime::Handle;
use tokio::sync::{Notify, SemaphorePermit};

use super::Used;
use super::places::Away;
use super::things::{self, Found, Lends, Taken, Written};
use crate::cache::MadeOf;
use crate::error::{Outcome, Thrown};
use crate::request::{AmData, Sender};

/// How often it is looked for transactions nobody ends.
const LOOKS: Duration = Duration::from_secs(1);
/// How long a transaction which gives way to others stays after its last statement, when its pool has no other connection.
const GIVES_WAY: Duration = Duration::from_secs(5);
/// How long what a request left open waits for its next statement, where nobody hears when the request is over.
const LINGERS: Duration = Duration::from_secs(60);
/// How long the transaction of an outside caller can take. (The statements of all who use an application can come as theirs : one
/// which never ended would take them all.)
const LONGEST: Duration = Duration::from_secs(300);

/// How many connections are somebody's, in this process.
static HELD: AtomicUsize = AtomicUsize::new(0);

/// Whether any connection is somebody's : a transaction of theirs is open on it, or something they left is there
/// ([`super::things`]).
pub(crate) fn anybody() -> bool {
    HELD.load(Ordering::Acquire) != 0
}

pub(super) fn one_more() {
    HELD.fetch_add(1, Ordering::Release);
    #[cfg(test)]
    HELD_HERE.set(HELD_HERE.get().wrapping_add(1));
}

pub(super) fn fewer(by: usize) {
    HELD.fetch_sub(by, Ordering::Release);
    #[cfg(test)]
    HELD_HERE.set(HELD_HERE.get().wrapping_sub(by));
}

#[cfg(test)]
thread_local! {
    /// How many of them are of a test which runs on one thread.
    static HELD_HERE: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The connections which are somebody's, for a test which runs on one thread.
#[cfg(test)]
pub(super) fn held_here() -> usize {
    HELD_HERE.get()
}

/// A pool whose connections can be somebody's.
pub(super) trait Keeps: Lends {
    /// The connections which are somebody's, of all the pools of this kind.
    fn held(&self) -> &Arc<Held<Self>>;

    /// Whether another pool is this one, as it was before it was made anew : when an instance is saved, all of them are, also while
    /// a request is in its transaction. (One which goes to the same database by another connection string, or by another name of
    /// the database on PostgreSQL, is not : what is sent there is written by itself, and stays when the transaction is rolled back.)
    fn is_like(&self, other: &Self) -> bool;

    /// Rolls back what `sender` left open on a connection, and gives it to the pool, which can lend it to anybody then. One on
    /// which that fails is closed.
    fn takes_back(self: Arc<Self>, connection: Self::Connection, sender: Sender) -> BoxFuture<'static, ()>;
}

/// Whose transaction a statement runs in, when one is open. By default it is one of API Maker itself, which runs in nobody's.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Inside<'a> {
    pub(super) sender: Option<Sender>,
    /// The answer it is read for, which is to be kept.
    pub(super) made_of: Option<&'a MadeOf>,
}

impl<'a> Inside<'a> {
    /// The one of who sends the statements of a request.
    pub(super) fn of(am: &'a AmData) -> Self {
        let sender = am.common.sender();
        let made_of = sender.and_then(|_| crate::cache::noted_with(&am.common)).map(|made_of| &**made_of);
        Self { sender, made_of }
    }

    /// It runs in the transaction of its sender. What it reads is there for nobody else : no answer which is made with it is one
    /// for others.
    pub(super) fn is_noted(&self) {
        if let Some(made_of) = self.made_of {
            made_of.note_unknown();
        }
    }
}

/// Whose a connection is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Who {
    Request(u64),
    Caller(u64),
}

impl Who {
    pub(super) fn of(sender: Sender) -> Self {
        sender.caller.map_or(Self::Request(sender.request), Self::Caller)
    }

    pub(super) fn number(self) -> u64 {
        let (Self::Request(number) | Self::Caller(number)) = self;
        number
    }
}

/// Why a transaction was rolled back which somebody did not end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum GivenUp {
    /// No statement came for it, or it took too long.
    Left,
    /// The request is over whose code opened it.
    Over,
    /// Its connection is gone.
    Lost,
}

impl From<GivenUp> for Thrown {
    fn from(why: GivenUp) -> Self {
        let why = match why {
            GivenUp::Left => "it was left open for too long",
            GivenUp::Over => "the request which opened it is over",
            GivenUp::Lost => "its connection to the database is lost",
        };
        Self::exception(format!("The transaction this statement belongs to was rolled back : {why}."))
    }
}

enum State<C> {
    /// It waits for the next statement.
    Free(C),
    /// A statement runs on it.
    Busy,
    /// Its owner ended the transaction.
    Ended,
    GivenUp(GivenUp),
}

struct Slot<P: Keeps> {
    pool: Arc<P>,
    /// Who opened the transaction.
    sender: Sender,
    state: Mutex<State<P::Connection>>,
    /// The state is another one.
    changed: Notify,
    /// When it was opened, and when a statement ran last.
    began: Used,
    used: Used,
    /// Nobody can say whether more of its request comes ([`Held::can_be_over`]).
    can_be_over: AtomicBool,
    /// Where it is rolled back when nobody ends it.
    runtime: Handle,
    /// What its owner reads is not what others read.
    _is_away: Away,
}

impl<P: Keeps> std::fmt::Debug for Slot<P> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Slot").field("sender", &self.sender).finish_non_exhaustive()
    }
}

/// What the next statement of somebody finds on their connection.
enum Next<C> {
    /// Its turn.
    Turn(C),
    /// It runs on any connection.
    Elsewhere,
    /// Whoever had the turn ended the transaction.
    Ended,
    /// It does not run.
    GivenUp(GivenUp),
}

impl<P: Keeps> Slot<P> {
    fn is_of_a_caller(&self) -> bool {
        self.sender.caller.is_some()
    }

    /// Waits until no other statement runs on the connection. (One of an outside caller waits only when it has to : `waits`.)
    async fn next(&self, waits: bool) -> Next<P::Connection> {
        loop {
            let changed = self.changed.notified();
            {
                let mut state = self.state.lock();
                match std::mem::replace(&mut *state, State::Busy) {
                    State::Free(connection) => return Next::Turn(connection),
                    State::Busy if waits => {}
                    State::Busy => return Next::Elsewhere,
                    State::Ended => {
                        *state = State::Ended;
                        return Next::Ended;
                    }
                    State::GivenUp(why) => {
                        *state = State::GivenUp(why);
                        return Next::GivenUp(why);
                    }
                }
            }
            changed.await;
        }
    }

    /// Rolls back what is open on the connection, which the pool can lend to others then.
    fn takes_back(&self, connection: P::Connection) {
        let (pool, sender) = (Arc::clone(&self.pool), self.sender);
        self.runtime.spawn(async move {
            Arc::clone(&pool).takes_back(connection, sender).await;
            pool.permits().add_permits(1);
        });
    }
}

/// The turn of a statement on the connection of its sender. One which is dropped before anything says how it ended was given up
/// half way : the connection went with it, and its transaction.
#[derive(Debug)]
pub(super) struct Turn<P: Keeps> {
    slot: Arc<Slot<P>>,
    /// Another one has the connection now.
    is_done: bool,
    /// The transaction is over, and its owner knows it.
    is_over: bool,
}

impl<P: Keeps> Turn<P> {
    fn of(slot: Arc<Slot<P>>) -> Self {
        slot.can_be_over.store(false, Ordering::Relaxed);
        Self { slot, is_done: false, is_over: false }
    }

    pub(super) fn pool(&self) -> &Arc<P> {
        &self.slot.pool
    }

    pub(super) fn sender(&self) -> Sender {
        self.slot.sender
    }

    /// The transaction is still open : the connection waits for the next statement of its owner.
    pub(super) fn stays(mut self, connection: P::Connection) {
        self.is_done = true;
        self.slot.used.now();
        let mut state = self.slot.state.lock();
        if matches!(*state, State::Busy) {
            *state = State::Free(connection);
            drop(state);
            self.slot.changed.notify_one();
        } else {
            // It was given up while the statement ran.
            drop(state);
            self.slot.takes_back(connection);
        }
    }

    /// The transaction is over, and the answer of the statement says so : it ended it, or its connection was lost. What is left
    /// of the connection goes back to the pool before the turn is dropped.
    pub(super) fn is_over(&mut self) {
        self.is_over = true;
    }

    /// The way back to the connection, for a statement which needs it more than once.
    pub(super) fn later(&self) -> Later<P> {
        Later(Arc::clone(&self.slot))
    }
}

impl<P: Keeps> Drop for Turn<P> {
    fn drop(&mut self) {
        if self.is_done {
            return;
        }
        let slot = &self.slot;
        // (What is over is out of the list before anybody can find it over there. Whoever does not know it yet is told.)
        if self.is_over {
            slot.pool.held().forget(slot);
        }
        let mut state = slot.state.lock();
        if !matches!(*state, State::GivenUp(_)) {
            *state = if self.is_over { State::Ended } else { State::GivenUp(GivenUp::Lost) };
        }
        drop(state);
        slot.used.now();
        slot.changed.notify_waiters();
        slot.pool.permits().add_permits(1);
    }
}

/// The connection of somebody, for a statement of theirs which comes back to it.
#[derive(Debug)]
pub(super) struct Later<P: Keeps>(Arc<Slot<P>>);

impl<P: Keeps> Later<P> {
    /// Its turn again. `None` : the transaction was ended meanwhile.
    ///
    /// # Errors
    ///
    /// It was rolled back meanwhile.
    pub(super) async fn turn(&self) -> Result<Option<(Turn<P>, P::Connection)>, GivenUp> {
        match self.0.next(true).await {
            Next::Turn(connection) => Ok(Some((Turn::of(Arc::clone(&self.0)), connection))),
            Next::Elsewhere | Next::Ended => Ok(None),
            Next::GivenUp(why) => Err(why),
        }
    }
}

/// What a statement runs on.
#[derive(Debug)]
pub(super) enum PlaceOf<'a, P: Keeps> {
    /// The connection which is its sender's, on its turn.
    Theirs(Box<(Turn<P>, P::Connection)>),
    /// Any one of the pool, on this place : one with something on it ([`things`]), else one which has nothing, or a new one.
    Any(SemaphorePermit<'a>, Option<Box<Found<P::Connection>>>),
}

/// A place in a pool which goes with a task of its own : the one which hands over the rows of a statement.
#[derive(Debug)]
pub(super) struct OwnPlace<P: Lends>(Arc<P>);

impl<P: Lends> OwnPlace<P> {
    pub(super) fn of(pool: &Arc<P>, place: SemaphorePermit<'_>) -> Self {
        place.forget();
        Self(Arc::clone(pool))
    }
}

impl<P: Lends> Drop for OwnPlace<P> {
    fn drop(&mut self) {
        self.0.permits().add_permits(1);
    }
}

/// A statement which looks for its place in a pool.
#[derive(Debug, Clone, Copy)]
pub(super) struct Statement<'a> {
    /// Nobody : one no transaction can be open for.
    pub(super) sender: Option<Sender>,
    pub(super) sql: &'a str,
    /// The text of one somebody wrote.
    pub(super) written: Option<Written<'a>>,
    /// Its rows are read as somebody takes them.
    pub(super) is_long: bool,
}

/// What a statement runs on.
///
/// # Errors
///
/// Its transaction was rolled back meanwhile : the statement does not run.
pub(super) async fn place_of<'a, P: Keeps>(pool: &'a P, statement: Statement<'_>) -> Outcome<PlaceOf<'a, P>> {
    if (statement.sender.is_none() || !anybody())
        && !pool.kept().any()
        && let Ok(permit) = pool.permits().try_acquire()
    {
        return Ok(PlaceOf::Any(permit, None));
    }
    Box::pin(waits_for_place(pool, statement)).await
}

async fn waits_for_place<'a, P: Keeps>(pool: &'a P, statement: Statement<'_>) -> Outcome<PlaceOf<'a, P>> {
    let Statement { sender, sql, written, is_long } = statement;
    let held = pool.held();
    let since = Used::now_used();
    let permit = pool.permits().acquire();
    tokio::pin!(permit);
    loop {
        // (Code can send its `BEGIN` and more at the same time. Where all the others wait for a place as well, the ones after
        // it would have none until the request is over.)
        let kept = held.kept.notified();
        if let Some(sender) = sender.filter(|_| anybody()) {
            match held.turn_of(pool, sender).await {
                Ok(Some(theirs)) => return Ok(PlaceOf::Theirs(Box::new(theirs))),
                Ok(None) => {}
                Err(_) if starts_over(sql) => {}
                Err(why) => return Err(why.into()),
            }
        }
        tokio::select! {
            biased;
            place = &mut permit => {
                let place = place.map_err(|_| things::is_closed())?;
                let changed = things::changed(pool);
                if let Taken::This(found) = things::takes(pool, sender, written, is_long, &since) {
                    return Ok(PlaceOf::Any(place, found));
                }
                // (Whoever has what it waits for needs a place as well.)
                drop(place);
                things::changes(changed).await;
                permit.set(pool.permits().acquire());
            }
            () = kept => {}
        }
    }
}

/// The place in a pool of a connection which is made for one task (a script). `None` : none is free, and `sender` has a
/// connection of the pool. Whoever waited for a place then would wait for themself.
///
/// # Errors
///
/// The pool is closed.
pub(super) async fn place_beside<'a, P: Keeps>(
    pool: &'a P,
    sender: Option<Sender>,
) -> Outcome<Option<SemaphorePermit<'a>>> {
    let has_one = |sender| anybody() && pool.held().has(pool, sender);
    if sender.is_some_and(has_one) {
        return Ok(pool.permits().try_acquire().ok());
    }
    pool.permits().acquire().await.map(Some).map_err(|_| things::is_closed())
}

/// Whether a statement begins a transaction, or gives the one it is in up : it misses nothing when that is over already.
fn starts_over(sql: &str) -> bool {
    let word: String = sql.trim_start().chars().take_while(char::is_ascii_alphabetic).collect();
    ["BEGIN", "START", "ROLLBACK", "ABORT"].iter().any(|known| word.eq_ignore_ascii_case(known))
}

/// The connections which are somebody's, of all the pools to one kind of database.
#[derive(Debug)]
pub(super) struct Held<P: Keeps> {
    slots: Mutex<crate::FastMap<Who, Vec<Arc<Slot<P>>>>>,
    /// One more is somebody's.
    kept: Notify,
    /// How long a transaction stays for which no statement comes : as long as a connection which nothing uses.
    unused: Duration,
    /// Something looks for transactions nobody ends.
    is_watched: AtomicBool,
}

impl<P: Keeps> Default for Held<P> {
    fn default() -> Self {
        Self::new(Duration::ZERO)
    }
}

impl<P: Keeps> Held<P> {
    pub(super) fn new(unused: Duration) -> Self {
        Self { slots: Mutex::default(), kept: Notify::new(), unused, is_watched: AtomicBool::new(false) }
    }

    fn of(&self, pool: &P, sender: Sender) -> Option<Arc<Slot<P>>> {
        let slots = self.slots.lock();
        // (The statement of an outside caller runs in what the hooks of its request opened, before what the caller did.)
        let whose = [Some(Who::Request(sender.request)), sender.caller.map(Who::Caller)];
        whose.into_iter().flatten().filter_map(|who| slots.get(&who)).find_map(|theirs| {
            // (The last one : a transaction which was opened while the rows of the one before it were read.)
            theirs.iter().rfind(|slot| slot.pool.is_like(pool)).cloned()
        })
    }

    /// Whether a transaction of a sender is open.
    pub(super) fn has(&self, pool: &P, sender: Sender) -> bool {
        self.of(pool, sender).is_some_and(|slot| !matches!(*slot.state.lock(), State::GivenUp(_)))
    }

    /// The turn of a statement on the connection which is its sender's, and that connection. `None` : none is.
    async fn turn_of(&self, pool: &P, sender: Sender) -> Result<Option<(Turn<P>, P::Connection)>, GivenUp> {
        while let Some(slot) = self.of(pool, sender) {
            match slot.next(!slot.is_of_a_caller()).await {
                Next::Turn(connection) => return Ok(Some((Turn::of(slot), connection))),
                Next::Elsewhere => return Ok(None),
                Next::Ended => {}
                Next::GivenUp(why) => {
                    // (Told once.)
                    self.forget(&slot);
                    return Err(why);
                }
            }
        }
        Ok(None)
    }

    /// A connection is its sender's from now on, who left a transaction open on it. Its place in the pool goes with it.
    pub(super) fn keep(
        self: &Arc<Self>,
        pool: &Arc<P>,
        sender: Sender,
        connection: P::Connection,
        place: SemaphorePermit<'_>,
    ) {
        place.forget();
        let who = Who::of(sender);
        let slot = Slot {
            pool: Arc::clone(pool),
            sender,
            state: Mutex::new(State::Free(connection)),
            changed: Notify::new(),
            began: Used::now_used(),
            used: Used::now_used(),
            can_be_over: AtomicBool::new(false),
            runtime: Handle::current(),
            _is_away: Away::new(who.number()),
        };
        self.slots.lock().entry(who).or_default().push(Arc::new(slot));
        one_more();
        self.kept.notify_waiters();
        self.watch();
    }

    fn forget(&self, slot: &Arc<Slot<P>>) {
        let who = Who::of(slot.sender);
        let mut slots = self.slots.lock();
        let Some(theirs) = slots.get_mut(&who) else { return };
        if let Some(at) = theirs.iter().position(|held| Arc::ptr_eq(held, slot)) {
            theirs.remove(at);
            if theirs.is_empty() {
                slots.remove(&who);
            }
            fewer(1);
        }
    }

    /// The request with this number was answered, and nothing of it runs any more : what its code left open is rolled back.
    pub(super) fn over(&self, request: u64) {
        let theirs = self.slots.lock().remove(&Who::Request(request)).unwrap_or_default();
        fewer(theirs.len());
        for slot in theirs {
            // (A statement which still runs on it ends first.)
            let before = std::mem::replace(&mut *slot.state.lock(), State::GivenUp(GivenUp::Over));
            slot.changed.notify_waiters();
            if let State::Free(connection) = before {
                slot.takes_back(connection);
            }
        }
    }

    /// Code of the request with this number ended, in a process which may not hear when the request is over. What it left open
    /// waits for more of it (the hook which runs after the API). Gives whether anything is.
    pub(super) fn can_be_over(&self, request: u64) -> bool {
        let slots = self.slots.lock();
        let Some(theirs) = slots.get(&Who::Request(request)) else { return false };
        for slot in theirs {
            slot.used.now();
            slot.can_be_over.store(true, Ordering::Relaxed);
        }
        true
    }

    /// Looks for transactions nobody ends, for as long as there are any.
    fn watch(self: &Arc<Self>) {
        if self.is_watched.swap(true, Ordering::AcqRel) {
            return;
        }
        let held = Arc::clone(self);
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(LOOKS).await;
                let mut slots = held.slots.lock();
                if slots.is_empty() {
                    held.is_watched.store(false, Ordering::Release);
                    return;
                }
                let mut gone = 0;
                slots.retain(|_, theirs| {
                    let before = theirs.len();
                    theirs.retain(|slot| !held.is_forgotten(slot));
                    gone += before - theirs.len();
                    !theirs.is_empty()
                });
                fewer(gone);
            }
        });
    }

    /// Whether nobody asks any more what became of a transaction. (One which its owner left is rolled back.)
    fn is_forgotten(&self, slot: &Slot<P>) -> bool {
        let is_unused = slot.used.unused_for(self.unused);
        let mut state = slot.state.lock();
        match std::mem::replace(&mut *state, State::GivenUp(GivenUp::Left)) {
            State::Free(connection) if is_unused || slot.is_left() => {
                slot.used.now();
                slot.takes_back(connection);
                false
            }
            State::GivenUp(why) => {
                *state = State::GivenUp(why);
                is_unused
            }
            other => {
                *state = other;
                false
            }
        }
    }
}

impl<P: Keeps> Slot<P> {
    /// Whether the transaction gives way, which no statement runs in at the moment.
    fn is_left(&self) -> bool {
        let can_be_over = self.can_be_over.load(Ordering::Relaxed);
        (can_be_over || self.is_of_a_caller())
            && self.pool.permits().available_permits() == 0
            && self.used.unused_for(GIVES_WAY)
            || can_be_over && self.used.unused_for(LINGERS)
            || self.is_of_a_caller() && self.began.unused_for(LONGEST)
    }
}

/// What somebody is told whose statements opened a transaction and wrote in it, when none of theirs can end it any more.
pub(super) fn not_ended() -> Thrown {
    Thrown::bad_request(
        "The statements opened a transaction and did not end it : what they wrote was rolled back. Send COMMIT with them, in the \
         same text.",
    )
}

/// What the reader of the rows of a statement is told once the transaction is over which the statement ran in.
pub(super) fn ended_meanwhile() -> Thrown {
    Thrown::exception("The transaction was ended while the rows of a statement in it were still read.")
}

/// Says in the log that a transaction was rolled back which somebody left open : once a minute at the most, with how many there
/// were.
pub(super) fn say_rolled_back(kind: &str) {
    static SAID: AtomicU64 = AtomicU64::new(0);
    static SINCE: AtomicU64 = AtomicU64::new(0);
    let transactions = SINCE.fetch_add(1, Ordering::Relaxed) + 1;
    let now = super::seconds_of_the_process() + 60;
    let said = SAID.load(Ordering::Relaxed);
    if now >= said + 60 && SAID.compare_exchange(said, now, Ordering::Relaxed, Ordering::Relaxed).is_ok() {
        SINCE.store(0, Ordering::Relaxed);
        tracing::warn!(
            kind,
            transactions,
            "a statement of a request opened a transaction (BEGIN) which was never ended : it is rolled back, and nothing it \
             wrote is kept. Send COMMIT or ROLLBACK before the request ends"
        );
    }
}

#[cfg(test)]
#[path = "held_tests.rs"]
mod tests;
