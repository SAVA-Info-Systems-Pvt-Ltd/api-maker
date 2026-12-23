//! What a process knows by itself, so that it asks Redis no more than it has to : which tables somebody asks for
//! ([`Watches`]), and which other tables the last answers were made of ([`Hints`]).

use std::collections::BTreeSet;
use std::ops::Bound;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use parking_lot::{Mutex, RwLock};

use super::counters::{BEGUN, Count, Counter, Place, Stale};
use crate::FastMap;

/// How long a process goes by what it knows of the counters of an instance.
///
/// Who writes a table whose answers are not kept has nothing to tell anybody, unless an answer of another table holds rows of
/// it (`deep`). Which tables these are is in Redis : a counter is there for each. A process reads their names now and then,
/// not with every write. So a write can be missed which was made up to this long after a counter was begun. An answer is
/// therefore kept only when each such counter was there for longer than this when it was looked at ([`LONGER`]) : by then
/// every process knew of it. (Tables whose own answers are kept are told of every write, from the first one on.)
const LEASE: Duration = Duration::from_secs(5);
/// How much longer than [`LEASE`] a counter was there, in seconds, which every process knows of : what the clock of Redis
/// leaves out (it says whole seconds), and what the clocks of two servers may run apart in that time.
const LONGER: u64 = 2;
/// How many instances a process knows the counters of. (They come from requests.)
const MOST_INSTANCES: usize = 10_000;
/// How many questions and tables a process knows other tables of.
const MOST_HINTS: usize = 10_000;
/// How many counters a look for an answer asks for besides its own.
const MOST_COUNTERS: usize = 32;

/// The names of the counters of an instance, as Redis said them.
struct Known {
    names: BTreeSet<String>,
    /// The databases of the tables these are of.
    databases: BTreeSet<String>,
    /// What the hash said about when counters were begun in it ([`super::counters::BEGUN`]) : while it says so, there are no
    /// new ones.
    begun: Option<String>,
    /// When Redis was asked.
    at: Instant,
}

/// Which counters there are, by their hashes.
pub(super) struct Watches {
    known: RwLock<FastMap<String, Arc<Mutex<Option<Known>>>>>,
    /// [`LEASE`], in milliseconds : none when every write tells Redis of its table.
    lease: AtomicU64,
}

impl Default for Watches {
    fn default() -> Self {
        let lease = u64::try_from(LEASE.as_millis()).unwrap_or_default();
        Self { known: RwLock::default(), lease: AtomicU64::new(lease) }
    }
}

impl Watches {
    #[cfg(test)]
    pub(super) fn set_lease(&self, lease: Duration) {
        self.lease.store(u64::try_from(lease.as_millis()).expect("a short time"), Ordering::Relaxed);
    }

    fn lease(&self) -> Duration {
        Duration::from_millis(self.lease.load(Ordering::Relaxed))
    }

    /// Whether every process knows by now of a counter which was begun then, by the clock of Redis.
    pub(super) fn is_old_enough(&self, begun: Option<u64>, now: u64) -> bool {
        let lease = self.lease();
        lease.is_zero() || begun.is_some_and(|begun| now.saturating_sub(begun) >= lease.as_secs() + LONGER)
    }

    fn of(&self, hash: &str) -> Option<Arc<Mutex<Option<Known>>>> {
        self.known.read().get(hash).cloned()
    }

    /// Whether nobody asks for any of these tables. `false` too when this process does not know.
    pub(super) fn nobody_asks(&self, stale: &Stale) -> bool {
        let lease = self.lease();
        !lease.is_zero()
            && self.has_none(lease, &stale.counters, |names, field| names.contains(field))
            && self.has_none(lease, &stale.starting, |names, start| {
                let from = (Bound::Included(start), Bound::Unbounded);
                names.range::<str, _>(from).next().is_some_and(|name| name.starts_with(start))
            })
            && self.has_none(lease, &stale.ending, |names, end| names.iter().any(|name| name.ends_with(end)))
    }

    /// Whether it is known of each of these hashes that none of the names asked for there is one of its counters.
    fn has_none(
        &self,
        lease: Duration,
        asked: &BTreeSet<Counter>,
        has: impl Fn(&BTreeSet<String>, &str) -> bool,
    ) -> bool {
        // (They are in the order of their hashes : each is looked for once.)
        let mut last: Option<(&str, Arc<Mutex<Option<Known>>>)> = None;
        asked.iter().all(|(hash, name)| {
            if last.as_ref().is_none_or(|(of, _)| **hash != **of) {
                last = self.of(hash).map(|known| (&**hash, known));
            }
            last.as_ref().is_some_and(|(_, known)| {
                known.lock().as_ref().is_some_and(|known| known.at.elapsed() < lease && !has(&known.names, name))
            })
        })
    }

