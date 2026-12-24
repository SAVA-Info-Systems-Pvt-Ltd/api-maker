//! The connections which are somebody's, on a pool whose connections are numbers.

use futures_util::future::join_all;
use tokio::sync::Semaphore;

use super::super::tests_let_pass;
use super::super::things::{Carried, Cleaned, Kept};
use super::*;

/// How long it is waited for what does not come.
const SHORT: Duration = Duration::from_millis(30);
/// How long it is waited for what comes.
const LONG: Duration = Duration::from_secs(10);
/// More than the time between two looks for what nobody ends.
const LOOK: Duration = Duration::from_millis(1300);

#[derive(Debug)]
struct Numbers {
    /// The database it is to.
    of: &'static str,
    held: Arc<Held<Self>>,
    kept: Arc<Kept<Self>>,
    permits: Semaphore,
    /// The connections which were rolled back, and whose they were.
    back: Mutex<Vec<(u32, Sender)>>,
}

/// (Nobody leaves anything on these.)
impl Lends for Numbers {
    type Connection = u32;
    const KIND: am_ddl::Kind = am_ddl::Kind::PostgreSql;

    fn kept(&self) -> &Arc<Kept<Self>> {
        &self.kept
    }

    fn permits(&self) -> &Semaphore {
        &self.permits
    }

    fn takes_idle(&self) -> Option<u32> {
        None
    }

    fn carried(_connection: &mut u32) -> &mut Carried {
        unreachable!("nothing is on it")
    }

    fn needed_by(_text: &str) -> u8 {
        0
    }

    fn cleans(self: Arc<Self>, _connection: u32, _runtime: Option<Handle>, _done: Cleaned<Self>) {}

    fn closes(_connection: u32) {}
}

impl Keeps for Numbers {
    fn held(&self) -> &Arc<Held<Self>> {
        &self.held
    }

    fn is_like(&self, other: &Self) -> bool {
        self.of == other.of
    }

    fn takes_back(self: Arc<Self>, connection: u32, sender: Sender) -> BoxFuture<'static, ()> {
        Box::pin(async move { self.back.lock().push((connection, sender)) })
    }
}

impl Numbers {
    fn of(of: &'static str, connections: usize) -> Arc<Self> {
        Self::beside(of, connections, &Arc::new(Held::new(Duration::from_secs(1000))))
    }

    fn beside(of: &'static str, connections: usize, held: &Arc<Held<Self>>) -> Arc<Self> {
        let permits = Semaphore::new(connections);
        Arc::new(Self { of, held: Arc::clone(held), kept: Arc::default(), permits, back: Mutex::default() })
    }

    fn free(&self) -> usize {
        self.permits.available_permits()
    }

    fn back(&self) -> Vec<u32> {
        self.back.lock().iter().map(|(connection, _)| *connection).collect()
    }

    /// A statement of a sender opened a transaction on a connection, and left it open.
    async fn keeps(self: &Arc<Self>, sender: Sender, connection: u32) {
        let place = self.permits.acquire().await.expect("a place");
        self.held.keep(self, sender, connection, place);
    }

    async fn place(&self, sender: Sender, sql: &str) -> Outcome<PlaceOf<'_, Self>> {
        tokio::time::timeout(LONG, of(self, Some(sender), sql)).await.expect("it does not wait")
    }

    /// The turn of a statement on the connection of its sender.
    async fn turn(&self, sender: Sender) -> (Turn<Self>, u32) {
        match self.place(sender, "SELECT 1").await {
            Ok(PlaceOf::Theirs(theirs)) => *theirs,
            other => panic!("it is not theirs : {other:?}"),
        }
    }

    /// Which connection a statement runs on, which leaves everything as it was.
    async fn runs(&self, sender: Sender, sql: &str) -> String {
        match self.place(sender, sql).await {
            Ok(PlaceOf::Theirs(theirs)) => {
                let (turn, connection) = *theirs;
                turn.stays(connection);
                connection.to_string()
            }
            Ok(PlaceOf::Any(..)) => "any".to_owned(),
            Err(Thrown::Exception(why)) => why.message,
            Err(why) => panic!("{why:?}"),
        }
    }

    /// Waits until so many connections were rolled back.
    async fn takes(&self, many: usize) -> Vec<u32> {
        let all = async {
            while self.back().len() < many {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        };
        tokio::time::timeout(LONG, all).await.expect("they come back");
        self.back()
    }
}

