//! One read for everyone who asks for the same thing at the same time.
//!
//! When many requests miss the cache for the same document in the same moment (after a restart, after an
//! invalidation), one of them reads it and the others wait for that one answer, instead of each sending the same
//! query.

use std::collections::HashMap;
use std::future::Future;

use futures_util::FutureExt as _;
use futures_util::future::{BoxFuture, Shared};
use parking_lot::Mutex;
use tokio::sync::oneshot;

type Flight<V> = Shared<BoxFuture<'static, Option<V>>>;

/// Reads in flight, by key.
#[derive(Debug)]
pub struct SingleFlight<V: Clone> {
    flights: std::sync::Arc<Mutex<HashMap<String, Flight<V>>>>,
}

impl<V: Clone> Default for SingleFlight<V> {
    fn default() -> Self {
        Self { flights: std::sync::Arc::default() }
    }
}

impl<V: Clone + Send + Sync + 'static> SingleFlight<V> {
    /// No reads in flight.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The answer for `key` : the one of the read already in flight for it, or else the one of `read`, which is
    /// started now.
    ///
    /// The read runs as its own task. It completes, and is forgotten, even when everyone who waited for it gave up,
    /// so a later caller never joins a read that started long ago. `None` only if the read panicked.
    ///
    /// `read` is called once the list of the reads in flight is let go of : it may take its time, and may ask for
    /// another read itself, without holding up who asks for any other key.
    pub async fn run<F, Fut>(&self, key: &str, read: F) -> Option<V>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = V> + Send + 'static,
    {
        let (flight, started) = {
            let mut flights = self.flights.lock();
            if let Some(flight) = flights.get(key) {
                (flight.clone(), None)
            } else {
                let (sender, receiver) = oneshot::channel();
                let flight: Flight<V> = receiver.map(Result::ok).boxed().shared();
                flights.insert(key.to_owned(), flight.clone());
                (flight, Some(sender))
            }
        };
        if let Some(sender) = started {
            // The flight is forgotten when its read ends, however it ends : also when `read` itself panics, before
            // there is anything to wait for (who joined meanwhile is answered `None`, as for a read which panics).
            let landing = Landing { registry: std::sync::Arc::clone(&self.flights), key: key.to_owned() };
            let read = read();
            tokio::spawn(async move {
                let answer = read.await;
                drop(landing); // forget the flight first : who asks from now on gets a new read.
                let _ = sender.send(answer);
            });
        }
        flight.await
    }

    /// Number of reads in flight.
    #[must_use]
    pub fn in_flight(&self) -> usize {
        self.flights.lock().len()
    }
}

/// Removes a flight from the registry when its read ends, however it ends.
struct Landing<V: Clone> {
    registry: std::sync::Arc<Mutex<HashMap<String, Flight<V>>>>,
    key: String,
}