    /// Whether the names of a hash are to be read again : what is known of them is half as old as it may be, or older, and
    /// nobody reads them now. (A write asks for that when it begins. By the time it is done they are there.)
    pub(super) fn is_due(&self, hash: &str) -> bool {
        let lease = self.lease();
        !lease.is_zero()
            && self.of(hash).is_none_or(|known| {
                known.try_lock().is_some_and(|known| known.as_ref().is_none_or(|known| known.at.elapsed() > lease / 2))
            })
    }

    /// The hashes whose names this process does not know, or knew too long ago to go by them.
    pub(super) fn outdated<'a>(&self, hashes: impl Iterator<Item = &'a str>) -> Vec<String> {
        if self.lease().is_zero() { Vec::new() } else { self.not_read_since(self.too_old(), hashes) }
    }

    /// What was read before this is too old to go by.
    pub(super) fn too_old(&self) -> Instant {
        let now = Instant::now();
        now.checked_sub(self.lease()).unwrap_or(now)
    }

    /// The hashes whose names were not read since then.
    pub(super) fn not_read_since<'a>(&self, then: Instant, hashes: impl Iterator<Item = &'a str>) -> Vec<String> {
        let is_read =
            |hash: &str| self.of(hash).is_some_and(|known| known.lock().as_ref().is_some_and(|known| known.at >= then));
        hashes.filter(|hash| !is_read(hash)).map(str::to_owned).collect()
    }

    /// What is known of when counters were begun in a hash.
    pub(super) fn begun(&self, hash: &str) -> Option<Option<String>> {
        Some(self.of(hash)?.lock().as_ref()?.begun.clone())
    }

    /// No counter was begun in a hash since its names were read last : `at` says when Redis was asked.
    pub(super) fn unchanged(&self, hash: &str, at: Instant) {
        if let Some(known) = self.of(hash)
            && let Some(known) = known.lock().as_mut()
        {
            known.at = at;
        }
    }

    pub(super) fn put(&self, hash: String, names: BTreeSet<String>, begun: Option<String>, at: Instant) {
        let mut all = self.known.write();
        if all.len() >= MOST_INSTANCES && !all.contains_key(&hash) {
            all.clear();
        }
        let databases =
            names.iter().filter_map(|name| name.split(':').next()).filter(|name| !matches!(*name, "" | BEGUN));
        let databases = databases.map(|name| name.replace("%3a", ":")).collect();
        *all.entry(hash).or_default().lock() = Some(Known { names, databases, begun, at });
    }

    /// The databases of the tables somebody asks for in these places, but the ones of `besides`. `None` when the names of one of
    /// them were not read since `then`.
    pub(super) fn databases<'a>(
        &self,
        then: Instant,
        places: impl Iterator<Item = &'a Place>,
        besides: &BTreeSet<String>,
    ) -> Option<BTreeSet<String>> {
        let mut databases = BTreeSet::new();
        for place in places {
            let known = self.of(place.hash())?;
            let known = known.lock();
            let known = known.as_ref().filter(|known| known.at >= then)?;
            databases.extend(known.databases.difference(besides).cloned());
        }
        Some(databases)
    }
}

/// The counters of the other tables the last answers were made of : the ones of a question which was asked before, and the
/// ones of the last answers of a table. The next look for an answer asks for them too, in the same command : what follows
/// needs no question of its own then.
#[derive(Default)]
pub(super) struct Hints {
    /// None for a question whose answer holds rows of its own table alone, though others of the table hold more.
    of_questions: Mutex<FastMap<u128, Arc<[Counter]>>>,
    of_tables: Mutex<FastMap<String, Arc<[Counter]>>>,
}

impl Hints {
    /// The counters to ask for with the look for an answer. `wide` : it may hold rows of other tables, when nobody asked
    /// this question before.
    pub(super) fn of(&self, key: &str, wide: bool) -> Option<Arc<[Counter]>> {
        if let Some(found) = self.of_questions.lock().get(&crate::number_of(key)) {
            return (!found.is_empty()).then(|| Arc::clone(found));
        }
        let table = wide.then(|| super::group_of(key)).flatten()?;
        self.of_tables.lock().get(table).cloned()
    }