async fn of<'a>(pool: &'a Numbers, sender: Option<Sender>, sql: &str) -> Outcome<PlaceOf<'a, Numbers>> {
    place_of(pool, Statement { sender, sql, written: None, is_long: false }).await
}

fn request(number: u64) -> Sender {
    Sender { request: number, caller: None }
}

fn caller(number: u64, request: u64) -> Sender {
    Sender { request, caller: Some(number) }
}

#[tokio::test]
async fn a_connection_is_whose_transaction_is_open_on_it() {
    let pool = Numbers::of("one", 3);
    pool.keeps(request(1), 7).await;
    pool.keeps(caller(9, 4), 8).await;
    assert_eq!(pool.free(), 1, "each has its place");
    let again = Numbers::beside("one", 3, &pool.held);
    let other = Numbers::beside("two", 3, &pool.held);
    for _ in 0..2 {
        assert_eq!(pool.runs(request(1), "SELECT 1").await, "7");
        assert_eq!(again.runs(request(1), "SELECT 1").await, "7", "the pools were made anew");
        assert_eq!(other.runs(request(1), "SELECT 1").await, "any", "it is to another database");
        assert_eq!(pool.runs(request(2), "SELECT 1").await, "any");
        assert_eq!(pool.runs(caller(9, 5), "SELECT 1").await, "8", "another request of the caller");
        assert_eq!(pool.runs(request(4), "SELECT 1").await, "any", "its code is not who called it");
        assert_eq!(pool.runs(caller(1, 6), "SELECT 1").await, "any", "a caller is no request");
        assert_eq!(pool.runs(caller(9, 1), "SELECT 1").await, "7", "what the hooks of the request opened comes first");
        assert!(matches!(of(&pool, None, "SELECT 1").await, Ok(PlaceOf::Any(..))), "nobody has none");
    }
    assert!(pool.held.has(&pool, request(1)) && !pool.held.has(&other, request(1)));
    assert!(!pool.held.has(&pool, request(2)));
    assert!(pool.back().is_empty() && again.back().is_empty());
    assert_eq!((pool.free(), again.free(), other.free()), (1, 3, 3));
}

#[tokio::test]
async fn the_statements_of_a_request_run_one_after_the_other() {
    let pool = Numbers::of("one", 2);
    pool.keeps(request(1), 7).await;
    let running = AtomicUsize::new(0);
    let all = (0..40).map(async |_| {
        let (turn, connection) = pool.turn(request(1)).await;
        assert_eq!(running.fetch_add(1, Ordering::SeqCst), 0, "another one runs on it");
        tokio::task::yield_now().await;
        running.fetch_sub(1, Ordering::SeqCst);
        turn.stays(connection);
    });
    join_all(all).await;
    // One which is given up while it waits takes no turn with it.
    let (turn, connection) = pool.turn(request(1)).await;
    let mut waiting: Vec<_> = (0..3).map(|_| Box::pin(of(&pool, Some(request(1)), "SELECT 1"))).collect();
    for waits in &mut waiting {
        assert!(tokio::time::timeout(SHORT, waits).await.is_err(), "it waits for the one before it");
    }
    drop(waiting.remove(0));
    turn.stays(connection);
    assert_eq!(pool.runs(request(1), "SELECT 1").await, "7");
}

#[tokio::test]
async fn a_statement_of_a_caller_waits_for_none_of_another_one_of_theirs() {
    let pool = Numbers::of("one", 2);
    pool.keeps(caller(9, 1), 7).await;
    let (turn, connection) = pool.turn(caller(9, 2)).await;
    assert_eq!(pool.runs(caller(9, 3), "SELECT 1").await, "any");
    turn.stays(connection);
    assert_eq!(pool.runs(caller(9, 3), "SELECT 1").await, "7");
}

