//! Where a statement somebody wrote runs (`executeQuery`, `execute-plain-query`, a script of the SQL page), on the
//! connections of a pool.
//!
//! A connection stays where a statement went : in another database (`USE two` of MySQL and MariaDB), or with other settings
//! (`SET search_path TO two`, `SET ROLE` of PostgreSQL). Its pool does not take it back. Whoever got it next would run their
//! statements in the database of somebody else, and write into its tables. So a connection is taken to where a statement
//! belongs before the statement runs :
//!
//! - One of code runs where an earlier one of the same request went, on whichever connection it runs ([`Places`]).
//! - One an outside caller wrote (`execute-plain-query`) runs where this caller left the connection it runs on
//!   ([`OfCaller`]). (They are not taken there on another connection : all who call through one address can be one caller
//!   here.)
//! - Any other one runs at home : where a new connection of the pool begins.
//!
//! As long as nobody goes anywhere, nothing is sent for this and nothing is waited for. How a driver knows where its
//! connections are, and takes them somewhere, is its own : [`super::mysql_places`], [`super::pg_settings`].

use std::hash::Hash;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use parking_lot::{Mutex, RwLock};

use super::Used;
use crate::request::Sender;

/// Once so many requests went somewhere, the ones are looked for which are over.
const MANY: usize = 1000;

/// Where a connection can be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Place {
    /// Where a new connection of its pool begins.
    Home,
    /// In another database, by its name ; with other settings, by a text which says them.
    In(Arc<str>),
    /// In no database : the one it was in is gone (`DROP DATABASE two` of MySQL). With settings nobody knows.
    Nowhere,
}

/// Who is not at home at the moment, in this process : the number of a request or of a caller, and in how many places it is
/// known.
static AWAY: LazyLock<RwLock<crate::FastMap<u64, usize>>> = LazyLock::new(RwLock::default);
/// Whether anybody is. (Nobody waits for the others then.)
static ANYBODY: AtomicBool = AtomicBool::new(false);

/// Somebody is not at home, as long as this is there.
#[derive(Debug)]
pub(super) struct Away(u64);

impl Away {
    pub(super) fn new(who: u64) -> Self {
        let mut away = AWAY.write();
        *away.entry(who).or_default() += 1;
        ANYBODY.store(true, Ordering::Release);
        Self(who)
    }
}

impl Drop for Away {
    fn drop(&mut self) {
        let mut away = AWAY.write();
        if let Some(times) = away.get_mut(&self.0) {
            *times -= 1;
            if *times == 0 {
                away.remove(&self.0);
            }
        }
        ANYBODY.store(!away.is_empty(), Ordering::Release);
    }
}

/// Whether statements of anybody run elsewhere than the ones of others.
pub(crate) fn is_anybody_away() -> bool {
    ANYBODY.load(Ordering::Acquire)
}

/// Whether statements of a sender run elsewhere than the ones of others, on some connection. What they read is not what others
/// read then : no kept answer is one for them, and theirs is kept for nobody.
pub(crate) fn is_away(sender: impl FnOnce() -> Option<Sender>) -> bool {
    is_anybody_away()
        && sender().is_some_and(|sender| {
            let away = AWAY.read();
            away.contains_key(&sender.request) || sender.caller.is_some_and(|caller| away.contains_key(&caller))
        })
}

/// An outside caller who went somewhere on a connection.
#[derive(Debug, Clone)]
pub(super) struct Left {
    caller: u64,
    place: Place,
    _is_away: Arc<Away>,
}

/// The outside caller who went somewhere on a connection last, and where : their next statements on it run there, also when
/// others used it meanwhile.
pub(super) type OfCaller = Option<Left>;

/// Where the statements of the requests run which are not at home, by the number of the request.
#[derive(Debug)]
struct Requests {
    places: crate::FastMap<u64, (Place, Used, Away)>,
    /// With how many of them the ones are looked for again which are over.
    many: usize,
}

/// The places of the statements of all the pools to one kind of database, by what a pool is found by. Every pool is made anew when
/// an instance is saved, or a table through the admin panel : the next statements of a request which is on its way then run where
/// the ones before went.
#[derive(Debug)]
pub(super) struct PlacesOf<K> {
    pools: Mutex<crate::FastMap<K, Arc<Places>>>,
    unused: Duration,
}

impl<K: Eq + Hash> Default for PlacesOf<K> {
    fn default() -> Self {
        Self::new(Duration::ZERO)
    }
}