    /// Notes what an answer was made of. `is_asked` : counters of other tables were asked for with the look for it.
    pub(super) fn note(&self, key: &str, others: &[Count], is_asked: bool) {
        let number = crate::number_of(key);
        let mut of_questions = self.of_questions.lock();
        if others.is_empty() && !is_asked && !of_questions.contains_key(&number) {
            return;
        }
        if of_questions.get(&number).is_some_and(|known| {
            known.len() == others.len().min(MOST_COUNTERS)
                && known.iter().zip(others).all(|(one, other)| *one == other.counter)
        }) {
            return;
        }
        let own: Arc<[Counter]> = others.iter().take(MOST_COUNTERS).map(|count| count.counter.clone()).collect();
        if of_questions.len() >= MOST_HINTS {
            of_questions.clear();
        }
        of_questions.insert(number, Arc::clone(&own));
        drop(of_questions);
        if own.is_empty() {
            return;
        }
        let Some(table) = super::group_of(key) else { return };
        let mut of_tables = self.of_tables.lock();
        if of_tables.len() >= MOST_HINTS {
            of_tables.clear();
        }
        let known = of_tables.get(table).map_or(&[] as &[Counter], |known| known);
        // The ones of this answer first : the others were made of these before.
        let mut counters: Vec<Counter> = own.to_vec();
        counters.extend(known.iter().filter(|counter| !own.contains(counter)).cloned());
        counters.truncate(MOST_COUNTERS);
        of_tables.insert(table.to_owned(), counters.into());
    }
}

#[cfg(test)]
mod tests {
    use super::super::counters::Place;
    use super::*;

    fn shop(name: &str) -> Place {
        Place::new("a", name)
    }

    fn stale(tables: &[&str]) -> Stale {
        let mut stale = Stale::default();
        for table in tables {
            stale.table(&shop("shop"), "main", table);
        }
        stale
    }

    fn names(names: &[&str]) -> BTreeSet<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    #[test]
    fn a_process_tells_nobody_of_a_table_nobody_asks_for_while_it_knows_so() {
        let watches = Watches::default();
        let hash = super::super::counters::hash_of("AM:temp:user:a:instance-api:shop").to_string();
        assert!(!watches.nobody_asks(&stale(&["notes"])), "nothing is known");
        assert!(watches.is_due(&hash));
        assert_eq!(watches.outdated([hash.as_str()].into_iter()), std::slice::from_ref(&hash));

        watches.put(hash.clone(), names(&["", "main", "main:orders"]), Some("a".to_owned()), Instant::now());
        assert!(watches.nobody_asks(&stale(&["notes", "visits"])));
        assert!(!watches.nobody_asks(&stale(&["notes", "Orders"])));
        assert!(!watches.is_due(&hash) && watches.is_due("another"));
        assert!(watches.outdated([hash.as_str()].into_iter()).is_empty());
        assert_eq!(watches.outdated([hash.as_str(), "another"].into_iter()), ["another"]);
        assert_eq!(watches.begun(&hash), Some(Some("a".to_owned())));
        // Tables whose names start so.
        let mut starting = Stale::default();
        starting.tables_starting(&shop("shop"), "main", "or");
        assert!(!watches.nobody_asks(&starting));
        let mut starting = Stale::default();
        starting.tables_starting(&shop("shop"), "main", "x");
        assert!(watches.nobody_asks(&starting));
        // (`public.orders` goes by `orders`.)
        let mut starting = Stale::default();
        starting.tables_starting(&shop("shop"), "main", "p");
        assert!(!watches.nobody_asks(&starting));
        // Tables of any database whose names end so.
        for (table, nobody_asks) in [("ders", false), ("Orders", false), ("order", true), ("x", true)] {
            let mut ending = Stale::default();
            assert!(ending.wide(&format!("AM:temp:user:a:instance-api:shop:*:*{table}:*")), "{table}");
            assert_eq!(watches.nobody_asks(&ending), nobody_asks, "{table}");
        }
        // An instance nobody knows of, besides one which is known.
        for other in ["other", "zoo"] {
            let mut both = stale(&["notes"]);
            both.table(&shop(other), "main", "notes");
            assert!(!watches.nobody_asks(&both), "{other}");
        }

        // What is known gets old : it is read again while it still counts.
        let ago = |seconds: u64| Instant::now().checked_sub(Duration::from_secs(seconds)).expect("a time");
        watches.unchanged(&hash, ago(3));
        assert!(watches.nobody_asks(&stale(&["notes"])));
        assert!(watches.is_due(&hash));
        assert!(watches.outdated([hash.as_str()].into_iter()).is_empty());
        watches.unchanged(&hash, ago(5));
        assert!(!watches.nobody_asks(&stale(&["notes"])));
        assert_eq!(watches.outdated([hash.as_str()].into_iter()), std::slice::from_ref(&hash));
        watches.unchanged(&hash, Instant::now());
        assert!(watches.nobody_asks(&stale(&["notes"])));

        // The databases of the tables somebody asks for, in more than one place : only as long as each is known.
        let at = |name: &str| shop(name);
        let (shop, crm) = (at("shop"), at("crm"));
        let asked =
            |then: Instant, besides: &[&str]| watches.databases(then, [&shop, &crm].into_iter(), &names(besides));
        assert_eq!(asked(watches.too_old(), &[]), None, "nothing is known of one of them");
        let of_crm = names(&["", BEGUN, "::any", "two%3athree:notes", "main::made", "far:public.x"]);
        watches.put(crm.hash().to_string(), of_crm, None, Instant::now());
        assert_eq!(asked(watches.too_old(), &[]), Some(names(&["main", "two:three", "far"])));
        assert_eq!(asked(watches.too_old(), &["main", "far", "nobody"]), Some(names(&["two:three"])));
        let both = || [shop.hash(), crm.hash()].into_iter().map(|hash| &**hash);
        assert!(watches.not_read_since(watches.too_old(), both()).is_empty());
        watches.unchanged(crm.hash(), ago(5));
        assert_eq!(asked(watches.too_old(), &[]), None, "one of them is known for too long");
        assert_eq!(watches.not_read_since(watches.too_old(), both()), [crm.hash().to_string()]);
        let now = Instant::now();
        assert_eq!(watches.not_read_since(now, both()).len(), 2, "both were read before");
        watches.unchanged(&hash, now);
        watches.unchanged(crm.hash(), now);
        assert!(watches.not_read_since(now, both()).is_empty() && asked(now, &[]).is_some());

        // Every write tells.
        watches.set_lease(Duration::ZERO);
        assert_eq!(watches.not_read_since(watches.too_old(), both()).len(), 2, "what is known counts for no time");
        assert!(!watches.nobody_asks(&stale(&["notes"])));
        assert!(!watches.is_due(&hash));
        assert!(watches.outdated([hash.as_str()].into_iter()).is_empty(), "nobody has to ask for that");
    }