#[tokio::test]
async fn who_ended_a_transaction_goes_on_on_any_connection() {
    let pool = Numbers::of("one", 2);
    pool.keeps(request(1), 7).await;
    let (mut turn, _) = pool.turn(request(1)).await;
    let mut waits = Box::pin(pool.runs(request(1), "SELECT 1"));
    assert!(tokio::time::timeout(SHORT, &mut waits).await.is_err(), "it waits for the one before it");
    turn.is_over();
    drop(turn);
    assert_eq!(waits.await, "any", "it was sent for a transaction which is ended, and is told nothing");
    assert_eq!(pool.runs(request(1), "SELECT 1").await, "any");
    assert!(!pool.held.has(&pool, request(1)));
    assert_eq!((pool.free(), pool.back().len()), (2, 0));
}

#[tokio::test]
async fn who_lost_a_transaction_is_told_once() {
    let pool = Numbers::of("one", 2);
    let told = "The transaction this statement belongs to was rolled back : its connection to the database is lost.";
    // A statement which is given up half way takes its connection with it.
    pool.keeps(request(1), 7).await;
    drop(pool.turn(request(1)).await);
    assert_eq!(pool.free(), 2);
    assert!(!pool.held.has(&pool, request(1)));
    assert_eq!(pool.runs(request(1), "INSERT INTO a VALUES (1)").await, told);
    assert_eq!(pool.runs(request(1), "INSERT INTO a VALUES (1)").await, "any");
    // Who begins again, or gives it up, misses nothing.
    for sql in ["ROLLBACK", " begin;", "START TRANSACTION", "abort"] {
        pool.keeps(request(1), 7).await;
        drop(pool.turn(request(1)).await);
        assert_eq!(pool.runs(request(1), sql).await, "any", "{sql}");
        assert_eq!(pool.runs(request(1), "INSERT INTO a VALUES (1)").await, "any", "after {sql}");
    }
    assert_eq!((pool.free(), pool.back().len()), (2, 0), "nothing of it is left to roll back");
}

#[tokio::test]
async fn what_a_request_left_open_is_rolled_back_once_it_is_over() {
    let pool = Numbers::of("one", 3);
    pool.keeps(request(1), 7).await;
    pool.keeps(request(1), 8).await;
    pool.keeps(request(2), 9).await;
    pool.held.over(3);
    assert_eq!(pool.runs(request(1), "SELECT 1").await, "8", "the transaction which was opened last");
    pool.held.over(1);
    assert_eq!(pool.takes(2).await, [7, 8]);
    assert_eq!(pool.runs(request(1), "SELECT 1").await, "any", "another one with this id is another one");
    // One which runs is not disturbed.
    let (turn, connection) = pool.turn(request(2)).await;
    let mut waits = Box::pin(pool.runs(request(2), "SELECT 1"));
    assert!(tokio::time::timeout(SHORT, &mut waits).await.is_err(), "it waits for the one before it");
    pool.held.over(2);
    let told = "The transaction this statement belongs to was rolled back : the request which opened it is over.";
    assert_eq!(waits.await, told);
    assert_eq!(pool.free(), 2);
    turn.stays(connection);
    assert_eq!(pool.takes(3).await, [7, 8, 9]);
    tokio::time::sleep(SHORT).await;
    assert_eq!(pool.free(), 3);
}

/// Code can send its `BEGIN` and more at the same time, and have more statements than the pool has places.
#[tokio::test]
async fn a_statement_which_waits_for_a_place_finds_what_was_opened_meanwhile() {
    let pool = Numbers::of("one", 1);
    let place = pool.permits.acquire().await.expect("a place");
    let all = join_all((0..5).map(|_| pool.runs(request(1), "SELECT 1")));
    let mut other = Box::pin(pool.runs(request(2), "SELECT 1"));
    let opens = async {
        tokio::time::sleep(SHORT).await;
        pool.held.keep(&pool, request(1), 7, place);
    };
    let (all, ()) = tokio::time::timeout(LONG, async { tokio::join!(all, opens) }).await.expect("they do not wait");
    assert_eq!(all, ["7"; 5]);
    assert!(tokio::time::timeout(SHORT, &mut other).await.is_err(), "nothing is free for others");
    pool.held.over(1);
    assert_eq!(other.await, "any");
}