impl<V: Clone> Drop for Landing<V> {
    fn drop(&mut self) {
        self.registry.lock().remove(&self.key);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    use super::*;

    #[tokio::test]
    async fn callers_at_the_same_time_share_one_read() {
        let flights = Arc::new(SingleFlight::<usize>::new());
        let reads = Arc::new(AtomicUsize::new(0));

        let callers: Vec<_> = (0..50)
            .map(|_| {
                let (flights, reads) = (Arc::clone(&flights), Arc::clone(&reads));
                tokio::spawn(async move {
                    flights
                        .run("key", || async move {
                            tokio::time::sleep(Duration::from_millis(30)).await;
                            reads.fetch_add(1, Ordering::SeqCst) + 1
                        })
                        .await
                })
            })
            .collect();
        for caller in callers {
            assert_eq!(caller.await.expect("the caller ran"), Some(1));
        }
        assert_eq!(reads.load(Ordering::SeqCst), 1);
        assert_eq!(flights.in_flight(), 0);
    }

    #[tokio::test]
    async fn a_caller_after_the_answer_starts_a_new_read() {
        let flights = SingleFlight::<u32>::new();
        assert_eq!(flights.run("key", || async { 1 }).await, Some(1));
        assert_eq!(flights.run("key", || async { 2 }).await, Some(2));
        assert_eq!(flights.in_flight(), 0);
    }

    #[tokio::test]
    async fn different_keys_do_not_share() {
        let flights = Arc::new(SingleFlight::<&'static str>::new());
        let first = {
            let flights = Arc::clone(&flights);
            tokio::spawn(async move {
                flights
                    .run("a", || async {
                        tokio::time::sleep(Duration::from_millis(20)).await;
                        "a"
                    })
                    .await
            })
        };
        tokio::task::yield_now().await;
        assert_eq!(flights.run("b", || async { "b" }).await, Some("b"));
        assert_eq!(first.await.expect("the caller ran"), Some("a"));
    }

    #[tokio::test]
    async fn a_read_nobody_waits_for_any_more_still_ends_and_is_forgotten() {
        let flights = Arc::new(SingleFlight::<u32>::new());
        let done = Arc::new(AtomicUsize::new(0));

        let waiter = {
            let (flights, done) = (Arc::clone(&flights), Arc::clone(&done));
            tokio::spawn(async move {
                flights
                    .run("key", || async move {
                        tokio::time::sleep(Duration::from_millis(30)).await;
                        done.fetch_add(1, Ordering::SeqCst);
                        7
                    })
                    .await
            })
        };
        tokio::time::sleep(Duration::from_millis(5)).await;
        waiter.abort(); // the only one waiting gives up.
        assert_eq!(flights.in_flight(), 1);

        tokio::time::sleep(Duration::from_millis(60)).await;
        assert_eq!(done.load(Ordering::SeqCst), 1, "the read ran to its end");
        assert_eq!(flights.in_flight(), 0);
        assert_eq!(flights.run("key", || async { 8 }).await, Some(8), "a new read, not the abandoned one");
    }

    /// The read was made while the list of the reads in flight was held : one which looked at that list itself
    /// (to ask for another key, or only to count) waited for itself for ever, and held up every other key meanwhile.
    #[tokio::test]
    async fn a_read_is_made_without_holding_up_the_other_keys() {
        let flights = Arc::new(SingleFlight::<usize>::new());
        let inner = Arc::clone(&flights);
        let answer = tokio::time::timeout(
            Duration::from_secs(5),
            flights.run("outer", move || {
                // Made with nothing held : the list can be looked at, and is the one with this flight in it.
                let in_flight = inner.in_flight();
                async move {
                    // And a read can ask for another one.
                    in_flight + inner.run("inner", || async { 10 }).await.unwrap_or(0)
                }
            }),
        )
        .await
        .expect("the read does not wait for itself");
        assert_eq!(answer, Some(11));
        assert_eq!(flights.in_flight(), 0);
    }

    #[tokio::test]
    async fn a_read_which_can_not_even_be_made_is_forgotten() {
        let flights = Arc::new(SingleFlight::<u32>::new());
        let made = {
            let flights = Arc::clone(&flights);
            tokio::spawn(async move {
                flights
                    .run("key", || -> std::future::Ready<u32> {
                        panic!("the read could not be made");
                    })
                    .await
            })
        };
        assert!(made.await.is_err(), "the caller which made the read panics with it");
        assert_eq!(flights.in_flight(), 0, "and leaves no flight nobody flies");
        assert_eq!(flights.run("key", || async { 2 }).await, Some(2), "the next caller reads");
    }

    /// Many tasks ask for a few keys, over and over, while the reads end at any moment : every caller is answered by
    /// a read of its own key, and no flight is taken from the list by the read of an earlier one.
    #[tokio::test(flavor = "multi_thread", worker_threads = 8)]
    async fn a_flight_is_never_forgotten_by_the_read_of_another_one() {
        let flights = Arc::new(SingleFlight::<(usize, usize)>::new());
        let reads: Arc<[AtomicUsize; 4]> = Arc::new(std::array::from_fn(|_| AtomicUsize::new(0)));
        let callers: Vec<_> = (0..64)
            .map(|caller| {
                let (flights, reads) = (Arc::clone(&flights), Arc::clone(&reads));
                tokio::spawn(async move {
                    for round in 0..200 {
                        let key = (caller + round) % 4;
                        let counted = Arc::clone(&reads);
                        let answer = flights
                            .run(&format!("key-{key}"), move || async move {
                                if (caller + round) % 3 == 0 {
                                    tokio::task::yield_now().await;
                                }
                                (key, counted[key].fetch_add(1, Ordering::SeqCst) + 1)
                            })
                            .await
                            .expect("answered");
                        assert_eq!(answer.0, key, "the answer of the key which was asked for");
                        assert!(answer.1 >= 1 && answer.1 <= reads[key].load(Ordering::SeqCst));
                    }
                })
            })
            .collect();
        for caller in callers {
            caller.await.expect("the caller ran");
        }
        // A flight which ended is gone : nothing is left once nobody asks.
        tokio::time::sleep(Duration::from_millis(20)).await;
        assert_eq!(flights.in_flight(), 0);
        let read: usize = reads.iter().map(|count| count.load(Ordering::SeqCst)).sum();
        assert!((4..=64 * 200).contains(&read), "{read} reads for 12800 calls");
    }

    #[tokio::test]
    async fn a_read_which_panics_answers_none_and_is_forgotten() {
        let flights = SingleFlight::<u32>::new();
        let answer = flights
            .run("key", || async {
                if true {
                    panic!("the read failed");
                }
                1
            })
            .await;
        assert_eq!(answer, None);
        tokio::task::yield_now().await;
        assert_eq!(flights.in_flight(), 0);
        assert_eq!(flights.run("key", || async { 2 }).await, Some(2));
    }
}