    #[test]
    fn a_counter_is_looked_at_once_every_process_knows_of_it() {
        let watches = Watches::default();
        assert!(!watches.is_old_enough(Some(100), 100));
        assert!(!watches.is_old_enough(Some(100), 106));
        assert!(watches.is_old_enough(Some(100), 107));
        // A clock which was put back, a counter which does not say when it was begun.
        assert!(!watches.is_old_enough(Some(100), 50));
        assert!(!watches.is_old_enough(None, 1000));
        watches.set_lease(Duration::ZERO);
        assert!(watches.is_old_enough(None, 0));
    }

    #[test]
    fn the_next_look_asks_for_what_the_last_answers_were_made_of() {
        let hints = Hints::default();
        let count =
            |table: &str| Count { counter: ("shop".into(), format!("main:{table}").into()), was: "1.a 0".to_owned() };
        let tables = |hint: Option<Arc<[Counter]>>| -> Vec<String> {
            hint.iter().flat_map(|hint| hint.iter()).map(|(_, field)| field.to_string()).collect()
        };
        let key = |table: &str, hash: &str| format!("AM:temp:user:a:instance-api:shop:main:{table}:{hash}");
        hints.note(&key("orders", "h1"), &[count("customers"), count("cities")], false);
        assert_eq!(tables(hints.of(&key("orders", "h1"), false)), ["main:customers", "main:cities"]);
        // Another question for the table : when its answer may hold rows of others.
        assert!(hints.of(&key("orders", "h2"), false).is_none());
        assert_eq!(tables(hints.of(&key("orders", "h2"), true)), ["main:customers", "main:cities"]);
        assert!(hints.of(&key("visits", "h1"), true).is_none());
        // The last answer comes first.
        hints.note(&key("orders", "h2"), &[count("teams"), count("cities")], true);
        assert_eq!(tables(hints.of(&key("orders", "h3"), true)), ["main:teams", "main:cities", "main:customers"]);
        assert_eq!(tables(hints.of(&key("orders", "h1"), true)), ["main:customers", "main:cities"]);
        // An answer which holds none any more, or never held one though somebody asked : the ones of its table are not asked for.
        hints.note(&key("orders", "h1"), &[], false);
        hints.note(&key("orders", "h6"), &[], true);
        for hash in ["h1", "h6"] {
            assert!(hints.of(&key("orders", hash), false).is_none());
            assert!(hints.of(&key("orders", hash), true).is_none());
        }
        // (Most questions hold none : nothing is remembered of them.)
        hints.note(&key("orders", "h7"), &[], false);
        assert_eq!(hints.of_questions.lock().len(), 3);
        assert!(hints.of(&key("orders", "h7"), true).is_some());
        // It holds some again.
        hints.note(&key("orders", "h6"), &[count("teams")], false);
        assert_eq!(tables(hints.of(&key("orders", "h6"), false)), ["main:teams"]);
        // No more than a command holds.
        let many: Vec<Count> = (0..100).map(|number| count(&format!("t{number}"))).collect();
        hints.note(&key("orders", "h4"), &many, true);
        assert_eq!(tables(hints.of(&key("orders", "h4"), false)).len(), MOST_COUNTERS);
        assert_eq!(tables(hints.of(&key("orders", "h5"), true)).len(), MOST_COUNTERS);
    }
}