#[tokio::test]
async fn a_transaction_gives_way_when_nobody_is_to_be_expected() {
    let left = "The transaction this statement belongs to was rolled back : it was left open for too long.";
    let (full, roomy) = (Numbers::of("one", 3), Numbers::of("two", 9));
    for pool in [&full, &roomy] {
        pool.keeps(request(1), 1).await;
        pool.keeps(caller(2, 0), 2).await;
        pool.keeps(request(3), 3).await;
        assert!(pool.held.can_be_over(3) && !pool.held.can_be_over(4) && !pool.held.can_be_over(2));
    }
    tests_let_pass(2);
    tokio::time::sleep(LOOK).await;
    assert!(full.back().is_empty() && roomy.back().is_empty());
    // Its pool has no connection for others.
    tests_let_pass(5);
    assert_eq!(full.takes(2).await.len(), 2);
    assert_eq!((full.free(), roomy.back().len()), (2, 0));
    assert_eq!(full.runs(caller(2, 0), "SELECT 1").await, left);
    assert_eq!(full.runs(caller(2, 0), "SELECT 1").await, "any");
    // More came of the request : it is not over.
    assert_eq!(roomy.runs(request(3), "SELECT 1").await, "3");
    tests_let_pass(70);
    tokio::time::sleep(LOOK).await;
    assert!(roomy.back().is_empty());
    assert!(roomy.held.can_be_over(3));
    tests_let_pass(70);
    assert_eq!(roomy.takes(1).await, [3]);
    // The one of a caller is not there for ever, whoever goes on in it.
    assert_eq!(roomy.runs(caller(2, 0), "SELECT 1").await, "2");
    tests_let_pass(200);
    assert_eq!(roomy.takes(2).await, [3, 2]);
    assert_eq!(roomy.runs(request(1), "SELECT 1").await, "1", "the code of a request can take its time");
    // Nobody hears of it for as long as a connection stays which nothing uses.
    tests_let_pass(1000);
    assert_eq!(roomy.takes(3).await, [3, 2, 1]);
    assert_eq!(full.takes(3).await.len(), 3);
    // What it was told for is forgotten after that time too.
    tests_let_pass(1000);
    tokio::time::sleep(LOOK).await;
    assert_eq!(roomy.runs(request(1), "SELECT 1").await, "any");
    assert!(full.held.slots.lock().is_empty() && roomy.held.slots.lock().is_empty());
    assert_eq!((full.free(), roomy.free()), (3, 9));
    tokio::time::sleep(LOOK).await;
    assert!(!roomy.held.is_watched.load(Ordering::Relaxed), "nothing is looked for when there is nothing");
}

#[tokio::test]
async fn a_script_waits_for_no_place_its_own_request_has() {
    let pool = Numbers::of("one", 2);
    pool.keeps(request(1), 7).await;
    assert!(place_beside(&*pool, Some(request(1))).await.expect("a place").is_some());
    let taken = pool.permits.acquire().await.expect("a place");
    let all_of_it = place_beside(&*pool, Some(request(1)));
    let place = tokio::time::timeout(LONG, all_of_it).await.expect("it does not wait").expect("nothing is wrong");
    assert!(place.is_none(), "none is free");
    for sender in [None, Some(request(2)), Some(caller(1, 2))] {
        let waits = tokio::time::timeout(SHORT, place_beside(&*pool, sender)).await;
        assert!(waits.is_err(), "{sender:?} waits for its place");
    }
    drop(taken);
    assert!(place_beside(&*pool, None).await.expect("a place").is_some());
}

