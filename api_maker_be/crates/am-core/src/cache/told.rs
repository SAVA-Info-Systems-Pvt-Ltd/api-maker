//! What this process told Redis of lately ([`super::Reached::tell`]). An answer which began before a change of what it is made of
//! is none once it is made, and nobody has to send it to Redis to find that out.
//!
//! It is no more than that : another server can have told of a change this one does not know. So an answer always says with its
//! facts how the counters were it goes by, and is one only while they are so ([`super::Answers::look_up`]).

use std::sync::atomic::{AtomicU64, Ordering};

use parking_lot::Mutex;

use super::counters::{Counter, Stale};
use crate::FastMap;

/// How many counters and answers are remembered. Once there are more, all of them are forgotten.
const MOST: usize = 4_096;

/// The changes this process told of, by their numbers.
#[derive(Debug, Default)]
pub(super) struct Told {
    /// How many there were.
    changes: AtomicU64,
    /// The last one of which nobody can say here what it counted for.
    of_any: AtomicU64,
    /// The last one of a counter, and of an answer somebody wanted anew ([`crate::number_of`]).
    last: Mutex<FastMap<u128, u64>>,
}

impl Told {
    /// How many changes were told until now : what an answer which begins now remembers.
    pub(super) fn until_now(&self) -> u64 {
        self.changes.load(Ordering::Acquire)
    }

    /// Notes a change, before Redis is told of it.
    pub(super) fn note(&self, stale: &Stale) {
        self.note_all(stale.counters.iter().map(crate::number_of), stale.is_of_more_than_counters());
    }

    /// Notes that somebody wants the answer of a key made anew.
    pub(super) fn note_wanted(&self, key: &str) {
        self.note_all(std::iter::once(crate::number_of(key)), false);
    }

    fn note_all(&self, whats: impl Iterator<Item = u128>, is_of_any: bool) {
        let mut last = self.last.lock();
        let number = self.changes.fetch_add(1, Ordering::AcqRel) + 1;
        let is_full = last.len() >= MOST;
        if is_full {
            last.clear();
        }
        if is_full || is_of_any {
            self.of_any.store(number, Ordering::Release);
        }
        last.extend(whats.map(|what| (what, number)));
    }

    /// Whether an answer which began at `then` is known to be old : one of the counters it goes by counted since, or somebody
    /// wanted it anew.
    pub(super) fn is_old<'a>(&self, then: u64, key: &str, counters: impl IntoIterator<Item = &'a Counter>) -> bool {
        // (Most of the time nothing changed meanwhile.)
        if self.until_now() == then {
            return false;
        }
        let last = self.last.lock();
        let is_since = |what: u128| last.get(&what).is_some_and(|change| *change > then);
        is_since(crate::number_of(key)) || counters.into_iter().map(crate::number_of).any(is_since)
    }

    /// Whether a change was told since `then` which can have counted for any counter.
    pub(super) fn is_of_any(&self, then: u64) -> bool {
        self.of_any.load(Ordering::Acquire) > then
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "AM:temp:user:u:instance-api:shop:main:orders:h1";

    fn counter(field: &str) -> Counter {
        ("AM:temp:user:u:instance-api:shop:__changes".into(), field.into())
    }

    fn change_of(counters: &[&Counter]) -> Stale {
        let mut stale = Stale::default();
        stale.counters.extend(counters.iter().map(|counter| (*counter).clone()));
        stale
    }

    #[test]
    fn a_change_is_known_for_what_it_counts() {
        let told = Told::default();
        let (orders, notes) = (counter("shop:orders"), counter("shop:notes"));
        let before = told.until_now();
        assert!(!told.is_old(before, KEY, [&orders, &notes]) && !told.is_of_any(before));

        told.note(&change_of(&[&orders]));
        assert!(told.is_old(before, KEY, [&notes, &orders]), "it began before the change");
        assert!(!told.is_old(before, KEY, [&notes]) && !told.is_of_any(before), "another table");
        let after = told.until_now();
        assert!(!told.is_old(after, KEY, [&orders]), "it began after the change");

        // Somebody wants an answer anew.
        told.note_wanted(KEY);
        assert!(told.is_old(after, KEY, []) && !told.is_old(told.until_now(), KEY, []));
        assert!(!told.is_old(after, "another", [&orders]) && !told.is_of_any(after));

        // Of these nobody can say which counters they are.
        for what in ["starting", "ending", "a hash", "everything"] {
            let before = told.until_now();
            let mut stale = Stale::default();
            match what {
                "starting" => stale.starting.extend([orders.clone()]),
                "ending" => stale.ending.extend([orders.clone()]),
                "a hash" => stale.hash(orders.0.to_string()),
                _ => stale.everything(),
            }
            told.note(&stale);
            assert!(told.is_of_any(before) && !told.is_of_any(told.until_now()), "{what}");
            assert!(!told.is_old(before, KEY, [&orders]), "{what}");
        }
    }

    /// Redis is asked about whatever began before something was forgotten.
    #[test]
    fn what_was_forgotten_can_have_been_a_change_of_anything() {
        let told = Told::default();
        let orders = counter("shop:orders");
        let before = told.until_now();
        told.note(&change_of(&[&orders]));
        for table in 0..2 * MOST {
            let then = told.until_now();
            let written = counter(&format!("shop:t{table}"));
            told.note(&change_of(&[&written]));
            assert!(told.is_old(then, KEY, [&written]), "{table}");
            assert!(told.is_old(before, KEY, [&orders]) || told.is_of_any(before), "{table}");
            assert!(told.last.lock().len() <= MOST);
        }
        assert!(told.is_of_any(before) && !told.is_of_any(told.until_now()));
    }
}
