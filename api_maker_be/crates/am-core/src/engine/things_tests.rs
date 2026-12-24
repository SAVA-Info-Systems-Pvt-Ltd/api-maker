//! What is left on the connections of a pool, on one whose connections are numbers.

use std::sync::atomic::AtomicU32;

use futures_util::future::join_all;
use futures_util::poll;

use super::super::{pg_things, tests_let_pass};
use super::*;

const TABLE: &str = "CREATE TEMP TABLE a (id int)";
const LOCK: &str = "SELECT pg_advisory_lock(7)";
/// (What it makes is said by the test : the text of PostgreSQL has none.)
const SETS: &str = "a context";

struct Numbered {
    number: u32,
    carried: Carried,
}

#[derive(Default)]
struct Numbers {
    kept: Arc<Kept<Self>>,
    permits: Semaphore0,
    idle: Mutex<Vec<Numbered>>,
    made: AtomicU32,
    /// The connections from which everything was taken off.
    cleaned: Mutex<Vec<u32>>,
}

struct Semaphore0(Semaphore);

impl Default for Semaphore0 {
    fn default() -> Self {
        Self(Semaphore::new(1))
    }
}

impl std::fmt::Debug for Numbers {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Numbers")
    }
}

impl Lends for Numbers {
    type Connection = Numbered;
    const KIND: Kind = Kind::PostgreSql;

    fn kept(&self) -> &Arc<Kept<Self>> {
        &self.kept
    }

    fn permits(&self) -> &Semaphore {
        &self.permits.0
    }

    fn takes_idle(&self) -> Option<Numbered> {
        self.idle.lock().pop()
    }

    fn carried(connection: &mut Numbered) -> &mut Carried {
        &mut connection.carried
    }

    fn needed_by(text: &str) -> u8 {
        if text == "needs a context" { CONTEXT } else { pg_things::needed_by(text) }
    }

    fn cleans(self: Arc<Self>, mut connection: Numbered, runtime: Option<Handle>, done: Cleaned<Self>) {
        runtime.expect("it was used in one").spawn(async move {
            // (It takes a moment.)
            tokio::task::yield_now().await;
            connection.carried = Carried::default();
            self.cleaned.lock().push(connection.number);
            self.idle.lock().push(connection);
            drop(done);
        });
    }

    fn closes(connection: Numbered) {
        assert!(!connection.carried.is_nothing(), "one of these had something on it");
    }
}

fn does(text: &str) -> Option<Does> {
    if text == SETS {
        let there = Things { kinds: CONTEXT, ..Things::default() };
        return Some(Does { makes: there.clone(), leaves: there });
    }
    pg_things::done_by(text)
}

impl Numbers {
    fn of(connections: usize) -> Arc<Self> {
        Arc::new(Self { permits: Semaphore0(Semaphore::new(connections)), ..Self::default() })
    }

    /// The connection a statement runs on, until it is given back.
    async fn begins(self: &Arc<Self>, sender: Option<Sender>, text: &str) -> (OwnPlaceOf, Numbered) {
        self.takes(sender, Some(text), false).await
    }

    async fn takes(
        self: &Arc<Self>,
        sender: Option<Sender>,
        text: Option<&str>,
        is_long: bool,
    ) -> (OwnPlaceOf, Numbered) {
        let does = text.and_then(does);
        let written = text.map(|text| Written { text, does: does.as_ref(), needs: 0 });
        let since = Used::now_used();
        let (place, found) = loop {
            let place = self.permits.0.acquire().await.expect("open");
            let changed = changed(&**self);
            if let Taken::This(found) = takes(&**self, sender, written, is_long, &since) {
                break (place, found);
            }
            drop(place);
            changes(changed).await;
        };
        place.forget();
        let connection = match found.map(|found| *found) {
            Some(Found::One(connection)) => connection,
            Some(Found::ToClean(mut connection)) => {
                connection.carried = Carried::default();
                self.cleaned.lock().push(connection.number);
                connection
            }
            None => self.takes_idle().unwrap_or_else(|| Numbered {
                number: self.made.fetch_add(1, Ordering::Relaxed) + 1,
                carried: Carried::default(),
            }),
        };
        (OwnPlaceOf(Arc::clone(self)), connection)
    }