impl<K: Eq + Hash> PlacesOf<K> {
    pub(super) fn new(unused: Duration) -> Self {
        Self { pools: Mutex::default(), unused }
    }

    /// The ones of a pool which is made.
    pub(super) fn of(&self, pool: K) -> Arc<Places> {
        let mut pools = self.pools.lock();
        Arc::clone(pools.entry(pool).or_insert_with(|| Arc::new(Places::new(self.unused))))
    }

    /// The requests go which sent nothing for a while, and the pools which are gone once no request is known there.
    pub(super) fn sweep(&self) {
        self.pools.lock().retain(|_, places| places.sweep() || Arc::strong_count(places) > 1);
    }
}

/// The places of the statements of one pool.
#[derive(Debug)]
pub(super) struct Places {
    requests: RwLock<Requests>,
    /// Whether any request is not at home. (Nobody waits for the others then.)
    any: AtomicBool,
    /// How long the place of a request is known after its last statement : as long as a connection which nothing uses is open.
    unused: Duration,
}

impl Places {
    pub(super) fn new(unused: Duration) -> Self {
        let requests = RwLock::new(Requests { places: crate::FastMap::default(), many: MANY });
        Self { requests, any: AtomicBool::new(false), unused }
    }

    /// Where a statement of `sender` runs, on a connection which carries `of_caller`.
    pub(super) fn belongs(&self, of_caller: Option<&Left>, sender: Option<Sender>) -> Place {
        let Some(sender) = sender else { return Place::Home };
        if let Some(place) = self.of_request(sender.request) {
            return place;
        }
        match of_caller {
            Some(left) if sender.caller == Some(left.caller) => left.place.clone(),
            _ => Place::Home,
        }
    }

    /// A statement of `sender` went to `place`, on a connection which carries `of_caller` : the next ones run there.
    pub(super) fn sent(&self, of_caller: &mut OfCaller, sender: Sender, place: Place) {
        if let Some(caller) = sender.caller {
            if place != Place::Home {
                *of_caller = Some(Left { caller, place: place.clone(), _is_away: Arc::new(Away::new(caller)) });
            } else if of_caller.as_ref().is_some_and(|before| before.caller == caller) {
                *of_caller = None;
            }
        }
        self.went(sender.request, place);
    }

    fn of_request(&self, request: u64) -> Option<Place> {
        if !self.any.load(Ordering::Acquire) {
            return None;
        }
        let requests = self.requests.read();
        let (place, used, _) = requests.places.get(&request)?;
        used.now();
        Some(place.clone())
    }

    /// Forgets the requests which sent nothing for a while. Whether any is left.
    fn sweep(&self) -> bool {
        if !self.any.load(Ordering::Acquire) {
            return false;
        }
        let mut requests = self.requests.write();
        requests.places.retain(|_, (_, used, _)| !used.unused_for(self.unused));
        self.any.store(!requests.places.is_empty(), Ordering::Release);
        !requests.places.is_empty()
    }