#[tokio::test]
async fn who_hands_over_rows_comes_back_to_the_connection() {
    let pool = Numbers::of("one", 1);
    pool.keeps(request(1), 7).await;
    let (turn, connection) = pool.turn(request(1)).await;
    let later = turn.later();
    let mut waits = Box::pin(pool.turn(request(1)));
    assert!(tokio::time::timeout(SHORT, &mut waits).await.is_err(), "two have the same connection");
    turn.stays(connection);
    let (turn, connection) = waits.await;
    turn.stays(connection);
    let (mut turn, connection) = later.turn().await.expect("it is there").expect("it is open");
    assert_eq!(connection, 7);
    turn.is_over();
    drop(turn);
    assert!(matches!(later.turn().await, Ok(None)), "it was ended");
    pool.keeps(request(2), 8).await;
    let (turn, connection) = pool.turn(request(2)).await;
    let later = turn.later();
    turn.stays(connection);
    pool.held.over(2);
    assert_eq!(later.turn().await.err(), Some(GivenUp::Over));
    assert_eq!(pool.takes(1).await, [8]);
    // A place which goes with a task of its own comes back with it.
    let place = OwnPlace::of(&pool, pool.permits.acquire().await.expect("a place"));
    assert_eq!(pool.free(), 0);
    drop(place);
    assert_eq!(pool.free(), 1);
}

/// Whatever the statements of many do at the same time : no place of the pool is lost and none is made, and each connection is
/// rolled back, ended or lost once.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn no_place_is_lost_whatever_happens_at_the_same_time() {
    const PLACES: usize = 4;
    let pool = Numbers::of("one", PLACES);
    let ended = Arc::new(AtomicUsize::new(0));
    let opened = Arc::new(AtomicUsize::new(0));
    let all = (0..32_u64).map(|number| {
        let (pool, ended, opened) = (Arc::clone(&pool), Arc::clone(&ended), Arc::clone(&opened));
        tokio::spawn(async move {
            // (Any order will do, and each run has another one : what is said here holds for all of them.)
            let mut chance = u64::from(std::process::id()) + number * 7919;
            for step in 0..200_u64 {
                chance = chance.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
                let does = chance >> 60;
                let sender = if number.is_multiple_of(4) { caller(number, step) } else { request(number / 2) };
                match of(&pool, Some(sender), "SELECT 1").await {
                    Ok(PlaceOf::Any(place, _)) if does < 6 => {
                        opened.fetch_add(1, Ordering::Relaxed);
                        pool.held.keep(&pool, sender, 1, place);
                    }
                    Ok(PlaceOf::Theirs(theirs)) => {
                        let (mut turn, connection) = *theirs;
                        if does % 2 == 0 {
                            tokio::task::yield_now().await;
                        }
                        if does < 8 {
                            turn.stays(connection);
                        } else {
                            // (It ended the transaction, or its connection is lost.)
                            if does < 14 {
                                turn.is_over();
                            }
                            ended.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                    Ok(PlaceOf::Any(..)) | Err(_) => {}
                }
                if does == 15 {
                    pool.held.over(number / 2);
                }
            }
            pool.held.over(number / 2);
        })
    });
    for done in tokio::time::timeout(LONG * 3, join_all(all)).await.expect("nobody waits for ever") {
        done.expect("it ran");
    }
    for number in 0..32 {
        pool.held.over(number);
        // (A caller's stays : theirs is ended by themself.)
        while let Ok(Some((mut turn, _))) = pool.held.turn_of(&pool, caller(number, 1000)).await {
            turn.is_over();
            ended.fetch_add(1, Ordering::Relaxed);
        }
    }
    let is_all_back = async {
        while pool.back().len() + ended.load(Ordering::Relaxed) < opened.load(Ordering::Relaxed) || pool.free() < PLACES
        {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    let waited = tokio::time::timeout(LONG, is_all_back).await;
    let (back, ended, opened) = (pool.back().len(), ended.load(Ordering::Relaxed), opened.load(Ordering::Relaxed));
    assert!(waited.is_ok(), "{opened} were opened, {ended} ended, {back} rolled back, {} are free", pool.free());
    assert_eq!((back + ended, pool.free()), (opened, PLACES));
    assert!(opened > 100, "{opened}");
}