    /// The statement on this connection ended.
    fn ends(
        self: &Arc<Self>,
        (place, mut connection): (OwnPlaceOf, Numbered),
        sender: Option<Sender>,
        text: &str,
    ) -> u32 {
        if let Some(does) = does(text) {
            self.kept.left(&mut connection.carried, sender, &does, true);
        }
        let number = connection.number;
        if connection.carried.is_nothing() {
            self.idle.lock().push(connection);
        } else {
            self.kept.give(self, connection);
        }
        drop(place);
        number
    }

    /// Runs a statement somebody wrote, and says on which connection.
    async fn runs(self: &Arc<Self>, sender: Option<Sender>, text: &str) -> u32 {
        let begun = self.begins(sender, text).await;
        self.ends(begun, sender, text)
    }

    /// Runs one of API Maker for somebody.
    async fn runs_for(self: &Arc<Self>, sender: Option<Sender>) -> u32 {
        let begun = self.takes(sender, None, false).await;
        self.ends(begun, sender, "")
    }

    fn cleaned(&self) -> Vec<u32> {
        self.cleaned.lock().clone()
    }

    /// What a statement says which waits for so many seconds, and no longer.
    async fn waits_for(&self, seconds: u64, statement: impl Future<Output = u32>) -> u32 {
        let mut statement = Box::pin(statement);
        for passed in [0, seconds - 2] {
            tests_let_pass(passed);
            for _ in 0..30 {
                assert!(poll!(&mut statement).is_pending(), "it waits for {passed} seconds");
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        }
        tests_let_pass(2);
        tokio::time::timeout(Duration::from_secs(1), statement).await.expect("it goes on")
    }

    async fn settles(&self) {
        while self.kept.state.lock().cleaned != 0 {
            tokio::task::yield_now().await;
        }
    }
}

/// A place in the pool.
struct OwnPlaceOf(Arc<Numbers>);

impl Drop for OwnPlaceOf {
    fn drop(&mut self) {
        self.0.permits.0.add_permits(1);
    }
}

fn request(number: u64) -> Option<Sender> {
    Some(Sender { request: number, caller: None })
}

fn caller(number: u64, request: u64) -> Option<Sender> {
    Some(Sender { request, caller: Some(number) })
}

#[tokio::test]
async fn what_a_request_left_is_there_for_its_next_statements_only() {
    // (Who reads elsewhere is known to the whole process : these are the numbers of no other test.)
    let request = |number: u64| self::request(74_000 + number);
    let pool = Numbers::of(5);
    assert_eq!(pool.runs(request(1), "SELECT 1").await, 1);
    assert!(!pool.kept.any() && held::held_here() == 0);
    assert_eq!(pool.runs(request(1), TABLE).await, 1);
    assert!(pool.kept.any() && held::anybody() && held::held_here() == 1);
    for _ in 0..2 {
        assert_eq!(pool.runs(request(2), "SELECT * FROM a").await, 2, "it is not there for others");
        assert_eq!(pool.runs(request(1), "SELECT * FROM a").await, 1);
        assert_eq!(pool.runs(request(1), "SELECT * FROM b").await, 1);
        assert_eq!(pool.runs_for(request(1)).await, 1, "what API Maker sends for it runs there too");
        assert_eq!(pool.runs_for(request(2)).await, 2);
        assert_eq!(pool.runs_for(None).await, 2);
    }
    assert!(crate::engine::places::is_away(|| request(1)) && !crate::engine::places::is_away(|| request(2)));
    assert!(pool.cleaned().is_empty());

    pool.kept.over(74_002);
    pool.kept.over(74_001);
    pool.settles().await;
    assert_eq!(pool.cleaned(), [1]);
    assert!(!pool.kept.any() && held::held_here() == 0 && !crate::engine::places::is_away(|| request(1)));
    assert_eq!(pool.runs(request(3), "SELECT * FROM a").await, 1, "it is one like all the others");
}

/// What the pools were made anew with is still known : what is on a connection does not hang on them.
#[tokio::test]
async fn a_pool_which_is_made_anew_goes_on_with_what_was_left() {
    let all = KeptOf::<&str, Numbers>::default();
    let made = |of| {
        let pool = Numbers { kept: all.of(of), permits: Semaphore0(Semaphore::new(3)), ..Numbers::default() };
        Arc::new(pool)
    };
    let (first, again, other) = (made("one"), made("one"), made("two"));
    first.runs(request(1), TABLE).await;
    assert_eq!(again.runs(request(1), "SELECT * FROM a").await, 1);
    assert_eq!(again.made.load(Ordering::Relaxed), 0);
    other.runs(request(1), "SELECT * FROM a").await;
    assert_eq!(other.made.load(Ordering::Relaxed), 1, "it is to another database");
    assert!(all.can_be_over(1) && !all.can_be_over(2));
    all.over(1);
    first.settles().await;
    assert_eq!((first.cleaned(), again.cleaned()), (vec![], vec![1]), "the pool it was given to last has it");
    assert!(!all.can_be_over(1));
    drop((first, again, other));
    all.sweep(Duration::from_secs(600));
    assert!(all.0.lock().is_empty());
}

#[tokio::test]
async fn what_fails_can_have_left_all_it_makes() {
    let pool = Numbers::of(5);
    let does = pg_things::done_by("CREATE TEMP TABLE a (id int); SELECT 1; DROP TABLE a").expect("it makes one");
    for (is_done, is_left) in [(true, false), (false, true)] {
        let (place, mut connection) = pool.begins(request(1), "SELECT 1").await;
        pool.kept.left(&mut connection.carried, request(1), &does, is_done);
        assert_eq!(connection.carried.is_nothing(), !is_left);
        drop((place, connection));
    }
    // (Its connection is lost.)
    assert_eq!(held::held_here(), 0);
    pool.kept.sweep(Duration::from_secs(600));
    assert!(!pool.kept.any());
}

/// The pool can have no connection more : a statement runs on one of others as long as nothing is in its way there.
#[tokio::test]
async fn a_full_pool_shares_a_connection_where_nothing_is_in_the_way() {
    let pool = Numbers::of(1);
    pool.runs(request(1), TABLE).await;
    for text in ["SELECT * FROM b", "SELECT pg_advisory_unlock(7)"] {
        assert_eq!(pool.runs(request(2), text).await, 1, "{text}");
    }
    assert_eq!(pool.runs_for(request(2)).await, 1);
    assert!(pool.cleaned().is_empty());

    // What would find the table of the other one waits until that request is over.
    let mut waits = Box::pin(pool.runs(request(2), "SELECT * FROM A"));
    for _ in 0..20 {
        assert!(poll!(&mut waits).is_pending());
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    assert_eq!(pool.runs(request(1), "SELECT * FROM a").await, 1, "it takes no place meanwhile");
    pool.kept.over(1);
    let since = Instant::now();
    assert_eq!(waits.await, 1);
    assert!(since.elapsed() < Duration::from_millis(100));
    assert_eq!((pool.cleaned(), pool.made.load(Ordering::Relaxed)), (vec![1], 1));
}

/// Nobody waits for ever, and nobody gets what others left : there is one connection more than the pool has.
#[tokio::test]
async fn a_statement_waits_for_others_for_a_while_only() {
    for (left, text) in [
        (TABLE, "SELECT * FROM a"),
        (TABLE, "CREATE TEMP TABLE b (id int)"),
        (LOCK, LOCK),
        (LOCK, "SELECT pg_advisory_unlock(7)"),
    ] {
        let pool = Numbers::of(1);
        pool.runs(request(1), left).await;
        assert_eq!(pool.waits_for(5, pool.runs(request(2), text)).await, 2, "{left} / {text}");
        assert_eq!(pool.runs(request(1), "SELECT 1").await, 1);
        pool.kept.over(1);
        pool.kept.over(2);
    }
    let pool = Numbers::of(1);
    pool.runs(request(1), SETS).await;
    assert_eq!(pool.waits_for(5, pool.runs_for(request(2))).await, 2, "a context is there for nobody else");
    let pool = Numbers::of(2);
    pool.runs(request(1), SETS).await;
    let begun = pool.begins(request(1), "SELECT 1").await;
    let waits = pool.waits_for(60, pool.runs_for(request(1)));
    assert_eq!(waits.await, 2, "a statement which never ends keeps the others for a while only");
    pool.ends(begun, request(1), "");
}

/// A statement which needs what is on a connection waits until the one which runs there ended, and no other one does.
#[tokio::test]
async fn a_statement_waits_for_the_connection_which_has_what_it_needs() {
    let pool = Numbers::of(5);
    pool.runs(request(1), TABLE).await;
    pool.runs(request(1), LOCK).await;
    let begun = pool.begins(request(1), "SELECT 1").await;
    assert_eq!(begun.1.number, 1);
    assert_eq!(pool.runs(request(1), "SELECT * FROM b").await, 2, "it needs nothing of it");
    assert_eq!(pool.runs_for(request(1)).await, 2);
    assert_eq!(pool.runs(request(1), "CREATE TEMP TABLE a (id int)").await, 2, "it makes it itself");
    pool.kept.state.lock().waiting.clear();
    let needs = ["SELECT * FROM a", "SELECT pg_advisory_unlock(7)", LOCK];
    let mut all = Box::pin(join_all(needs.map(|text| pool.runs(request(1), text))));
    for _ in 0..20 {
        assert!(poll!(&mut all).is_pending());
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    pool.ends(begun, request(1), "");
    assert_eq!(all.await, [1, 1, 1]);
}

/// Statements which ran at the same time left something on more than one connection : each of the next ones runs where the thing is
/// which it needs.
#[tokio::test]
async fn what_is_on_two_connections_is_found_on_the_right_one() {
    let pool = Numbers::of(5);
    let begun = [pool.begins(request(1), TABLE).await, pool.begins(request(1), LOCK).await];
    let texts = [TABLE, LOCK];
    let on: Vec<u32> = begun.into_iter().zip(texts).map(|(begun, text)| pool.ends(begun, request(1), text)).collect();
    assert_eq!(on, [1, 2]);
    for _ in 0..3 {
        assert_eq!(pool.runs(request(1), "SELECT * FROM a").await, 1);
        assert_eq!(pool.runs(request(1), "SELECT pg_advisory_unlock(7)").await, 2);
    }
    // The other one is free, and is not what the statement waits for.
    let begun = pool.begins(request(1), "SELECT * FROM a").await;
    let mut waits = Box::pin(pool.runs(request(1), "SELECT * FROM a"));
    for _ in 0..5 {
        assert!(poll!(&mut waits).is_pending());
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    assert_eq!(pool.runs(request(1), "SELECT 1").await, 2);
    pool.ends(begun, request(1), "");
    assert_eq!(waits.await, 1);
    pool.kept.over(1);
    pool.settles().await;
    let mut cleaned = pool.cleaned();
    cleaned.sort_unstable();
    assert_eq!(cleaned, [1, 2]);
    assert!(!pool.kept.any() && held::held_here() == 0);
}

/// The context of a session is for every statement of the request, and no text says so.
#[tokio::test]
async fn every_statement_of_a_request_waits_for_its_context() {
    let pool = Numbers::of(5);
    pool.runs(request(1), SETS).await;
    let begun = pool.begins(request(1), "SELECT 1").await;
    let mut all = Box::pin(join_all([pool.runs_for(request(1)), pool.runs_for(request(1))]));
    let mut long = Box::pin(pool.takes(request(1), None, true));
    for _ in 0..20 {
        assert!(poll!(&mut all).is_pending() && poll!(&mut long).is_pending());
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    assert_eq!(pool.runs_for(request(2)).await, 2);
    pool.ends(begun, request(1), "");
    let begun = long.await;
    assert_eq!(begun.1.number, 1);
    // (Whoever reads the rows is told that others wait.)
    let wanted = begun.1.carried.wanted(request(1)).expect("others can wait for it");
    assert!(begun.1.carried.wanted(request(2)).is_none());
    assert!(poll!(&mut all).is_pending());
    tokio::time::timeout(Duration::from_secs(1), wanted.is_wanted()).await.expect("they do");
    pool.ends(begun, request(1), "");
    assert_eq!(all.await, [1, 1]);
    assert!(tokio::time::timeout(Duration::from_secs(1), wanted.is_wanted()).await.is_err(), "nobody waits any more");
}

/// While the rows of a statement are read, others can need what is on the connection : it runs on another one when it can.
#[tokio::test]
async fn the_rows_of_a_stream_are_read_on_another_connection() {
    let pool = Numbers::of(2);
    pool.runs(request(1), TABLE).await;
    let long = pool.takes(request(1), None, true).await;
    assert_eq!(long.1.number, 2);
    assert!(long.1.carried.wanted(request(1)).is_none());
    pool.ends(long, request(1), "");
    let pool = Numbers::of(1);
    pool.runs(request(1), TABLE).await;
    assert_eq!(pool.takes(request(1), None, true).await.1.number, 1, "there is no other one");
}

/// Many people can be one outside caller. What one of their texts left is there for the next one, and nobody waits for it
/// who does not say that it is needed.
#[tokio::test]
async fn what_an_outside_caller_left_gives_way() {
    let pool = Numbers::of(2);
    pool.runs(caller(9, 1), TABLE).await;
    assert_eq!(pool.runs(caller(9, 2), "SELECT * FROM a").await, 1, "another request of the caller");
    assert_eq!(pool.runs(caller(8, 3), "SELECT * FROM a").await, 2);
    pool.kept.over(1);
    pool.kept.over(2);
    pool.settles().await;
    assert!(pool.cleaned().is_empty(), "nobody knows whether the caller is done");

    // The other connection is taken : the one of the caller is there for others, with nothing on it.
    let begun = pool.begins(request(4), "SELECT 1").await;
    assert_eq!(pool.runs(request(5), "SELECT * FROM b").await, 1);
    assert!(pool.cleaned().is_empty(), "it is in the way of nobody");
    assert_eq!(pool.runs(request(5), "SELECT * FROM a").await, 1);
    assert_eq!(pool.cleaned(), [1]);
    pool.ends(begun, request(4), "");

    let pool = Numbers::of(3);
    pool.runs(caller(9, 1), SETS).await;
    let begun = pool.begins(caller(9, 1), "SELECT 1").await;
    assert_eq!(begun.1.number, 1);
    assert_eq!(pool.runs(caller(9, 2), "SELECT 1").await, 2);
    assert_eq!(pool.runs(caller(9, 2), SETS).await, 2, "it says itself what it needs");
    assert_eq!(pool.runs(caller(9, 3), "needs a context").await, 2);
    pool.ends(begun, caller(9, 1), "");
    assert_eq!(pool.runs_for(request(5)).await, 3);
}

/// What the hooks of a request left is not there for the other requests of who sent it.
#[tokio::test]
async fn a_connection_of_two_is_for_nobody_else() {
    let pool = Numbers::of(5);
    pool.runs(request(1), SETS).await;
    pool.runs(caller(9, 1), TABLE).await;
    assert_eq!(pool.runs(caller(9, 1), "SELECT * FROM a").await, 1);
    assert_eq!(pool.runs(caller(9, 2), "SELECT * FROM b").await, 2, "the context there is the one of another request");
    pool.kept.over(1);
    assert_eq!(pool.runs(caller(9, 2), "SELECT * FROM a").await, 1);
}

#[tokio::test]
async fn what_nobody_left_is_taken_off_at_once() {
    let pool = Numbers::of(5);
    pool.runs(None, TABLE).await;
    pool.settles().await;
    assert_eq!(pool.cleaned(), [1]);
    assert!(!pool.kept.any() && held::held_here() == 0);
    assert_eq!(pool.runs(request(1), "SELECT * FROM a").await, 1);
}

/// A request can be over while a statement of it still runs : what is on that connection goes once it ended.
#[tokio::test]
async fn what_ends_later_is_taken_off_then() {
    let pool = Numbers::of(5);
    pool.runs(request(1), TABLE).await;
    let begun = pool.begins(request(1), "SELECT * FROM a").await;
    pool.kept.over(1);
    pool.settles().await;
    assert!(pool.cleaned().is_empty() && held::held_here() == 1);
    pool.ends(begun, request(1), "");
    pool.settles().await;
    assert_eq!(pool.cleaned(), [1]);
    assert!(!pool.kept.any() && held::held_here() == 0);
}

/// Where nobody hears the end of a request, and for an outside caller, time says it.
#[tokio::test]
async fn what_nobody_comes_back_for_is_taken_off() {
    let unused = Duration::from_secs(600);
    let pool = Numbers::of(5);
    pool.runs(request(1), TABLE).await;
    pool.runs(request(2), TABLE).await;
    pool.runs(caller(9, 3), TABLE).await;
    assert!(pool.kept.can_be_over(1) && !pool.kept.can_be_over(7));
    assert!(pool.kept.sweep(unused));
    tests_let_pass(61);
    // (More of it came.)
    assert!(pool.kept.can_be_over(2));
    pool.runs(request(2), "SELECT * FROM a").await;
    assert!(pool.kept.sweep(unused));
    pool.settles().await;
    assert_eq!(pool.cleaned(), [1]);
    tests_let_pass(600);
    pool.kept.sweep(unused);
    pool.settles().await;
    let mut cleaned = pool.cleaned();
    cleaned.sort_unstable();
    assert_eq!(cleaned, [1, 2, 3]);
    assert!(!pool.kept.any() && held::held_here() == 0);
}

#[tokio::test]
async fn connections_which_wait_can_be_closed() {
    let pool = Numbers::of(5);
    pool.runs(request(1), TABLE).await;
    pool.runs(request(2), TABLE).await;
    pool.kept.close(|connection, gives_way| !gives_way && connection.number == 1);
    assert_eq!(pool.runs(request(2), "SELECT * FROM a").await, 2);
    assert_eq!(pool.runs(request(1), "SELECT * FROM a").await, 3, "what was there is gone");
    // (The pools are made anew : a request goes on with what it left.)
    let all = KeptOf::<&str, Numbers>(Mutex::new([("one", Arc::clone(&pool.kept))].into_iter().collect()));
    pool.runs(caller(9, 3), TABLE).await;
    all.retire();
    assert_eq!(pool.runs(request(2), "SELECT * FROM a").await, 2);
    assert_eq!(pool.runs(caller(9, 3), "SELECT * FROM a").await, 4);
    // The ones nothing used for long are closed as well.
    assert!(!pool.kept.sweep(Duration::ZERO) && held::held_here() == 0);
}

/// Once a statement of the same sender waits, the rows which are left are read at once.
#[tokio::test]
async fn rows_are_read_ahead_once_somebody_waits() {
    struct Told(tokio::sync::watch::Receiver<bool>);
    impl IsWanted for Told {
        async fn is_wanted(&self) {
            let _ = self.0.clone().wait_for(|is| *is).await;
        }
    }
    let (feed, read) = rows::channel();
    let (tell, told) = tokio::sync::watch::channel(false);
    let given = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&given);
    tokio::spawn(async move {
        for bunch in 0..5 {
            let Some(place) = feed.turn().await else { return };
            place.give(vec![Bson::Int32(bunch); if bunch < 4 { rows::BUNCH } else { 1 }]);
            count.fetch_add(1, Ordering::Relaxed);
        }
    });
    let mut bunches = hurried(read, Told(told));
    let settles = || async {
        for _ in 0..50 {
            tokio::task::yield_now().await;
        }
    };
    settles().await;
    assert!(given.load(Ordering::Relaxed) < 5, "nobody asked for more");
    tell.send(true).expect("it listens");
    settles().await;
    assert_eq!(given.load(Ordering::Relaxed), 5);
    for bunch in 0..5 {
        let rows = bunches.next().await.expect("rows");
        assert_eq!((rows.len(), &rows[0]), (if bunch < 4 { rows::BUNCH } else { 1 }, &Bson::Int32(bunch)));
    }
    assert!(bunches.next().await.expect("the end").is_empty());
}