    /// A statement of a request went to `place`.
    pub(super) fn went(&self, request: u64, place: Place) {
        let mut requests = self.requests.write();
        if place == Place::Home {
            requests.places.remove(&request);
        } else {
            if requests.places.len() >= requests.many {
                requests.places.retain(|_, (_, used, _)| !used.unused_for(self.unused));
                requests.many = MANY.max(requests.places.len() * 2);
            }
            requests.places.insert(request, (place, Used::now_used(), Away::new(request)));
        }
        self.any.store(!requests.places.is_empty(), Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The place of a request is known while its statements come. The ones of requests which are over do not pile up.
    #[test]
    fn the_places_of_requests_which_are_over_go() {
        let many = u64::try_from(MANY).expect("a number");
        let (two, three) = (Place::In("two".into()), Place::In("three".into()));

        let places = Places::new(Duration::from_secs(600));
        assert_eq!(places.of_request(1), None);
        places.went(1, two.clone());
        places.went(2, three.clone());
        assert_eq!((places.of_request(1), places.of_request(2)), (Some(two.clone()), Some(three)));
        places.went(2, Place::Home);
        assert_eq!((places.of_request(1), places.of_request(2)), (Some(two.clone()), None));
        // None of these is over.
        for request in 10..10 + 3 * many {
            places.went(request, two.clone());
        }
        assert_eq!(places.requests.read().places.len(), 3 * MANY + 1);
        assert_eq!(places.of_request(1), Some(two.clone()));
        places.went(1, Place::Home);
        for request in 10..10 + 3 * many {
            places.went(request, Place::Home);
        }
        assert!(!places.any.load(Ordering::Acquire));

        // Each of these is over at once.
        let places = Places::new(Duration::ZERO);
        for request in 0..5 * many {
            places.went(request, two.clone());
            assert_eq!(places.of_request(request), Some(two.clone()));
        }
        assert!(places.requests.read().places.len() <= MANY);
    }

    /// A pool which is made anew knows where the requests went on the one before. What nobody needs any more is forgotten.
    #[test]
    fn the_places_of_a_pool_outlive_it() {
        let unused = Duration::from_secs(600);
        let two = || Place::In("two".into());
        let places = PlacesOf::new(unused);
        let first = places.of("one");
        first.went(1, two());
        assert_eq!(places.of("other").of_request(1), None, "that is another pool");
        // The pool is gone, and a statement of the request comes.
        drop(first);
        places.sweep();
        assert_eq!(places.pools.lock().keys().copied().collect::<Vec<_>>(), ["one"]);
        assert_eq!(places.of("one").of_request(1), Some(two()));
        // One which has a pool stays, whether anybody is known there or not.
        let again = places.of("one");
        super::super::tests_let_pass(unused.as_secs() + 1);
        places.sweep();
        assert_eq!((again.of_request(1), places.pools.lock().len()), (None, 1));
        drop(again);
        places.sweep();
        assert!(places.pools.lock().is_empty());
    }

    /// Who went elsewhere is known until they are back, or nothing of them is left : a request by its number, a caller as long
    /// as a connection says where they left it.
    #[test]
    fn who_is_elsewhere_is_known_until_they_are_back() {
        // (Other tests of this process are elsewhere as well : the numbers are the ones of this one.)
        let [one, other, caller, other_caller] = [1, 2, 3, 4].map(|number| u64::MAX - 7_000_000 - number);
        let is = |request: u64, caller: Option<u64>| is_away(|| Some(Sender { request, caller }));
        let two = || Place::In("two".into());
        assert!(!is(one, None) && !is_away(|| None));

        // A request, in one pool and in another one.
        let (places, more) = (Places::new(Duration::from_secs(600)), Places::new(Duration::from_secs(600)));
        places.went(one, two());
        places.went(one, Place::In("three".into()));
        more.went(one, two());
        assert!(is(one, None) && is(one, Some(caller)) && !is(other, Some(caller)));
        places.went(one, Place::Home);
        assert!(is(one, None), "it is still elsewhere in the other pool");
        drop(more);
        assert!(!is(one, None), "the pool is gone");
        places.went(one, Place::Nowhere);
        assert!(is(one, None));
        drop(places);
        assert!(!is(one, None));

        // One which is over is forgotten with its place.
        let places = Places::new(Duration::ZERO);
        places.went(one, two());
        for request in 0..=u64::try_from(MANY).expect("a number") {
            places.went(u64::MAX - 8_000_000 - request, two());
        }
        assert!(!is(one, None));

        // A caller, by whichever request, while a connection says where they left it.
        let places = Places::new(Duration::from_secs(600));
        let of = |request: u64, caller: u64| Sender { request, caller: Some(caller) };
        let mut connection: OfCaller = None;
        places.sent(&mut connection, of(one, caller), two());
        places.went(one, Place::Home);
        assert!(is(other, Some(caller)) && !is(other, Some(other_caller)) && !is(other, None));
        assert_eq!(places.belongs(connection.as_ref(), Some(of(other, caller))), two());
        assert_eq!(places.belongs(connection.as_ref(), Some(of(other, other_caller))), Place::Home);
        // (The connection is told what it was told before : for a moment there are two of it.)
        let told_again = connection.clone();
        connection = None;
        assert!(is(other, Some(caller)));
        connection = connection.or(told_again);
        // Somebody else goes elsewhere on it : nothing says any more where the first one left it.
        places.sent(&mut connection, of(one, other_caller), two());
        places.went(one, Place::Home);
        assert!(!is(other, Some(caller)) && is(other, Some(other_caller)));
        // The first one comes home on it, which is nothing to the other one.
        places.sent(&mut connection, of(one, caller), Place::Home);
        assert!(is(other, Some(other_caller)));
        places.sent(&mut connection, of(one, other_caller), Place::Home);
        assert!(!is(other, Some(other_caller)) && connection.is_none());
        // A connection which is closed says nothing any more.
        places.sent(&mut connection, of(one, caller), two());
        places.went(one, Place::Home);
        assert!(is(other, Some(caller)));
        drop(connection);
        assert!(!is(other, Some(caller)));
    }
}
